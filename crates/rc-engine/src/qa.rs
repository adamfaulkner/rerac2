//! Hands-off gameplay exploration. Built only into the QA executable.

use crate::{fly_cam::FlyCam, game_camera, play::Play};
use bevy::{app::MainScheduleOrder, ecs::schedule::ScheduleLabel, prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured}};
use rc_formats::collision::Collision;
use rc_game::{
    collision::{coll_line, QueryFlags},
    game::{GameState, FLAGS_LEN},
    hero::{physics::{dot, sub, V3}, Hero},
    moby::MobyWorld,
    pad::{button, PadInput},
};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, atomic::{AtomicUsize, Ordering}},
    time::{Duration, Instant}};

mod objectives;
mod route;
use route::Route;

const PROBE_TICKS: u64 = 36;
const SAMPLE_TICKS: u64 = 240;
const LOOK_TICKS: u64 = 300;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct CaptureFrame;

enum StartingProgress {
    Mission(u8),
    Scene(usize),
    Flag(usize),
    Planet(i32),
    Visited(usize),
}

fn parse_starting_progress(value: &str) -> anyhow::Result<Vec<StartingProgress>> {
    value.split(',').filter(|entry| !entry.trim().is_empty()).map(|entry| {
        let (kind, id) = entry.trim().split_once('=')
            .ok_or_else(|| anyhow::anyhow!("Invalid QA starting progress: {entry}"))?;
        let id: usize = id.parse()?;
        match kind {
            "mission" if id < 16 => Ok(StartingProgress::Mission(id as u8)),
            "scene" if id < 256 => Ok(StartingProgress::Scene(id)),
            "flag" if id < FLAGS_LEN => Ok(StartingProgress::Flag(id)),
            "planet" if id < rc_game::travel::PLANETS.len() => Ok(StartingProgress::Planet(id as i32)),
            "visited" if id < rc_game::travel::PLANETS.len() => Ok(StartingProgress::Visited(id)),
            _ => anyhow::bail!("Invalid QA starting progress: {entry}"),
        }
    }).collect()
}

pub(crate) fn configure(app: &mut App) -> anyhow::Result<()> {
    let Some(ticks) = std::env::var_os("RC_QA_TICKS") else { return Ok(()) };
    anyhow::ensure!(std::env::var("RC_SETTINGS_FILE").as_deref() == Ok("0")
        && std::env::var("RC_SAVE_DIR").as_deref() == Ok("0"), "QA needs isolated settings and saves");
    let ticks: u64 = ticks.to_string_lossy().parse()?;
    anyhow::ensure!(ticks > 0, "QA needs a positive tick budget");
    let waypoints = std::env::var("RC_QA_WAYPOINTS").unwrap_or_default();
    let waypoints = waypoints.split(';').filter(|p| !p.trim().is_empty()).map(|p| {
        let coords = p.split(',').map(|n| n.trim().parse::<f32>()).collect::<Result<Vec<_>, _>>()?;
        let point: V3 = coords.try_into().map_err(|_| anyhow::anyhow!("Waypoint needs x,y,z"))?;
        anyhow::ensure!(point.iter().all(|n| n.is_finite()), "Nonfinite waypoint");
        Ok(point)
    }).collect::<anyhow::Result<Vec<_>>>()?;
    let capture_dir = std::env::var_os("RC_QA_FRAMES").map(PathBuf::from);
    if let Some(dir) = &capture_dir { std::fs::create_dir_all(dir)?; }
    let interval = std::env::var("RC_QA_CAPTURE_EVERY").ok().map(|s| s.parse::<u64>())
        .transpose()?.unwrap_or(SAMPLE_TICKS);
    anyhow::ensure!(interval > 0, "QA capture interval must be positive");
    let first_sample = std::env::var("RC_QA_CAPTURE_FROM").ok().map(|s| s.parse::<u64>())
        .transpose()?.unwrap_or(36);
    anyhow::ensure!(first_sample > 0, "QA first capture tick must be positive");
    let route = std::env::var("RC_QA_ROUTE").ok().map(|s| Route::parse(&s)).transpose()?;
    let stop_on_route_end = std::env::var("RC_QA_JOURNEY").as_deref() == Ok("1");
    let route_feed = std::env::var_os("RC_QA_ROUTE_FEED").map(PathBuf::from);
    if let Some(dir) = &route_feed {
        anyhow::ensure!(stop_on_route_end && route.is_some() && dir.is_dir(),
            "A route feed needs a journey and a directory for its continuations");
    }
    let route_retry = std::env::var("RC_QA_ROUTE_RETRY").as_deref() == Ok("1");
    anyhow::ensure!(!route_retry || route_feed.is_some(), "Route retries need a journey feed");
    let starting_bolts = std::env::var_os("RC_QA_STARTING_BOLTS")
        .map(|value| value.to_string_lossy().parse::<u32>()).transpose()?;
    let starting_progress = parse_starting_progress(&std::env::var("RC_QA_STARTING_PROGRESS").unwrap_or_default())?;
    let objectives = if std::env::var("RC_QA_OBJECTIVES").as_deref() == Ok("1") {
        Some(objectives::Objectives::load()?)
    } else { None };
    app.insert_resource(Survey {
        ticks: 0, budget: ticks, level: -1, active: 0, recoveries: 0, stalls: 0,
        visited: HashMap::new(), hazards: HashMap::new(), probe_from: None, heading: 0.0, jump_at: None,
        recovery_frame: None, pending: Vec::new(), capture_dir,
        images: Arc::new(AtomicUsize::new(0)), shots: 0, next_sample: first_sample, interval, done_at: None,
        waypoints, waypoint: 0, last_progress: None, checkpoint: None, stuck_probe: false,
        owned_items: Vec::new(),
        return_from_vendor: false, route, stop_on_route_end, route_feed, route_waiting: false,
        route_retry, retry_number: 1, rejected_fragment: None,
        feed_check_at: Instant::now(), objectives, starting_bolts, starting_progress,
    }).add_systems(CaptureFrame, publish);
    // Camera updates and level swaps must finish before we describe the frame Bevy will extract.
    app.world_mut().resource_mut::<MainScheduleOrder>().insert_after(Last, CaptureFrame);
    Ok(())
}

#[derive(Resource)]
pub(crate) struct Survey {
    ticks: u64,
    budget: u64,
    starting_bolts: Option<u32>,
    starting_progress: Vec<StartingProgress>,
    level: i32,
    active: u64,
    recoveries: u32,
    stalls: u32,
    visited: HashMap<[i32; 3], u32>,
    hazards: HashMap<[i32; 3], u32>,
    probe_from: Option<V3>,
    heading: f32,
    jump_at: Option<u64>,
    recovery_frame: Option<FrameState>,
    pending: Vec<Trigger>,
    capture_dir: Option<PathBuf>,
    images: Arc<AtomicUsize>,
    shots: usize,
    next_sample: u64,
    interval: u64,
    done_at: Option<Instant>,
    waypoints: Vec<V3>,
    waypoint: usize,
    last_progress: Option<(Option<usize>, usize, u32, i32)>,
    checkpoint: Option<V3>,
    stuck_probe: bool,
    owned_items: Vec<u8>,
    return_from_vendor: bool,
    route: Option<Route>,
    stop_on_route_end: bool,
    route_feed: Option<PathBuf>,
    route_waiting: bool,
    route_retry: bool,
    retry_number: u32,
    rejected_fragment: Option<String>,
    feed_check_at: Instant,
    objectives: Option<objectives::Objectives>,
}

pub(crate) fn route_running(survey: Option<Res<Survey>>) -> bool {
    survey.is_none_or(|survey| !survey.waiting_for_route())
}

#[derive(Clone, Copy)]
struct FrameState {
    level_tick: u64,
    state: i32,
    pos: V3,
    up: V3,
    magnetic: bool,
    hp: i32,
}

impl FrameState {
    fn read(play: &Play) -> Self {
        let ship = play.qa_ship();
        let hero_hp = if play.hero.mode == 2 { play.hero.giant.hp } else { play.hero.hp };
        Self {
            level_tick: play.ticks,
            state: play.hero.state,
            pos: position(ship.map_or(play.hero.pos, |s| s.pos)),
            up: position(rc_game::gravity::up(&play.hero, play.hero.pos)),
            magnetic: play.hero.surf.boots != 0,
            hp: ship.map_or(hero_hp, |s| s.hull),
        }
    }
}

struct Trigger {
    kind: &'static str,
    level: i32,
    tick: u64,
}

fn position(v: V3) -> V3 {
    v.map(|n| if n.is_finite() { n } else { 0.0 })
}

impl Survey {
    pub(crate) fn apply_starting_state(&mut self, game: &mut GameState) {
        if let Some(bolts) = self.starting_bolts.take() { game.bolts = bolts; }
        for progress in self.starting_progress.drain(..) {
            match progress {
                StartingProgress::Mission(id) => game.mission_done(id),
                StartingProgress::Scene(id) => game.scenes_seen[id] = true,
                StartingProgress::Flag(id) => game.flags[id] = 1,
                StartingProgress::Planet(id) => game.unlock_planet(id),
                StartingProgress::Visited(id) => game.visited[id] = 1,
            }
        }
    }

    pub(crate) fn has_route(&self) -> bool { self.route.is_some() }

    pub(crate) fn waiting_for_route(&self) -> bool { self.route_waiting }

    fn read_route_feed(&mut self, offscreen_replay: bool) {
        if !self.route_waiting { return; }
        let delay = self.feed_check_at.saturating_duration_since(Instant::now());
        if !delay.is_zero() {
            // Give the waiting frame its capture before pacing idle updates.
            if !offscreen_replay || !self.pending.is_empty() { return; }
            std::thread::sleep(delay);
        }
        self.feed_check_at = Instant::now() + Duration::from_millis(200);
        let (Some(route), Some(dir)) = (&mut self.route, &self.route_feed) else { return; };
        let (reached, total) = route.progress();
        let retry = reached < total;
        let file = if retry {
            dir.join(format!("{reached}.retry-{}.txt", self.retry_number))
        } else {
            dir.join(format!("{reached}.txt"))
        };
        let source = match std::fs::read_to_string(&file) {
            Ok(source) => source,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
            Err(err) => {
                eprintln!("QA route feed {}: {err}", file.display());
                route.abort();
                self.budget = self.ticks;
                self.route_waiting = false;
                return;
            }
        };
        if self.rejected_fragment.as_ref() == Some(&source) { return; }
        // Use the same comment and separator rules as the journey runner.
        let fragment = source.lines().map(|line| line.split('#').next().unwrap_or_default())
            .flat_map(str::split_ascii_whitespace).collect::<Vec<_>>().join(" ");
        if fragment.trim_matches(|ch: char| ch == ';' || ch.is_ascii_whitespace()).is_empty() {
            self.route_waiting = false;
            self.budget = self.ticks;
            println!("RC_QA {{\"event\":\"route_feed_complete\",\"tick\":{},\"index\":{reached}}}", self.ticks);
            return;
        }
        let added = if !fragment.bytes().all(|byte| byte == b' ' || byte.is_ascii_graphic()) {
            Err(anyhow::anyhow!("Route steps must use printable ASCII"))
        } else if retry {
            route.replace_pending(&fragment)
        } else {
            route.append(&fragment)
        };
        match added {
            Ok(()) => {
                self.route_waiting = false;
                self.rejected_fragment = None;
                let event = if retry {
                    self.retry_number += 1;
                    "route_retry"
                } else { "route_append" };
                println!("RC_QA {{\"event\":\"{event}\",\"tick\":{},\"index\":{reached},\"route\":{fragment:?}}}", self.ticks);
            }
            Err(error) => {
                eprintln!("QA route feed {}: {error}", file.display());
                if self.route_retry {
                    self.rejected_fragment = Some(source);
                    println!("RC_QA {{\"event\":\"route_feed_rejected\",\"tick\":{},\"index\":{reached}}}", self.ticks);
                } else {
                    self.route_waiting = false;
                    self.budget = self.ticks;
                    self.pending.push(Trigger { kind: "route_feed_error", level: self.level, tick: self.ticks });
                }
            }
        }
    }

    pub(crate) fn wupash_victory(&mut self) {
        if let Some(objectives) = &mut self.objectives { objectives.wupash_victory(); }
    }

    pub(crate) fn enter_level(&mut self, level: i32, hero: &Hero, world: Option<&MobyWorld>) {
        if self.level == level || self.ticks >= self.budget { return; }
        println!("RC_QA {{\"event\":\"entry\",\"level\":{level},\"tick\":{}}}", self.ticks + 1);
        self.level = level;
        self.probe_from = None;
        self.heading = hero.rot[2];
        self.last_progress = None;
        self.checkpoint = None;
        self.recovery_frame = None;
        self.owned_items.clear();
        self.return_from_vendor = false;
        if let Some(world) = world {
            // Spawn-point mobys carry the level's authored checkpoint positions.
            for m in world.mobys.iter().filter(|m| m.o_class == 0x0325 && m.pv_i(8) & 8 == 0) {
                println!("RC_QA {{\"event\":\"checkpoint_location\",\"level\":{level},\"index\":{},\"pos\":{:?},\"yaw\":{},\"gate\":{}}}",
                    m.index, position(m.pos), position(m.rot)[2], m.pv_i(0x18));
            }
        }
    }

    pub(crate) fn step(&mut self, play: &Play, forward: V3, collision: Option<&Collision>,
        active: bool, scripted: bool) -> PadInput
    {
        self.ticks += 1;
        if self.ticks > self.budget { return PadInput::neutral(); }
        if let Some(objectives) = &mut self.objectives { objectives.observe(play, self.ticks, active); }
        if !active {
            return if scripted { PadInput::neutral() } else { self.route_input(play, forward, collision, false).unwrap_or_default() };
        }
        if !self.route.as_ref().is_some_and(Route::controls_menu) {
            if let Some(input) = self.vendor_pad(play, scripted) { return input; }
        }
        let (hero, game, ship) = (&play.hero, &play.game, play.qa_ship());
        let flight = ship.is_some() || rc_game::travel::space_level(game.level);
        let pos = position(ship.map_or(hero.pos, |s| s.pos));
        self.active += 1;
        // The first active tick establishes the inventory supplied by the entry or fixture.
        for (item, (&had, &has)) in self.owned_items.iter().zip(&game.items).enumerate() {
            if had == 0 && has != 0 {
                println!("RC_QA {{\"event\":\"item\",\"level\":{},\"tick\":{},\"item\":{item}}}", game.level, self.ticks);
            }
        }
        self.owned_items.clone_from(&game.items);
        let checkpoint = game.checkpoint.map(|(pos, _)| position(pos));
        if self.checkpoint != checkpoint {
            self.checkpoint = checkpoint;
            if let Some(pos) = checkpoint {
                println!("RC_QA {{\"event\":\"checkpoint\",\"level\":{},\"tick\":{},\"pos\":{pos:?}}}", game.level, self.ticks);
            }
        }
        if self.active % 12 == 1 {
            // Cells include height and level so stacked paths and travel count separately.
            *self.visited.entry(cell(game.level, pos)).or_default() += 1;
        }
        let progress = (game.last_checkpoint, game.missions.iter().filter(|&&s| s != 0).count(), game.bolts, game.variant);
        if self.last_progress.replace(progress) != Some(progress) {
            println!("RC_QA {{\"event\":\"progress\",\"tick\":{},\"level\":{},\"checkpoint\":{},\"mission_bytes\":{},\"bolts\":{},\"variant\":{}}}",
                self.ticks, game.level, progress.0.map_or(-1, |i| i as i64), progress.1, progress.2, progress.3);
        }
        let target = self.waypoints.get(self.waypoint).copied();
        if target.is_some_and(|to| horizontal(pos, to) < 2.0 && (pos[2] - to[2]).abs() < 4.0) {
            println!("RC_QA {{\"event\":\"waypoint\",\"index\":{},\"tick\":{},\"level\":{}}}", self.waypoint, self.ticks, game.level);
            self.waypoint += 1;
            self.probe_from = None;
        }
        if scripted { return PadInput::neutral(); }
        if flight && self.route.is_none() { return flight_pad(self.active); }
        let route_input = self.route_input(play, forward, collision, true);
        // A ledge hang waits for a fresh Cross press. Keep the stick neutral so a
        // backwards jump cannot pull the player off the ledge.
        if matches!(hero.state, 0x17..=0x1b | 0x46..=0x4a)
            && self.route.as_ref().is_none_or(|route| !route.finished() && !route.controls_ledge())
        {
            self.probe_from = None;
            self.jump_at = None;
            if matches!(hero.state, 0x18..=0x1a | 0x47) && play.pad.held & button::CROSS == 0 {
                println!("RC_QA {{\"event\":\"ledge_climb\",\"level\":{},\"tick\":{},\"pos\":{pos:?}}}", game.level, self.ticks);
                return PadInput::neutral().press(button::CROSS);
            }
            return PadInput::neutral();
        }
        if let Some(input) = route_input { return input; }
        let look = self.active % LOOK_TICKS >= LOOK_TICKS - 34;
        if look {
            self.probe_from = None;
            return PadInput::neutral().rstick(0.64, 0.0);
        }
        if self.probe_from.is_none() || self.active % PROBE_TICKS == 0 {
            let blocked = self.probe_from.is_some_and(|old| horizontal(old, pos) < 0.85);
            if blocked && !self.stuck_probe {
                self.stalls += 1;
                println!("RC_QA {{\"event\":\"stall\",\"tick\":{},\"level\":{},\"pos\":{pos:?},\"state\":{}}}",
                    self.ticks, game.level, hero.state);
                self.pending.push(Trigger { kind: "stall", level: game.level, tick: self.ticks });
            }
            self.stuck_probe = blocked;
            self.probe_from = Some(pos);
            let target = self.waypoints.get(self.waypoint).copied();
            let preferred = target.map_or(self.heading, |p| (p[1] - pos[1]).atan2(p[0] - pos[0]));
            let (heading, jump) = self.choose_heading(pos, preferred, collision, blocked, game.level);
            self.heading = heading;
            if jump && hero.grounded() { self.jump_at = Some(self.active); }
        }
        let yaw = forward[1].atan2(forward[0]);
        let angle = self.heading - yaw;
        let mut input = PadInput::neutral().stick(-angle.sin(), -angle.cos());
        if self.jump_at.is_some_and(|start| matches!(self.active - start, 0..=4 | 14..=19)) {
            input = input.press(button::CROSS);
        } else if self.active % 84 == 31 {
            input = input.press(button::SQUARE);
        } else if self.active % 120 == 77 {
            input = input.press(button::CIRCLE);
        }
        input
    }

    fn route_input(&mut self, play: &Play, forward: V3, collision: Option<&Collision>, traversing: bool) -> Option<PadInput> {
        let route = self.route.as_mut()?;
        let input = route.pad(play, forward, collision, self.ticks, traversing);
        if let Some(kind) = route.take_mark() {
            self.pending.push(Trigger { kind, level: play.game.level, tick: self.ticks });
        }
        if self.stop_on_route_end && route.finished() && self.ticks < self.budget {
            let (reached, total) = route.progress();
            let kind = if reached == total && self.route_feed.is_some() {
                self.route_waiting = true;
                println!("RC_QA {{\"event\":\"route_waiting\",\"level\":{},\"tick\":{},\"index\":{reached}}}", play.game.level, self.ticks);
                Some("route_waiting")
            } else if reached < total && self.route_retry {
                self.route_waiting = true;
                println!("RC_QA {{\"event\":\"route_retry_waiting\",\"level\":{},\"tick\":{},\"index\":{reached},\"attempt\":{}}}", play.game.level, self.ticks, self.retry_number);
                None
            } else {
                self.budget = self.ticks;
                (reached == total).then_some("route_complete")
            };
            if let Some(kind) = kind {
                self.pending.push(Trigger { kind, level: play.game.level, tick: self.ticks });
            }
        }
        Some(input)
    }

    fn vendor_pad(&mut self, play: &Play, scripted: bool) -> Option<PadInput> {
        let game = &play.game;
        let menu = play.vendor.menu.as_ref();
        let dismiss = if menu.is_some() || game.vendor_open.is_some() || game.vendor_virtual.is_some() {
            self.return_from_vendor |= !scripted && game.vendor_virtual.is_some();
            self.probe_from = None;
            self.jump_at = None;
            self.stuck_probe = false;
            // The vendor reads input after the opening fade.
            menu.filter(|m| m.sub == 1).map(|_| "vendor")
        } else if self.return_from_vendor && game.arena_menu.is_some() {
            // A virtual vendor returns to the arena selection, where Square would reopen the shop.
            Some("arena")
        } else {
            if std::mem::take(&mut self.return_from_vendor) { self.heading = play.hero.rot[2]; }
            return None;
        };
        let neutral = PadInput::neutral();
        if let Some(menu) = dismiss.filter(|_| !scripted && play.pad.held & button::TRIANGLE == 0) {
            println!("RC_QA {{\"event\":\"menu_dismiss\",\"level\":{},\"tick\":{},\"menu\":\"{menu}\"}}",
                game.level, self.ticks);
            return Some(neutral.press(button::TRIANGLE));
        }
        Some(neutral)
    }

    fn choose_heading(&self, pos: V3, preferred: f32, collision: Option<&Collision>, blocked: bool, level: i32) -> (f32, bool) {
        // Try the desired heading and its neighbours. Favour forward progress and new cells,
        // but turn away from a wall or an unlandable drop before committing to a jump.
        let candidate = |i: i32| {
            let heading = preferred + i as f32 * std::f32::consts::FRAC_PI_6;
            let (s, c) = heading.sin_cos();
            let ahead = |d: f32, z: f32| [pos[0] + c * d, pos[1] + s * d, pos[2] + z];
            let trace = |a, b| collision.and_then(|mesh| coll_line(mesh, a, b, QueryFlags(0)));
            let wall = trace(ahead(0.0, 0.65), ahead(2.8, 0.65)).is_some();
            let high_wall = wall && trace(ahead(0.0, 2.4), ahead(2.8, 2.4)).is_some();
            let ground = trace(ahead(2.8, 2.4), ahead(2.8, -3.3)).is_some();
            let landing = ground || trace(ahead(4.8, 2.1), ahead(4.8, -3.3)).is_some();
            let key = cell(level, ahead(5.5, 0.0));
            let visits = self.visited.get(&key).copied().unwrap_or(0);
            let hazards = self.hazards.get(&key).copied().unwrap_or(0);
            let continuity = (heading - self.heading).cos();
            let score = 3.4 * (heading - preferred).cos() + continuity
                - 2.4 * (visits as f32).ln_1p() - if high_wall { 12.0 } else if wall { 1.5 } else { 0.0 }
                - if !landing { 10.0 } else if !ground { 1.5 } else { 0.0 }
                - if blocked { 6.0 * continuity.max(0.0) } else { 0.0 }
                - 9.0 * (hazards as f32).ln_1p();
            (score, heading, !high_wall && (wall || !ground || blocked))
        };
        let (_, heading, jump) = (-5..=6).map(candidate).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        (heading, jump)
    }

    pub(crate) fn recover(&mut self, play: &Play) {
        let hero = &play.hero;
        let level = play.game.level;
        self.recoveries += 1;
        if let Some(route) = &mut self.route { route.abort(); }
        let takeoff = self.probe_from.unwrap_or(hero.pos);
        let heading = self.heading;
        let ahead = [takeoff[0] + 5.5 * heading.cos(), takeoff[1] + 5.5 * heading.sin(), takeoff[2]];
        *self.hazards.entry(cell(level, position(ahead))).or_default() += 1;
        self.probe_from = None;
        println!("RC_QA {{\"event\":\"recover\",\"tick\":{},\"level\":{level},\"pos\":{:?},\"state\":{}}}",
            self.ticks, position(hero.pos), hero.state);
        self.pending.push(Trigger { kind: "recover", level, tick: self.ticks });
        // The reset immediately changes Play. If no more ticks run, this update
        // still draws the pose and camera published by the fatal tick.
        self.recovery_frame = Some(FrameState::read(play));
    }
}

fn cell(level: i32, pos: V3) -> [i32; 3] {
    let [x, y, z] = pos.map(|n| (n / 6.0).floor() as i32);
    [x, y, z + level * 4096]
}
fn horizontal(a: V3, b: V3) -> f32 { (a[0] - b[0]).hypot(a[1] - b[1]) }

fn flight_pad(tick: u64) -> PadInput {
    let phase = tick as f32 / 115.0;
    // Cross also selects an available Challenge at the space combat menu.
    PadInput::neutral().stick(phase.sin() * 0.8, (phase * 0.61).sin() * 0.30)
        .press(if tick % 60 < 48 { button::CROSS } else { button::CIRCLE })
}

fn publish(
    mut commands: Commands, mut qa: ResMut<Survey>, mut exit: MessageWriter<AppExit>,
    play: Option<Res<Play>>, camera: Query<&Transform, With<FlyCam>>,
    framebuffer: Res<crate::display::GameFrame>, output: Option<Res<crate::display::QaPresentation>>,
    windows: Query<(), With<bevy::window::PrimaryWindow>>,
) {
    qa.read_route_feed(windows.is_empty() && crate::determinism::deterministic());
    let surveyed = qa.ticks.min(qa.budget);
    let periodic = surveyed >= qa.next_sample;
    let due = qa.done_at.is_none() && (periodic || !qa.pending.is_empty());
    if let Some((play, camera)) = play.filter(|p| due && p.game.level == qa.level)
        .zip(camera.single().ok()) {
        if periodic {
            // Several simulation steps can share a single rendered update.
            let remainder = (surveyed - qa.next_sample) % qa.interval;
            qa.next_sample = surveyed.saturating_add(qa.interval - remainder);
        }
        let tick = qa.ticks;
        let game = &play.game;
        let level = game.level;
        let frame = qa.recovery_frame.filter(|r| r.level_tick == play.ticks)
            .unwrap_or_else(|| FrameState::read(&play));
        let eye = position(game_camera::game_eye(camera).to_array());
        let forward = position(game_camera::game_rows(camera)[0].to_array());
        let eye_height = dot(sub(eye, frame.pos), frame.up);
        let magnetic = frame.magnetic;
        let screen_transition = play.qa_screen_transition();
        let ship = play.qa_ship().is_some() || rc_game::travel::space_level(level);
        let triggers = qa.pending.drain(..).map(|t| {
            format!("{{\"event\":\"{}\",\"level\":{},\"tick\":{}}}", t.kind, t.level, t.tick)
        }).collect::<Vec<_>>().join(",");
        let file = format!("level-{level:02}-tick-{tick:06}.png");
        if play.hero.mode == 2 {
            let [_, _, gun_ammo, special_ammo] = play.hero.giant.counts;
            println!("RC_QA {{\"event\":\"giant_loadout\",\"level\":{level},\"tick\":{tick},\"hp\":{hp},\"gun_ammo\":{gun_ammo},\"special_ammo\":{special_ammo}}}", hp = frame.hp);
        }
        println!("RC_QA {{\"event\":\"view\",\"tick\":{tick},\"level\":{level},\"level_tick\":{},\"pos\":{:?},\"eye\":{eye:?},\"forward\":{forward:?},\"up\":{:?},\"eye_height\":{eye_height},\"magnetic\":{magnetic},\"screen_transition\":{screen_transition},\"hp\":{},\"state\":{},\"mode\":{},\"ship\":{ship},\"variant\":{},\"help_slot\":{},\"array_overview\":{},\"triggers\":[{triggers}],\"image\":\"{file}\"}}",
            frame.level_tick, frame.pos, frame.up, frame.hp, frame.state, game.scenes.mode, game.variant,
            play.qa_help_slot(), play.array_overview.is_some());
        if let Some(dir) = &qa.capture_dir {
            let path = dir.join(file);
            let images = qa.images.clone();
            let capture = if windows.is_empty() {
                Screenshot::image(output.as_ref().map_or(&framebuffer.image, |output| &output.0).clone())
            } else {
                Screenshot::primary_window()
            };
            commands.spawn(capture).observe(move |shot: On<ScreenshotCaptured>| {
                match shot.image.clone().try_into_dynamic() {
                    Ok(img) => match img.to_rgb8().save(&path) {
                        Ok(()) => { images.fetch_add(1, Ordering::Relaxed); }
                        Err(e) => eprintln!("QA save {}: {e}", path.display()),
                    },
                    Err(e) => eprintln!("QA read {}: {e:?}", path.display()),
                }
            });
            qa.shots += 1;
        }
    }
    if surveyed == qa.budget {
        let images = qa.images.load(Ordering::Relaxed);
        if images < qa.shots && qa.done_at.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(3) { return; }
        let (route_steps, route_total) = qa.route.as_ref().map_or((0, 0), Route::progress);
        println!("RC_QA {{\"event\":\"end\",\"level\":{},\"ticks\":{},\"active_ticks\":{},\"cells\":{},\"stalls\":{},\"recoveries\":{},\"waypoints\":{},\"waypoints_total\":{},\"route_steps\":{route_steps},\"route_total\":{route_total},\"images\":{},\"shots\":{}}}",
            qa.level, surveyed, qa.active, qa.visited.len(), qa.stalls, qa.recoveries, qa.waypoint, qa.waypoints.len(), images, qa.shots);
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_distinguishes_platforms_on_different_floors() {
        assert_eq!(cell(0, [7.0, 2.0, 9.0]), cell(0, [8.0, 3.0, 9.0]));
        assert_ne!(cell(0, [7.0, 2.0, 9.0]), cell(0, [7.0, 2.0, 15.0]));
        assert_ne!(cell(0, [7.0, 2.0, 9.0]), cell(1, [7.0, 2.0, 9.0]));
    }
}
