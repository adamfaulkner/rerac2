//! Grounded route steps driven through the same pad and physics as ordinary play.

use crate::{input_map::{button_named, Script}, play::Play};
use rc_game::{hero::physics::{dist, dot, len, sub, sub_rot, V3}, moby::mode, pad::{button, PadInput}, travel::Phase};

const WALK_STALL_TICKS: u16 = 720;

#[derive(Debug)]
enum Step {
    Walk(V3, u32),
    Jump { goal: V3, radius: f32 },
    Face(f32),
    Pad(Script),
    Menu(Script),
    Wait { label: String, budget: u64, condition: Condition },
}

#[derive(Debug)]
enum Condition {
    Playable(i32),
    Item(usize),
    Planet(usize),
    Flag(usize),
    Scene(usize),
    Actor { class: i16, placement: i32, witness: ActorWitness },
    Location { centre: V3, radius: f32 },
    TravelMenu,
}

#[derive(Debug)]
enum ActorWitness {
    State(u8),
    Ahead(f32),
}

impl Condition {
    fn parse(words: &[&str]) -> anyhow::Result<Self> {
        Ok(match *words {
            ["playable", level] => Self::Playable(level.parse()?),
            ["item", item] => Self::Item(item.parse()?),
            ["planet", planet] => Self::Planet(planet.parse()?),
            ["flag", flag] => Self::Flag(flag.parse()?),
            ["scene", scene] => Self::Scene(scene.parse()?),
            [kind @ ("actor" | "actor-ahead"), class, placement, value] => Self::Actor {
                class: i16::from_str_radix(class.trim_start_matches("0x"), 16)?,
                placement: placement.parse()?,
                witness: if kind == "actor" {
                    ActorWitness::State(value.parse()?)
                } else {
                    let range: f32 = value.parse()?;
                    anyhow::ensure!(range.is_finite() && range > 0.0, "Route target needs a positive finite range");
                    ActorWitness::Ahead(range)
                },
            },
            ["location", x, y, z, radius] => {
                let centre: V3 = [x.parse()?, y.parse()?, z.parse()?];
                let radius: f32 = radius.parse()?;
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite() && radius > 0.0,
                    "Route location needs finite coordinates and a positive radius");
                Self::Location { centre, radius }
            }
            ["travel-menu"] => Self::TravelMenu,
            _ => anyhow::bail!("Invalid route condition {words:?}"),
        })
    }

    fn met(&self, play: &Play, traversing: bool) -> bool {
        let game = &play.game;
        match *self {
            Self::Playable(level) => traversing && game.level == level,
            Self::Item(item) => game.items.get(item).is_some_and(|&value| value != 0),
            Self::Planet(planet) => game.planets.get(planet).is_some_and(|&value| value != 0),
            Self::Flag(flag) => game.flags.get(flag).is_some_and(|&value| value != 0),
            Self::Scene(scene) => game.scenes_seen.get(scene).copied().unwrap_or(false),
            Self::Actor { class, placement, ref witness } => play.mobys.as_ref().is_some_and(|mobys| {
                mobys.world.mobys.iter().filter(|m| m.o_class == class && m.pvar_index as i32 == placement).any(|m| {
                    match *witness {
                        ActorWitness::State(state) => m.state == state,
                        ActorWitness::Ahead(range) => {
                            let toward = sub(m.pos, play.hero.pos);
                            let distance = len(toward);
                            traversing && m.mode & mode::TARGET != 0 && distance <= range
                                && dot(toward, play.hero.rows[0]) >= 0.8 * distance
                        }
                    }
                })
            }),
            Self::Location { centre, radius } => traversing && play.hero.grounded() && dist(centre, play.hero.pos) <= radius,
            Self::TravelMenu => game.travel.phase == Phase::Menu,
        }
    }
}

#[derive(Debug)]
pub(super) struct Route {
    steps: Vec<Step>,
    reached: usize,
    jump: Option<Jump>,
    pad_tick: u64,
    wait_started: Option<u64>,
    walk_progress: Option<WalkProgress>,
    mark: Option<&'static str>,
    failed: bool,
}

#[derive(Debug)]
struct Jump {
    started: u64,
    airborne: bool,
}

#[derive(Debug)]
struct WalkProgress {
    closest: f32,
    stalled_ticks: u16,
}

impl WalkProgress {
    fn stalled(&mut self, distance: f32) -> bool {
        // Ignore the position jitter from pushing against an actor or wall.
        // A working elevator counts as progress even with no horizontal movement.
        if distance + 0.25 < self.closest {
            self.closest = distance;
            self.stalled_ticks = 0;
        } else {
            self.stalled_ticks += 1;
        }
        self.stalled_ticks >= WALK_STALL_TICKS
    }
}

impl Route {
    pub(super) fn parse(route: &str) -> anyhow::Result<Self> {
        let steps = route.split(';').map(|step| {
            if let Some((action @ ("pad" | "menu"), instructions)) = step.trim().split_once(char::is_whitespace) {
                let script = Script::parse(instructions).map_err(anyhow::Error::msg)?;
                anyhow::ensure!(script.has_remaining(0), "Empty guided {action} script");
                return Ok(if action == "pad" { Step::Pad(script) } else { Step::Menu(script) });
            }
            let words: Vec<_> = step.split_whitespace().collect();
            if let ["wait", label, budget, condition @ ..] = words.as_slice() {
                anyhow::ensure!(!label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                    "Route wait labels use ASCII letters, digits and hyphens");
                let budget = budget.parse()?;
                anyhow::ensure!(budget > 0, "Route wait needs a positive tick budget");
                return Ok(Step::Wait { label: (*label).to_owned(), budget, condition: Condition::parse(condition)? });
            }
            if let ["face", yaw] = words.as_slice() {
                let yaw: f32 = yaw.parse()?;
                anyhow::ensure!(yaw.is_finite(), "Nonfinite facing angle");
                return Ok(Step::Face(yaw));
            }
            let [action, x, y, z, rest @ ..] = words.as_slice() else {
                anyhow::bail!("Route step needs `walk x y z`, `jump x y z [radius]` or `pad SCRIPT`: {step:?}");
            };
            let goal = [x.parse::<f32>()?, y.parse()?, z.parse()?];
            anyhow::ensure!(goal.iter().all(|n| n.is_finite()), "Nonfinite route step: {step:?}");
            match (*action, rest) {
                ("walk", []) => Ok(Step::Walk(goal, 0)),
                ("walk", ["hold", names]) => {
                    let buttons = names.split('+').try_fold(0, |buttons, name| {
                        button_named(name).map(|button| buttons | button)
                            .ok_or_else(|| anyhow::anyhow!("Unknown held button {name:?}"))
                    })?;
                    Ok(Step::Walk(goal, buttons))
                }
                ("jump", []) => Ok(Step::Jump { goal, radius: 0.9 }),
                ("jump", [radius]) => {
                    let radius: f32 = radius.parse()?;
                    anyhow::ensure!(radius.is_finite() && radius > 0.0, "Invalid landing radius: {step:?}");
                    Ok(Step::Jump { goal, radius })
                }
                _ => anyhow::bail!("Invalid route step: {step:?}"),
            }
        }).collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Self { steps, reached: 0, jump: None, pad_tick: 0, wait_started: None, walk_progress: None, mark: None, failed: false })
    }

    pub(super) fn progress(&self) -> (usize, usize) { (self.reached, self.steps.len()) }

    pub(super) fn finished(&self) -> bool { self.failed || self.reached == self.steps.len() }

    pub(super) fn using_pad_script(&self) -> bool {
        !self.failed && matches!(self.steps.get(self.reached), Some(Step::Pad(_)))
    }

    pub(super) fn controls_menu(&self) -> bool {
        !self.failed && matches!(self.steps.get(self.reached), Some(Step::Menu(_) | Step::Wait { .. }))
    }

    pub(super) fn take_mark(&mut self) -> Option<&'static str> { self.mark.take() }

    pub(super) fn abort(&mut self) { self.failed = true; }

    pub(super) fn pad(&mut self, play: &Play, forward: V3, tick: u64, traversing: bool) -> PadInput {
        let (hero, level) = (&play.hero, play.game.level);
        let neutral = PadInput::neutral();
        let puzzle = play.game.scenes.mode == rc_game::moby::classes::electrolyzer::MODE;
        let menu = play.game.travel.phase == Phase::Menu || play.game.arena_menu.is_some()
            || play.vendor.menu.as_ref().is_some_and(|menu| menu.sub == 1);
        while let Some(step) = self.steps.get(self.reached).filter(|_| !self.failed) {
            let pos = super::position(hero.pos);
            let supported = hero.grounded() && !(hero.surf.sand || hero.surf.hot || hero.surf.pit || hero.surf.deep);
            let ready = match step {
                Step::Wait { .. } => true,
                Step::Menu(_) => menu,
                Step::Pad(_) => traversing || puzzle,
                _ => traversing,
            };
            if !ready { return neutral; }
            match *step {
                Step::Wait { ref label, budget, ref condition } => {
                    let start = *self.wait_started.get_or_insert(tick);
                    if !condition.met(play, traversing) {
                        if tick - start >= budget {
                            println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"{label}\",\"pos\":{pos:?}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_blocked");
                        }
                        return neutral;
                    }
                    self.wait_started = None;
                    println!("RC_QA {{\"event\":\"route_gate\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"{label}\",\"pos\":{pos:?}}}", self.reached);
                    self.mark = Some("route_condition");
                }
                Step::Pad(ref script) | Step::Menu(ref script) => {
                    if script.has_remaining(self.pad_tick) {
                        let input = script.at(self.pad_tick);
                        self.pad_tick += 1;
                        return input;
                    }
                    self.pad_tick = 0;
                }
                Step::Face(yaw) => {
                    if sub_rot(yaw, hero.rot[2]).abs() > 0.12 {
                        return steer(pos, [pos[0] + yaw.cos(), pos[1] + yaw.sin(), pos[2]], forward, 0.45);
                    }
                }
                Step::Walk(goal, buttons) => {
                    if !supported || !near(pos, goal, 0.35) {
                        let distance = dist(pos, goal);
                        let progress = self.walk_progress.get_or_insert(WalkProgress { closest: distance, stalled_ticks: 0 });
                        if progress.stalled(distance) {
                            println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"walk-stalled\",\"pos\":{pos:?}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_blocked");
                            return neutral;
                        }
                        // Keep a running approach when the next step is a jump.
                        let run_up = matches!(self.steps.get(self.reached + 1), Some(Step::Jump { .. }));
                        let pace = if run_up { 1.0 } else { (super::horizontal(pos, goal) * 1.5).min(1.0) };
                        return steer(pos, goal, forward, pace).press(buttons);
                    }
                }
                Step::Jump { goal, radius } => {
                    if self.jump.is_none() {
                        if !supported || hero.land_lag > 0 { return neutral; }
                        println!("RC_QA {{\"event\":\"route_takeoff\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
                    }
                    let jump = self.jump.get_or_insert(Jump { started: tick, airborne: false });
                    let duration = tick - jump.started;
                    jump.airborne |= hero.air_ticks > 2;
                    // A tilting platform can briefly lose contact during jump wind-up.
                    // Wait until both Cross pulses have run before judging the touchdown.
                    if duration > 23 && jump.airborne && supported {
                        if !near(pos, goal, radius.max(2.0)) {
                            println!("RC_QA {{\"event\":\"route_miss\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_miss");
                            return neutral;
                        }
                        if !near(pos, goal, radius) {
                            // A safe edge landing can finish with a short walk to the target.
                            let pace = (super::horizontal(pos, goal) * 1.5).min(1.0);
                            return steer(pos, goal, forward, pace);
                        }
                    } else {
                        // Re-aim on every tick and start braking before reaching the pad.
                        let brake_at = [pos[0] + 7.0 * hero.vel[0], pos[1] + 7.0 * hero.vel[1], pos[2]];
                        let pace = (super::horizontal(brake_at, goal) * 1.4).min(1.0);
                        let input = steer(brake_at, goal, forward, pace);
                        return if matches!(duration, 0..=6 | 17..=23) { input.press(button::CROSS) } else { input };
                    }
                }
            }
            println!("RC_QA {{\"event\":\"route_step\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
            self.reached += 1;
            self.jump = None;
            self.walk_progress = None;
        }
        neutral
    }
}

fn near(pos: V3, goal: V3, radius: f32) -> bool {
    super::horizontal(pos, goal) <= radius && (pos[2] - goal[2]).abs() <= 0.7
}

fn steer(from: V3, goal: V3, forward: V3, pace: f32) -> PadInput {
    let heading = (goal[1] - from[1]).atan2(goal[0] - from[0]);
    let yaw = forward[1].atan2(forward[0]);
    let (left, ahead) = (heading - yaw).sin_cos();
    PadInput::neutral().stick(-left * pace, -ahead * pace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_witnesses_require_a_bounded_wait() {
        let route = Route::parse(
            "wait landing 180 location 450 420 120 0.8; wait arrive 1200 playable 2; menu 10:press CROSS",
        ).unwrap();
        assert_eq!(route.progress(), (0, 3));
        assert!(Route::parse("wait landing 0 location 450 420 120 0.8").is_err());
        assert!(Route::parse("wait landing 180 location 450 420 120 NaN").is_err());
    }

    #[test]
    fn heading_compensates_for_camera_rotation() {
        assert_eq!(steer([0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 1.0),
            PadInput::neutral().stick(0.0, -1.0));
        assert_eq!(steer([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0),
            PadInput::neutral().stick(1.0, 0.0));
    }

    #[test]
    fn walk_stall_ignores_jitter_and_resets_after_progress() {
        let mut progress = WalkProgress { closest: 7.0, stalled_ticks: 0 };
        for _ in 1..WALK_STALL_TICKS {
            assert!(!progress.stalled(6.9));
        }
        assert!(!progress.stalled(6.7));
        for _ in 1..WALK_STALL_TICKS {
            assert!(!progress.stalled(6.6));
        }
        assert!(progress.stalled(6.62));
    }

    #[test]
    fn rejects_invalid_route_steps() {
        assert!(Route::parse("walk 1 2 3; jump 4 5 6").is_ok());
        assert!(Route::parse("jump 1 2 3 1.5").is_ok());
        assert!(Route::parse("pad 0-20:press CIRCLE,30:stick 0 0; walk 1 2 3").is_ok());
        assert!(Route::parse("pad ,").is_err());
        assert!(Route::parse("jump 1 2 3 -1").is_err());
        assert!(Route::parse("jump NaN 0 0").is_err());
        assert!(Route::parse("swim 1 2 3").is_err());
        assert!(Route::parse("").is_err());
    }
}
