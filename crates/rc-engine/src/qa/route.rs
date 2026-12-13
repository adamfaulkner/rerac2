//! Grounded route steps driven through the same pad and physics as ordinary play.

use crate::{input_map::{button_named, Script}, play::Play};
use rc_formats::collision::Collision;
use rc_game::collision::{coll_line, QueryFlags};
use rc_game::{hero::physics::{add, cross, dist, dot, len, scale, sub, sub_rot, unit, V3}, moby::{classes::{race, space}, mode}, pad::{button, PadInput}, travel::{self, Page, Phase}};

const WALK_STALL_TICKS: u16 = 720;
const JUMP_LIMIT_TICKS: u64 = 600;
const MENU_OPEN_LIMIT_TICKS: u64 = 1800;

#[derive(Debug)]
enum Step {
    Walk { goal: V3, buttons: u32, obstacles: Vec<i16>, slalom: Option<i16>, along_surface: bool, full_stick: bool },
    Jump { goal: V3, radius: f32, timing: JumpTiming, buttons: u32, along_surface: bool },
    Face(f32),
    Pad(Script),
    Menu(Script),
    Wait { label: String, budget: u64, condition: Condition, input: WaitInput },
}

#[derive(Clone, Copy, Debug)]
enum JumpTiming {
    Double,
    High,
    Single,
    Long,
    Glide,
}

impl JumpTiming {
    fn landing_check_after(self) -> u64 {
        match self { Self::Double => 23, Self::High | Self::Glide => 40, Self::Single => 16, Self::Long => 22 }
    }

    fn holds_cross(self, tick: u64) -> bool {
        match self {
            Self::Double => matches!(tick, 0..=6 | 17..=23),
            Self::High => matches!(tick, 0..=16 | 29..=40),
            Self::Single => tick <= 16,
            Self::Long => tick <= 22,
            Self::Glide => matches!(tick, 0..=16 | 29..),
        }
    }
}

#[derive(Debug)]
enum WaitInput {
    Neutral,
    Aim,
    Flight,
    Race,
    RaceLine,
    Travel,
    Electrolyzer,
    Hacker,
    GiantFight,
    Fight { classes: Vec<i16>, close_only: bool },
    Shoot { class: i16, placement: i32, height: f32, range: f32 },
    Thermanator(V3),
    Swim,
    SwimExit,
    GrabLedge,
    Shimmy,
    Crane,
    Turret,
    TurnCrank,
}

#[derive(Debug)]
enum Condition {
    Elapsed(u64),
    Playable(i32),
    Item(usize),
    Hand { item: i32, class: i16 },
    Ammo { item: usize, count: i32, at_most: bool },
    HeroState(i32),
    Crystals(u16),
    Moonstones(i32),
    Planet(usize),
    Flag { index: usize, mask: u8 },
    Scene(usize),
    Actor { class: i16, placement: i32, witness: ActorWitness },
    ActorsNear { class: i16, count: usize, radius: f32 },
    Location { centre: V3, radius: f32 },
    Hanging { centre: V3, radius: f32 },
    SwimAt { centre: V3, radius: f32 },
    RailAt { rail: usize, centre: V3, radius: f32 },
    BikeAt { laps: i32, centre: V3, radius: f32 },
    TravelMenu,
}

#[derive(Debug)]
enum ActorWitness {
    State(u8),
    Ahead(f32),
    Supporting,
    WheelDock { centre: V3, radius: f32, ticks_left: i32 },
    WheelSupporting,
    DynamoLocked,
    TractorLocked,
    Frozen(bool),
    CraneAt { centre: V3, radius: f32 },
}

const WHEEL_CLASS: i16 = 0x0968;
const WHEEL_PLATFORM_CLASS: i16 = 0x0969;
const WHEEL_STOP_TIMER: usize = 0x1c;
const CRANE_CLASS: i16 = 0x094a;
const CRANE_VELOCITY: usize = 0xe0;

impl Condition {
    fn parse(words: &[&str]) -> anyhow::Result<Self> {
        Ok(match *words {
            ["elapsed", ticks] => Self::Elapsed(ticks.parse()?),
            ["playable", level] => Self::Playable(level.parse()?),
            ["item", item] => Self::Item(item.parse()?),
            ["hand", item, class] => Self::Hand { item: item.parse()?, class: i16::from_str_radix(class, 16)? },
            [kind @ ("ammo" | "ammo-at-most"), item, count] => {
                Self::Ammo { item: item.parse()?, count: count.parse()?, at_most: kind == "ammo-at-most" }
            }
            ["hero-state", state] => Self::HeroState(state.parse()?),
            ["crystals", count] => Self::Crystals(count.parse()?),
            ["moonstones", count] => Self::Moonstones(count.parse()?),
            ["planet", planet] => Self::Planet(planet.parse()?),
            ["flag", index] => Self::Flag { index: index.parse()?, mask: u8::MAX },
            ["flag-bit", index, bit] => {
                let bit: u32 = bit.parse()?;
                let mask = 1u8.checked_shl(bit).ok_or_else(|| anyhow::anyhow!("Route flag bit must be between 0 and 7"))?;
                Self::Flag { index: index.parse()?, mask }
            }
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
            [kind @ ("dynamo-lock" | "tractor-lock"), class, placement] => Self::Actor {
                class: i16::from_str_radix(class.trim_start_matches("0x"), 16)?,
                placement: placement.parse()?,
                witness: if kind == "dynamo-lock" { ActorWitness::DynamoLocked } else { ActorWitness::TractorLocked },
            },
            [kind @ ("frozen" | "thawed"), class, placement] => {
                let class = i16::from_str_radix(class.trim_start_matches("0x"), 16)?;
                anyhow::ensure!(rc_game::water::grid::CLASSES.contains(&class), "Pool witness needs a liquid grid class");
                Self::Actor { class, placement: placement.parse()?, witness: ActorWitness::Frozen(kind == "frozen") }
            }
            ["on-actor", class, placement] => Self::Actor {
                class: i16::from_str_radix(class.trim_start_matches("0x"), 16)?,
                placement: placement.parse()?,
                witness: ActorWitness::Supporting,
            },
            ["wheel-dock", placement, x, y, z, radius, ticks_left] => {
                let centre: V3 = [x.parse()?, y.parse()?, z.parse()?];
                let radius: f32 = radius.parse()?;
                let ticks_left = ticks_left.parse()?;
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite()
                    && radius > 0.0 && ticks_left > 0, "Route wheel dock needs a finite location, positive radius and time");
                Self::Actor {
                    class: WHEEL_CLASS,
                    placement: placement.parse()?,
                    witness: ActorWitness::WheelDock { centre, radius, ticks_left },
                }
            }
            ["on-wheel", placement] => Self::Actor {
                class: WHEEL_CLASS,
                placement: placement.parse()?,
                witness: ActorWitness::WheelSupporting,
            },
            ["actors-near", count, class, radius] => {
                let class = i16::from_str_radix(class.trim_start_matches("0x"), 16)?;
                let count: usize = count.parse()?;
                let radius: f32 = radius.parse()?;
                anyhow::ensure!(count > 0 && radius.is_finite() && radius > 0.0,
                    "Route actor count and radius must be positive and the radius must be finite");
                Self::ActorsNear { class, count, radius }
            }
            ["crane-at", placement, x, y, radius] => {
                let centre: V3 = [x.parse()?, y.parse()?, 0.0];
                let radius: f32 = radius.parse()?;
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite() && radius > 0.0,
                    "Route crane needs finite coordinates and a positive radius");
                Self::Actor { class: CRANE_CLASS, placement: placement.parse()?, witness: ActorWitness::CraneAt { centre, radius } }
            }
            [kind @ ("location" | "hanging" | "swim-at"), x, y, z, radius] => {
                let centre: V3 = [x.parse()?, y.parse()?, z.parse()?];
                let radius: f32 = radius.parse()?;
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite() && radius > 0.0,
                    "Route location needs finite coordinates and a positive radius");
                match kind {
                    "hanging" => Self::Hanging { centre, radius },
                    "swim-at" => Self::SwimAt { centre, radius },
                    _ => Self::Location { centre, radius },
                }
            }
            ["rail-at", rail, x, y, z, radius] => {
                let centre: V3 = [x.parse()?, y.parse()?, z.parse()?];
                let radius: f32 = radius.parse()?;
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite() && radius > 0.0,
                    "Route rail needs finite coordinates and a positive radius");
                Self::RailAt { rail: rail.parse()?, centre, radius }
            }
            ["bike-at", laps, x, y, z, radius] => {
                let laps: i32 = laps.parse()?;
                let centre: V3 = [x.parse()?, y.parse()?, z.parse()?];
                let radius: f32 = radius.parse()?;
                anyhow::ensure!((0..=2).contains(&laps), "Route bike needs zero to two completed laps");
                anyhow::ensure!(centre.iter().all(|n| n.is_finite()) && radius.is_finite() && radius > 0.0,
                    "Route bike needs finite coordinates and a positive radius");
                Self::BikeAt { laps, centre, radius }
            }
            ["travel-menu"] => Self::TravelMenu,
            _ => anyhow::bail!("Invalid route condition {words:?}"),
        })
    }

    fn met(&self, play: &Play, traversing: bool, elapsed: u64) -> bool {
        let game = &play.game;
        match *self {
            Self::Elapsed(ticks) => elapsed >= ticks,
            Self::Playable(level) => traversing && game.level == level,
            Self::Item(item) => game.items.get(item).is_some_and(|&value| value != 0),
            Self::Hand { item, class } => traversing && play.hero.items.item == item
                && play.hero.items.hand.and_then(|id| play.mobys.as_ref()?.world.mobys.get(id))
                    .is_some_and(|moby| moby.o_class == class && moby.state < 0xfd),
            Self::Ammo { item, count, at_most } => game.ammo.get(item)
                .is_some_and(|&remaining| if at_most { remaining <= count } else { remaining == count }),
            Self::HeroState(state) => traversing && play.hero.state == state && play.hero.hp > 0,
            Self::Crystals(count) => game.crystals >= count,
            Self::Moonstones(count) => game.moonstones >= count,
            Self::Planet(planet) => game.planets.get(planet).is_some_and(|&value| value != 0),
            Self::Flag { index, mask } => game.flags.get(index).is_some_and(|&value| value & mask != 0),
            Self::Scene(scene) => game.scenes_seen.get(scene).copied().unwrap_or(false),
            Self::Actor { class, placement, ref witness } => play.mobys.as_ref().is_some_and(|mobys| {
                mobys.world.mobys.iter().filter(|m| m.o_class == class && m.pvar_index as i32 == placement).any(|m| {
                    match *witness {
                        ActorWitness::State(state) => m.state == state,
                        ActorWitness::Supporting => traversing && play.hero.grounded()
                            && play.hero.ground_moby == Some(m.index),
                        ActorWitness::WheelDock { centre, radius, ticks_left } =>
                            traversing && m.state == 2 && m.pv_i(WHEEL_STOP_TIMER) >= ticks_left
                                && wheel_platforms(&mobys.world, m).any(|platform| dist(platform.pos, centre) <= radius),
                        ActorWitness::WheelSupporting => traversing && play.hero.grounded()
                            && wheel_platforms(&mobys.world, m).any(|platform| play.hero.ground_moby == Some(platform.index)),
                        ActorWitness::Ahead(range) => {
                            let toward = sub(m.pos, play.hero.pos);
                            let distance = len(toward);
                            traversing && m.mode & mode::TARGET != 0 && distance <= range
                                && dot(toward, play.hero.rows[0]) >= 0.8 * distance
                        }
                        ActorWitness::DynamoLocked => traversing && play.hero.items.hand
                            .and_then(|hand| mobys.world.mobys.get(hand)).is_some_and(|dynamo| {
                                // The ready gadget keeps its target as a one-based actor index.
                                dynamo.o_class == rc_game::hero::items::DYNAMO_CLASS && dynamo.state == 1
                                    && dynamo.pv_i(0x18) == m.index as i32 + 1
                            }),
                        ActorWitness::TractorLocked => traversing
                            && rc_game::moby::classes::tractor::held(&mobys.world) == Some(m.index),
                        ActorWitness::Frozen(frozen) => m.state == 1 && (m.pv_b(0x14) != 0) == frozen,
                        ActorWitness::CraneAt { centre, radius } => play.hero.state == 0x31 && m.state == 2
                            && super::horizontal(m.pos, centre) <= radius && len(m.pv_v(CRANE_VELOCITY)) < 0.02,
                    }
                })
            }),
            Self::ActorsNear { class, count, radius } => traversing && play.mobys.as_ref().is_some_and(|mobys| {
                mobys.world.mobys.iter()
                    .filter(|m| m.o_class == class && m.state < 0x80 && dist(play.hero.pos, m.pos) <= radius)
                    .take(count).count() == count
            }),
            Self::Location { centre, radius } => traversing && play.hero.hp > 0 && !play.hero.damage.dead
                && play.hero.grounded() && dist(centre, play.hero.pos) <= radius,
            Self::Hanging { centre, radius } => traversing && matches!(play.hero.state, 0x18..=0x1a)
                && dist(centre, play.hero.pos) <= radius,
            Self::SwimAt { centre, radius } => traversing && matches!(play.hero.state, 0x32..=0x36)
                && dist(centre, play.hero.pos) <= radius,
            Self::RailAt { rail, centre, radius } => traversing && play.hero.hp > 0 && !play.hero.damage.dead
                && matches!(play.hero.state, 0x27 | 0x2a) && play.hero.grind.path == rail
                && dist(centre, play.hero.pos) <= radius,
            Self::BikeAt { laps, centre, radius } => traversing && play.mobys.as_ref().is_some_and(|mobys| {
                let world = &mobys.world;
                world.race.lap == laps && play.hero.vehicle.moby.and_then(|id| world.mobys.get(id))
                    .is_some_and(|m| m.o_class == race::BIKE && m.state == 2 && m.timer == 5 && dist(centre, m.pos) <= radius)
            }),
            Self::TravelMenu => game.travel.phase == Phase::Menu,
        }
    }
}

fn wheel_platforms<'a>(
    world: &'a rc_game::moby::MobyWorld,
    wheel: &'a rc_game::moby::Moby,
) -> impl Iterator<Item = &'a rc_game::moby::Moby> {
    (0..4).filter_map(|joint| {
        let index = usize::try_from(wheel.pv_i(joint * 4)).ok()?;
        world.mobys.get(index).filter(|platform| platform.o_class == WHEEL_PLATFORM_CLASS)
    })
}

#[derive(Debug)]
pub(super) struct Route {
    steps: Vec<Step>,
    reached: usize,
    jump: Option<Jump>,
    vault_started: Option<u64>,
    pad_tick: u64,
    wait_started: Option<u64>,
    walk_progress: Option<WalkProgress>,
    mark: Option<&'static str>,
    failed: bool,
}

#[derive(Debug)]
struct Jump {
    queued: u64,
    takeoff: Option<u64>,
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
        let route = route.trim();
        let route = route.strip_suffix(';').unwrap_or(route);
        let steps = route.split(';').map(|step| {
            if let Some((action @ ("pad" | "menu"), instructions)) = step.trim().split_once(char::is_whitespace) {
                let script = Script::parse(instructions).map_err(anyhow::Error::msg)?;
                anyhow::ensure!(script.has_remaining(0), "Empty guided {action} script");
                return Ok(if action == "pad" { Step::Pad(script) } else { Step::Menu(script) });
            }
            let words: Vec<_> = step.split_whitespace().collect();
            if let [action @ ("wait" | "aim" | "engage" | "race" | "race-line" | "travel" | "electrolyze" | "hack" | "giant-fight" | "fight" | "fight-close" | "shoot" | "thermanator" | "swim" | "swim-exit" | "grab-ledge" | "shimmy" | "crane" | "turret" | "turn-crank"), label, budget, condition @ ..] = words.as_slice() {
                anyhow::ensure!(!label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                    "Route wait labels use ASCII letters, digits and hyphens");
                let budget = budget.parse()?;
                anyhow::ensure!(budget > 0, "Route wait needs a positive tick budget");
                let (input, condition) = match (*action, condition) {
                    ("engage", _) => (WaitInput::Flight, condition),
                    ("race", _) => (WaitInput::Race, condition),
                    ("race-line", ["bike-at", ..]) => (WaitInput::RaceLine, condition),
                    ("race-line", _) => anyhow::bail!("Direct race steering needs a bike location"),
                    ("aim", ["actor-ahead", ..]) => (WaitInput::Aim, condition),
                    ("aim", _) => anyhow::bail!("Aim needs a targetable actor and range"),
                    ("travel", ["playable", ..]) => (WaitInput::Travel, condition),
                    ("travel", _) => anyhow::bail!("Travel needs a playable destination"),
                    ("electrolyze", _) => (WaitInput::Electrolyzer, condition),
                    ("hack", _) => (WaitInput::Hacker, condition),
                    ("swim", ["swim-at", ..]) => (WaitInput::Swim, condition),
                    ("swim", _) => anyhow::bail!("Swimming needs a swim-at location"),
                    ("swim-exit", ["location", ..]) => (WaitInput::SwimExit, condition),
                    ("swim-exit", _) => anyhow::bail!("A swim exit needs a dry landing location"),
                    ("grab-ledge", ["hanging", ..]) => (WaitInput::GrabLedge, condition),
                    ("grab-ledge", _) => anyhow::bail!("A ledge grab needs a hanging location"),
                    ("shimmy", ["hanging", ..]) => (WaitInput::Shimmy, condition),
                    ("shimmy", _) => anyhow::bail!("A shimmy needs a hanging location"),
                    ("crane", ["crane-at", ..]) => (WaitInput::Crane, condition),
                    ("crane", _) => anyhow::bail!("A crane move needs a crane location"),
                    ("turret", _) => (WaitInput::Turret, condition),
                    ("turn-crank", _) => (WaitInput::TurnCrank, condition),
                    ("giant-fight", _) => (WaitInput::GiantFight, condition),
                    (kind @ ("fight" | "fight-close"), [classes, witness @ ..]) => {
                        let classes = classes.split('+').map(|class| i16::from_str_radix(class, 16)).collect::<Result<_, _>>()?;
                        (WaitInput::Fight { classes, close_only: kind == "fight-close" }, witness)
                    }
                    ("shoot", [class, placement, height, range, witness @ ..]) => {
                        let class = i16::from_str_radix(class.trim_start_matches("0x"), 16)?;
                        let placement = placement.parse()?;
                        let height: f32 = height.parse()?;
                        let range: f32 = range.parse()?;
                        anyhow::ensure!(height.is_finite() && range.is_finite() && range > 0.0,
                            "A shooting target needs a finite height and positive finite range");
                        (WaitInput::Shoot { class, placement, height, range }, witness)
                    }
                    ("thermanator", [x, y, z, "thawed" | "frozen", _, _]) => {
                        let point: V3 = [x.parse()?, y.parse()?, z.parse()?];
                        anyhow::ensure!(point.iter().all(|v| v.is_finite()), "Thermanator aim needs finite coordinates");
                        (WaitInput::Thermanator(point), &condition[3..])
                    }
                    ("thermanator", _) => anyhow::bail!("A Thermanator step needs an aim point and a pool witness"),
                    ("shoot", _) => anyhow::bail!("A shooting target needs an actor class, placement, height, range and witness"),
                    _ => (WaitInput::Neutral, condition),
                };
                let condition = Condition::parse(condition)?;
                if let Condition::Elapsed(ticks) = condition {
                    anyhow::ensure!(ticks > 0 && ticks <= budget, "Route elapsed time must be within its tick budget");
                }
                if matches!(input, WaitInput::TurnCrank) {
                    anyhow::ensure!(matches!(condition, Condition::Actor {
                        class: rc_game::moby::classes::level26::crank::CLASS, witness: ActorWitness::State(4), ..
                    }), "A crank turn needs an authored crank in its finished state");
                }
                return Ok(Step::Wait { label: (*label).to_owned(), budget, condition, input });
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
            let (rest, buttons) = match rest {
                [options @ .., "hold", names] => {
                    let buttons = names.split('+').try_fold(0, |buttons, name| {
                        button_named(name).map(|button| buttons | button)
                            .ok_or_else(|| anyhow::anyhow!("Unknown held button {name:?}"))
                    })?;
                    (options, buttons)
                }
                _ => (rest, 0),
            };
            match (*action, rest) {
                ("walk" | "walk-surface" | "walk-sphere" | "run-sphere", []) => Ok(Step::Walk {
                    goal, buttons, obstacles: Vec::new(), slalom: None,
                    along_surface: *action != "walk", full_stick: *action == "run-sphere",
                }),
                ("walk", ["vault", classes, options @ ..]) if buttons == 0 => {
                    let obstacles = classes.split('+').map(|class| i16::from_str_radix(class, 16)).collect::<Result<_, _>>()?;
                    let slalom = match options {
                        [] => None,
                        ["slalom", class] => Some(i16::from_str_radix(class, 16)?),
                        _ => anyhow::bail!("Invalid route vault options: {step:?}"),
                    };
                    Ok(Step::Walk { goal, buttons: 0, obstacles, slalom, along_surface: false, full_stick: false })
                }
                ("jump" | "jump-surface" | "jump-sphere", [] | [_] | [_, "high" | "single" | "long" | "glide"]) => {
                    anyhow::ensure!(buttons & button::CROSS == 0, "A jump controls its own Cross input");
                    let radius: f32 = rest.first().map_or(Ok(0.9), |radius| radius.parse())?;
                    anyhow::ensure!(radius.is_finite() && radius > 0.0, "Invalid landing radius: {step:?}");
                    let timing = match rest.get(1) {
                        Some(&"high") => JumpTiming::High,
                        Some(&"long") => JumpTiming::Long,
                        Some(&"single") => JumpTiming::Single,
                        Some(&"glide") => JumpTiming::Glide,
                        _ => JumpTiming::Double,
                    };
                    Ok(Step::Jump { goal, radius, timing, buttons, along_surface: *action != "jump" })
                }
                _ => anyhow::bail!("Invalid route step: {step:?}"),
            }
        }).collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Self { steps, reached: 0, jump: None, vault_started: None, pad_tick: 0, wait_started: None, walk_progress: None, mark: None, failed: false })
    }

    pub(super) fn progress(&self) -> (usize, usize) { (self.reached, self.steps.len()) }

    pub(super) fn append(&mut self, source: &str) -> anyhow::Result<()> {
        let continuation = Self::parse(source)?;
        self.steps.extend(continuation.steps);
        Ok(())
    }

    pub(super) fn replace_pending(&mut self, source: &str) -> anyhow::Result<()> {
        let mut replacement = Self::parse(source)?;
        self.steps.truncate(self.reached);
        self.steps.append(&mut replacement.steps);
        replacement.steps = std::mem::take(&mut self.steps);
        replacement.reached = self.reached;
        *self = replacement;
        Ok(())
    }

    pub(super) fn finished(&self) -> bool { self.failed || self.reached == self.steps.len() }

    pub(super) fn controls_ledge(&self) -> bool {
        !self.failed && matches!(self.steps.get(self.reached),
            Some(Step::Pad(_) | Step::Wait { input: WaitInput::GrabLedge | WaitInput::Shimmy, .. }))
    }

    pub(super) fn controls_menu(&self) -> bool {
        !self.failed && matches!(self.steps.get(self.reached), Some(Step::Menu(_) | Step::Wait { .. }))
    }

    pub(super) fn take_mark(&mut self) -> Option<&'static str> { self.mark.take() }

    pub(super) fn abort(&mut self) { self.failed = true; }

    pub(super) fn pad(&mut self, play: &Play, forward: V3, collision: Option<&Collision>, tick: u64, traversing: bool) -> PadInput {
        let (hero, level) = (&play.hero, play.game.level);
        let neutral = PadInput::neutral();
        let puzzle = play.game.scenes.mode == rc_game::moby::classes::electrolyzer::MODE;
        let pause_or_world_menu = play.qa_pause_open()
            || play.game.travel.phase == Phase::Menu || play.game.arena_menu.is_some();
        let menu = pause_or_world_menu || play.vendor.menu.as_ref().is_some_and(|menu| menu.sub == 1);
        let menu_open = pause_or_world_menu || play.vendor.menu.is_some() || play.game.vendor_open.is_some()
            || play.game.vendor_virtual.is_some();
        while let Some(step) = self.steps.get(self.reached).filter(|_| !self.failed) {
            let pos = super::position(play.qa_ship().map_or(hero.pos, |ship| ship.pos));
            let supported = hero.grounded() && !(hero.surf.sand || hero.surf.hot || hero.surf.pit || hero.surf.deep);
            // Hand off between field and menu scripts as soon as the menu changes.
            let script_ended = self.pad_tick != 0 && match step {
                Step::Pad(_) => menu,
                Step::Menu(_) => !menu_open,
                _ => false,
            };
            let ready = match step {
                Step::Wait { .. } => true,
                Step::Menu(script) => menu || script_ended || !script.has_remaining(self.pad_tick),
                Step::Pad(script) => traversing || puzzle || script_ended || !script.has_remaining(self.pad_tick),
                _ => traversing,
            };
            if !ready {
                if matches!(step, Step::Menu(_)) && self.pad_tick == 0 {
                    let start = *self.wait_started.get_or_insert(tick);
                    if tick - start >= MENU_OPEN_LIMIT_TICKS {
                        println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"menu-did-not-open\",\"pos\":{pos:?}}}", self.reached);
                        self.abort();
                        self.mark = Some("route_blocked");
                    }
                }
                return neutral;
            }
            match *step {
                Step::Wait { ref label, budget, ref condition, ref input } => {
                    let start = *self.wait_started.get_or_insert(tick);
                    let elapsed = tick - start;
                    if !condition.met(play, traversing, elapsed) {
                        if elapsed >= budget {
                            println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"{label}\",\"pos\":{pos:?},\"elapsed_ticks\":{elapsed},\"budget_ticks\":{budget}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_blocked");
                        } else {
                            return match input {
                                WaitInput::Aim if traversing => aim_at_actor(play, pos, forward, condition),
                                WaitInput::Flight if traversing => flight_combat(play),
                                WaitInput::Race if traversing => race_input(play, forward, collision, None),
                                WaitInput::RaceLine if traversing => {
                                    let Condition::BikeAt { centre, .. } = condition else { return neutral; };
                                    race_input(play, forward, collision, Some(*centre))
                                }
                                WaitInput::Travel => travel_input(play, condition),
                                WaitInput::Electrolyzer if puzzle => electrolyzer_input(play),
                                WaitInput::Hacker if puzzle => play.game.hacker.board.as_ref()
                                    .and_then(rc_game::hacker::Board::solution_stick)
                                    .map_or(neutral, |[x, y]| neutral.stick(x, y)),
                                WaitInput::GiantFight if traversing => mothership_combat(play),
                                WaitInput::Fight { classes, close_only } if traversing => ground_combat(play, forward, classes, *close_only),
                                WaitInput::Shoot { class, placement, height, range } if traversing =>
                                    aimed_shot(play, collision, *class, *placement, *height, *range),
                                WaitInput::Thermanator(point) if traversing => thermanator_input(play, *point, condition),
                                WaitInput::Crane if play.hero.state == 0x31 => crane_input(play, condition),
                                WaitInput::Turret if traversing => turret_combat(play),
                                WaitInput::TurnCrank if traversing || play.hero.state == 0x37 => crank_input(play, condition),
                                WaitInput::Swim | WaitInput::SwimExit if traversing => {
                                    let (Condition::SwimAt { centre, .. } | Condition::Location { centre, .. }) = condition else { return neutral; };
                                    swim_input(play, pos, *centre, forward, matches!(input, WaitInput::SwimExit))
                                }
                                WaitInput::GrabLedge if traversing && !matches!(hero.state, 0x17..=0x1a) => {
                                    let Condition::Hanging { centre, .. } = condition else { return neutral; };
                                    let attempt_tick = elapsed % 100;
                                    let input = steer(pos, *centre, forward, 1.0);
                                    if JumpTiming::Double.holds_cross(attempt_tick) {
                                        input.press(button::CROSS)
                                    } else { input }
                                }
                                WaitInput::Shimmy if traversing && matches!(hero.state, 0x18..=0x1a) => {
                                    let Condition::Hanging { centre, .. } = condition else { return neutral; };
                                    steer(pos, *centre, forward, 1.0)
                                }
                                _ => neutral,
                            };
                        }
                        return neutral;
                    }
                    self.wait_started = None;
                    let fixed_delay = matches!(condition, Condition::Elapsed(_));
                    println!("RC_QA {{\"event\":\"route_gate\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"{label}\",\"pos\":{pos:?},\"elapsed_ticks\":{elapsed},\"budget_ticks\":{budget},\"fixed_delay\":{fixed_delay}}}", self.reached);
                    self.mark = Some("route_condition");
                }
                Step::Pad(ref script) | Step::Menu(ref script) => {
                    self.wait_started = None;
                    if !script_ended && script.has_remaining(self.pad_tick) {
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
                Step::Walk { goal, mut buttons, ref obstacles, slalom, along_surface, full_stick } => {
                    let distance = dist(pos, goal);
                    let at_destination = if along_surface { distance <= 0.55 } else { near(pos, goal, 0.35) };
                    if !supported || !at_destination {
                        let progress = self.walk_progress.get_or_insert(WalkProgress { closest: distance, stalled_ticks: 0 });
                        if progress.stalled(distance) {
                            println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"walk-stalled\",\"pos\":{pos:?}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_blocked");
                            return neutral;
                        }
                        // Keep a running approach when the next step is a jump.
                        let run_up = matches!(self.steps.get(self.reached + 1), Some(Step::Jump { .. }));
                        let remaining = if along_surface { distance } else { super::horizontal(pos, goal) };
                        let pace = if run_up { 1.0 } else { (remaining * 1.5).min(1.0) };
                        let mut steer_to = goal;
                        if !obstacles.is_empty() {
                            let (lane, vault) = obstacle_course(play, goal, obstacles, slalom);
                            steer_to = lane;
                            if self.vault_started.is_some_and(|start| tick - start >= 30) && supported {
                                self.vault_started = None;
                            }
                            if self.vault_started.is_none() && supported && hero.land_lag == 0 && vault {
                                self.vault_started = Some(tick);
                            }
                            if self.vault_started.is_some_and(|start| matches!(tick - start, 0..=15 | 22..=29)) {
                                buttons |= button::CROSS;
                            }
                        }
                        let input = if along_surface && hero.gravity.mode != 0 {
                            steer_on_surface(play, pos, steer_to, if full_stick { 1.0 } else { pace }, full_stick)
                        } else {
                            steer(pos, steer_to, forward, pace)
                        };
                        return input.press(buttons);
                    }
                }
                Step::Jump { goal, radius, timing, mut buttons, along_surface } => {
                    let jump = self.jump.get_or_insert(Jump { queued: tick, takeoff: None, airborne: false });
                    if tick - jump.queued >= JUMP_LIMIT_TICKS {
                        println!("RC_QA {{\"event\":\"route_blocked\",\"level\":{level},\"tick\":{tick},\"index\":{},\"label\":\"jump-stalled\",\"pos\":{pos:?}}}", self.reached);
                        self.abort();
                        self.mark = Some("route_blocked");
                        return neutral;
                    }
                    if jump.takeoff.is_none() {
                        if !supported || hero.land_lag > 0 { return neutral.press(buttons); }
                        println!("RC_QA {{\"event\":\"route_takeoff\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
                    }
                    let duration = tick - *jump.takeoff.get_or_insert(tick);
                    jump.airborne |= hero.air_ticks > 2;
                    let along_surface = along_surface && hero.gravity.mode != 0;
                    let at_goal = |r| if along_surface { dist(pos, goal) <= r } else { near(pos, goal, r) };
                    let steer_to_goal = |from: V3, speed: f32| {
                        if along_surface {
                            let pace = (len(hero.flat(sub(goal, from))) * speed).min(1.0);
                            steer_on_surface(play, from, goal, pace, false)
                        } else {
                            let pace = (super::horizontal(from, goal) * speed).min(1.0);
                            steer(from, goal, forward, pace)
                        }
                    };
                    // A tilting platform can briefly lose contact during jump wind-up.
                    // Give the jump input time to take effect before judging the touchdown.
                    if duration > timing.landing_check_after() && jump.airborne && supported {
                        if !at_goal(radius.max(2.0)) {
                            println!("RC_QA {{\"event\":\"route_miss\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
                            self.abort();
                            self.mark = Some("route_miss");
                            return neutral;
                        }
                        if !at_goal(radius) {
                            // A safe edge landing can finish with a short walk to the target.
                            return steer_to_goal(pos, 1.5).press(buttons);
                        }
                    } else {
                        // Re-aim on every tick and start braking before reaching the pad.
                        let brake_at = add(pos, scale(hero.vel, 7.0));
                        if matches!(timing, JumpTiming::Long) && matches!(duration, 2..=4) {
                            buttons |= button::R1;
                        }
                        let input = steer_to_goal(brake_at, 1.4).press(buttons);
                        return if timing.holds_cross(duration) { input.press(button::CROSS) } else { input };
                    }
                }
            }
            println!("RC_QA {{\"event\":\"route_step\",\"level\":{level},\"tick\":{tick},\"index\":{},\"pos\":{pos:?}}}", self.reached);
            self.reached += 1;
            self.jump = None;
            self.vault_started = None;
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

fn swim_input(play: &Play, pos: V3, goal: V3, forward: V3, exiting: bool) -> PadInput {
    let hero = &play.hero;
    let remaining = super::horizontal(pos, goal);
    let input = steer(pos, goal, forward, (remaining * 0.5).min(1.0));
    let altitude = goal[2] - (pos[2] + hero.vel[2] * 10.0);
    match hero.state {
        0x32..=0x34 if altitude > 0.45 => input.press(button::CROSS),
        0x35 | 0x36 if exiting && play.pad.held & button::CROSS == 0 => input.press(button::CROSS),
        0x32..=0x34 if altitude < -0.45 => input.press(button::SQUARE),
        0x35 | 0x36 if altitude < -0.75 && play.pad.held & button::SQUARE == 0 => input.press(button::SQUARE),
        _ => input,
    }
}

fn aim_at_actor(play: &Play, pos: V3, forward: V3, condition: &Condition) -> PadInput {
    let Condition::Actor { class, placement, witness: ActorWitness::Ahead(range) } = *condition else {
        return PadInput::neutral();
    };
    let actor = play.mobys.as_ref().and_then(|mobys| mobys.world.mobys.iter().find(|m| {
        m.o_class == class && m.pvar_index as i32 == placement && m.mode & mode::TARGET != 0
            && m.state < 0x80 && dist(pos, m.pos) <= range
    }));
    actor.map_or_else(PadInput::neutral, |m| steer(pos, m.pos, forward, 0.45))
}

fn steer_on_surface(play: &Play, from: V3, goal: V3, pace: f32, full_stick: bool) -> PadInput {
    let hero = &play.hero;
    let neutral = PadInput::neutral();
    let rows = play.game.cameras.hero_view().map_or(play.camera.rows, |view| view.1);
    let left = hero.flat(rows[1]);
    let ahead = hero.flat(rows[0]);
    let toward = hero.flat(sub(goal, from));
    // Resolve the tangent direction into the camera axes projected onto the surface.
    let (ll, la, aa) = (dot(left, left), dot(left, ahead), dot(ahead, ahead));
    let (tl, ta) = (dot(toward, left), dot(toward, ahead));
    let (x, y) = if ll * aa - la * la > 0.001 {
        (aa * tl - la * ta, ll * ta - la * tl)
    } else {
        (tl, ta)
    };
    // A full DualShock deflection reaches the edge of the square axis range.
    let length = if full_stick { x.abs().max(y.abs()) } else { x.hypot(y) };
    if length <= 1e-4 { return neutral; }
    neutral.stick(-pace * x / length, -pace * y / length)
}

fn travel_input(play: &Play, condition: &Condition) -> PadInput {
    use std::cmp::Ordering::{Equal, Greater, Less};

    let neutral = PadInput::neutral();
    let Condition::Playable(destination) = *condition else { return neutral; };
    let game = &play.game;
    let menu = &game.travel.menu;
    if game.travel.phase != Phase::Menu || menu.fade < menu.fade_frames { return neutral; }
    let Some(row) = travel::map_rows(game).iter().position(|&planet| planet == destination) else { return neutral; };
    let button = match menu.page {
        Page::Map => match menu.row.cmp(&row) {
            Less => button::DOWN,
            Equal => button::CROSS,
            Greater => button::UP,
        },
        Page::Planet => match menu.selected.cmp(&destination) {
            Less => button::R1,
            Equal => button::CROSS,
            Greater => button::L1,
        },
    };
    if play.pad.held & button != 0 { neutral } else { neutral.press(button) }
}

fn crane_input(play: &Play, condition: &Condition) -> PadInput {
    let neutral = PadInput::neutral();
    let Condition::Actor { class, placement, witness: ActorWitness::CraneAt { centre, radius } } = *condition else {
        return neutral;
    };
    let Some(crane) = play.mobys.as_ref().and_then(|mobys| mobys.world.mobys.iter()
        .find(|m| m.o_class == class && m.pvar_index as i32 == placement && m.state == 2))
    else { return neutral; };
    let predicted = add(crane.pos, scale(crane.pv_v(CRANE_VELOCITY), 14.0));
    let distance = super::horizontal(predicted, centre);
    if distance <= radius * 0.5 { return neutral; }
    let heading = (centre[1] - predicted[1]).atan2(centre[0] - predicted[0]);
    let yaw = play.game.cameras.view_euler().1[2] + std::f32::consts::FRAC_PI_2;
    let (side, ahead) = (heading - yaw).sin_cos();
    let pace = (distance * 0.6).clamp(0.27, 1.0);
    neutral.stick(-ahead * pace, side * pace)
}

fn crank_input(play: &Play, condition: &Condition) -> PadInput {
    let neutral = PadInput::neutral();
    let Condition::Actor { class, placement, .. } = *condition else { return neutral; };
    let Some(crank) = play.mobys.as_ref().and_then(|mobys| mobys.world.mobys.iter()
        .find(|m| m.o_class == class && m.pvar_index as i32 == placement && matches!(m.state, 1 | 2)))
    else { return neutral; };
    let hero = &play.hero;
    if crank.state == 1 {
        let offset = sub(crank.pos, hero.pos);
        let range = len(offset);
        // The route handles crossings. Only line up with the crank on its own platform.
        if range > 4.0 || !hero.grounded() { return neutral; }
        let facing = dot(unit(hero.flat(offset)), hero.rows[0]);
        if range > 1.4 || facing < 0.15 {
            return steer_on_surface(play, hero.pos, crank.pos, 0.42, false);
        }
        if play.pad.held & button::SQUARE == 0 && hero.items.thrown == 0 {
            return neutral.press(button::SQUARE);
        }
        return neutral;
    }
    if hero.state != 0x37 { return neutral; }
    let around = cross(crank.rows[2], sub(hero.pos, crank.pos));
    let rows = play.game.cameras.hero_view().map_or(play.camera.rows, |view| view.1);
    let x = -dot(around, rows[1]);
    let y = -dot(around, rows[0]);
    let length = x.hypot(y);
    if length <= 1e-4 { return neutral; }
    neutral.stick(x / length, y / length)
}

fn obstacle_course(play: &Play, goal: V3, obstacles: &[i16], slalom: Option<i16>) -> (V3, bool) {
    let Some(mobys) = &play.mobys else { return (goal, false); };
    let pos = play.hero.pos;
    let direction = unit([goal[0] - pos[0], goal[1] - pos[1], 0.0]);
    let left = [-direction[1], direction[0], 0.0];
    let mut lane = goal;
    let mut nearest = 5.8;
    let mut vault = false;
    for m in &mobys.world.mobys {
        if m.state >= 0x80 || m.draw_dist == 0 { continue; }
        if !obstacles.contains(&m.o_class) && Some(m.o_class) != slalom { continue; }
        let offset = sub(m.pos, pos);
        if offset[2].abs() > 2.5 || dot(left, offset).abs() > 3.5 { continue; }
        let ahead = dot(direction, offset);
        if Some(m.o_class) == slalom && (-1.15..nearest).contains(&ahead) {
            // The tall racks occupy one half of the corridor. Their placement
            // turns the open side with them.
            let opening = add(m.pos, scale(m.rows[1], 2.4));
            lane = add(add(pos, scale(direction, 1.55)), scale(left, dot(left, sub(opening, pos))));
            nearest = ahead;
        }
        vault |= obstacles.contains(&m.o_class) && (0.0..=3.8).contains(&ahead);
    }
    (lane, vault)
}

fn electrolyzer_input(play: &Play) -> PadInput {
    let (Some(hud), Some(mobys)) = (play.game.puzzle.hud, play.mobys.as_ref()) else {
        return PadInput::neutral();
    };
    if !hud.needs_flip(&mobys.world, &mobys.level) { return PadInput::neutral(); }
    let flip = if play.pad.held & button::CIRCLE == 0 { button::CIRCLE } else { button::SQUARE };
    PadInput::neutral().press(flip)
}

fn mothership_combat(play: &Play) -> PadInput {
    let neutral = PadInput::neutral();
    let Some(mobys) = &play.mobys else { return neutral; };
    let hero = &play.hero;
    let world = &mobys.world;
    let orbit = &world.level23;
    let Some(boss) = orbit.boss.and_then(|id| world.mobys.get(id)) else { return neutral; };
    if boss.pv_f(0x20) <= 0.0 { return neutral; }

    if orbit.guarded && orbit.drones_out > 4 {
        let drone = orbit.drones.iter().filter_map(|&id| world.mobys.get(id))
            .filter(|m| m.mode & 1 == 0 && (5..=11).contains(&m.state))
            .min_by(|a, b| dist(hero.pos, a.pos).total_cmp(&dist(hero.pos, b.pos)));
        if let Some(drone) = drone {
            let toward = hero.flat(sub(drone.pos, hero.pos));
            if len(toward) <= 9.0 && dot(unit(toward), hero.rows[0]) > 0.78 {
                if play.pad.held & button::SQUARE == 0 { return neutral.press(button::SQUARE); }
                return neutral;
            }
            return steer_on_surface(play, hero.pos, drone.pos, 1.0, false);
        }
    }

    if hero.giant.counts[2] < 10 {
        // Gun charge is pickup row 1. The game awards it from within 12 units.
        let charge = orbit.pickups.slots[1].iter().flatten().filter_map(|&id| world.mobys.get(id))
            .min_by(|a, b| dist(hero.pos, a.pos).total_cmp(&dist(hero.pos, b.pos)));
        if let Some(charge) = charge {
            return steer_on_surface(play, hero.pos, charge.pos, 1.0, true);
        }
    }
    let offset = sub(orbit.aim, hero.pos);
    let tangent = hero.flat(offset);
    let range = len(tangent);
    let aligned = dot(unit(tangent), hero.rows[0]) > 0.88;
    let core_phase = boss.pv_i(0x60c) == -1;
    if core_phase && boss.pv_i(0x610) == 0 && orbit.ring {
        // Stay airborne over the shock ring and keep the hull in view.
        let mut input = if range > 24.0 {
            steer_on_surface(play, hero.pos, orbit.aim, 1.0, false)
        } else if !aligned {
            steer_on_surface(play, hero.pos, orbit.aim, 0.48, false)
        } else if boss.drawn == 0 {
            let flank = add(hero.pos, cross(hero.rows[2], offset));
            steer_on_surface(play, hero.pos, flank, 0.8, false)
        } else {
            neutral
        };
        if hero.grounded() && play.pad.held & button::CROSS == 0 {
            input = input.press(button::CROSS);
        }
        if aligned && range <= 43.0 && boss.drawn != 0 && !orbit.guarded {
            input = input.press(button::CIRCLE);
        }
        return input;
    }

    // The core can be on the other side of the moon. Tangent distance
    // alone also looks short when the terrain is between Clank and the core.
    let approach = range > 43.0 || (core_phase && (len(offset) > 60.0 || boss.drawn == 0));
    if aligned && !approach && boss.drawn != 0 && !orbit.guarded {
        return neutral.press(button::CIRCLE);
    }
    if approach || !aligned {
        let pace = if approach { 1.0 } else { 0.5 };
        return steer_on_surface(play, hero.pos, orbit.aim, pace, false);
    }
    neutral
}

fn ground_combat(play: &Play, camera: V3, classes: &[i16], close_only: bool) -> PadInput {
    let Some(mobys) = &play.mobys else { return PadInput::neutral(); };
    let hero = &play.hero;
    if hero.mode == 2 { return giant_combat(play, classes); }
    let on_surface = hero.gravity.mode != 0;
    let target = mobys.world.mobys.iter()
        .filter(|m| m.state < 0x80 && m.mode & mode::TARGET != 0 && classes.contains(&m.o_class))
        .filter_map(|m| {
            let offset = sub(m.pos, hero.pos);
            let range = len(offset);
            let lateral = hero.flat(offset);
            (range < 36.0 && len(sub(offset, lateral)) < 6.0).then_some((m.pos, range, unit(lateral)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((target, range, direction)) = target else { return PadInput::neutral(); };
    let aimed = dot(direction, hero.rows[0]) >= 0.91;
    // Possessed Receiver Bots fire with Square and do not use Ratchet's ammo.
    let fire = if close_only {
        None
    } else if hero.mode == 4 && hero.hypno.class == rc_game::hero::hypno::GUNNER {
        Some(button::SQUARE)
    } else if hero.items.held_row().is_some_and(|row| row.ammo) && hero.items.ammo_left {
        Some(button::CIRCLE)
    } else {
        None
    };
    let reach = if close_only { 3.0 } else if fire.is_some() { 15.0 } else { 7.5 };
    if range > reach || !aimed {
        let pace = if range > reach { 1.0 } else { 0.45 };
        return if on_surface {
            steer_on_surface(play, hero.pos, target, pace, false)
        } else {
            steer(hero.pos, target, camera, pace)
        };
    }
    if let Some(fire) = fire {
        PadInput::neutral().press(fire)
    } else if close_only {
        if play.pad.held & button::SQUARE == 0 {
            PadInput::neutral().press(button::SQUARE)
        } else {
            PadInput::neutral()
        }
    } else {
        let mut input = PadInput::neutral().press(button::R1);
        if hero.items.thrown == 0 && play.pad.held & button::SQUARE == 0 {
            input = input.press(button::SQUARE);
        }
        input
    }
}

fn giant_combat(play: &Play, classes: &[i16]) -> PadInput {
    let neutral = PadInput::neutral();
    let Some(mobys) = &play.mobys else { return neutral; };
    let hero = &play.hero;
    // Rivals can be below the player's tangent plane on the far side of an arena.
    let target = mobys.world.mobys.iter()
        .filter(|m| m.state < 0x80 && m.mode & 1 == 0 && classes.contains(&m.o_class))
        .filter_map(|m| {
            let offset = sub(m.pos, hero.pos);
            let range = len(offset);
            (range < 120.0).then_some((m.pos, range, unit(hero.flat(offset))))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((target, range, direction)) = target else { return neutral; };
    let aimed = dot(direction, hero.rows[0]) >= 0.91;
    let mut input = if range > 8.0 || !aimed {
        steer_on_surface(play, hero.pos, target, if range > 8.0 { 0.9 } else { 0.42 }, false)
    } else {
        neutral
    };
    if aimed && range < 8.0 {
        if play.pad.held & button::SQUARE == 0 { input = input.press(button::SQUARE); }
    } else if aimed && range < 28.0 && hero.giant.counts[3] > 0 && hero.giant.special.is_none() {
        if play.pad.held & button::TRIANGLE == 0 { input = input.press(button::TRIANGLE); }
    } else if aimed && range < 55.0 && hero.giant.counts[2] > 0 {
        input = input.press(button::CIRCLE);
    }
    input
}

fn aimed_shot(play: &Play, collision: Option<&Collision>, class: i16, placement: i32, height: f32, range: f32) -> PadInput {
    let neutral = PadInput::neutral();
    let hero = &play.hero;
    let Some(actor) = play.mobys.as_ref().and_then(|mobys| mobys.world.mobys.iter().find(|m| {
        m.o_class == class && m.pvar_index as i32 == placement && m.mode & mode::TARGET != 0 && m.state < 0x80
    })) else { return neutral; };
    if !hero.items.ammo_left || !hero.items.held_row().is_some_and(|row| row.ammo) { return neutral; }

    let aim = neutral.press(button::L1);
    if hero.view_lock == 0 { return aim; }
    let [forward, _, _] = play.game.cameras.fp.rows;
    let eye = play.game.cameras.fp.pos;
    let point = add(actor.pos, [0.0, 0.0, height]);
    let offset = sub(point, eye);
    let (yaw, pitch) = aim_error(forward, offset);
    let input = aim.rstick((-yaw * 8.0).clamp(-1.0, 1.0), (pitch * 8.0).clamp(-1.0, 1.0));
    if yaw.abs() < 0.045 && pitch.abs() < 0.055 && len(offset) <= range
        && collision.is_none_or(|mesh| coll_line(mesh, eye, point, QueryFlags(4)).is_none())
    {
        input.press(button::CIRCLE)
    } else {
        input
    }
}

fn aim_error(forward: V3, offset: V3) -> (f32, f32) {
    let angle = |v: V3| v[2].atan2(v[0].hypot(v[1]));
    let yaw = sub_rot(offset[1].atan2(offset[0]), forward[1].atan2(forward[0]));
    (yaw, angle(offset) - angle(forward))
}

fn thermanator_input(play: &Play, point: V3, condition: &Condition) -> PadInput {
    use rc_game::moby::classes::thermanator::HAND_CLASS;
    let neutral = PadInput::neutral();
    let Some(world) = play.mobys.as_ref().map(|mobys| &mobys.world) else { return neutral; };
    let Some(hand) = play.hero.items.hand.and_then(|id| world.mobys.get(id)).filter(|m| m.o_class == HAND_CLASS) else {
        return neutral;
    };
    let Condition::Actor { class, placement, witness: ActorWitness::Frozen(frozen) } = *condition else { return neutral; };
    let Some(pool) = world.mobys.iter().find(|m| m.o_class == class && m.pvar_index as i32 == placement) else {
        return neutral;
    };
    let aim = neutral.press(button::L1);
    if (pool.pv_b(0x14) != 0) == frozen { return aim; }
    // Pause the aim once the shot's arc has found the pool, including any patch linked to its group.
    let hit = usize::try_from(hand.pv_i(0x54)).ok().and_then(|index| index.checked_sub(1)).and_then(|index| world.mobys.get(index));
    if hand.pv_i(0x40) != 0 && hit.is_some_and(|m| m.o_class == class
        && (m.index == pool.index || (pool.group >= 0 && m.group == pool.group))) {
        return aim.press(button::CIRCLE);
    }
    if play.hero.view_lock == 0 { return aim; }
    let view = &play.game.cameras.fp;
    let (yaw, pitch) = aim_error(view.rows[0], sub(point, view.pos));
    aim.rstick((-yaw * 8.0).clamp(-1.0, 1.0), (pitch * 8.0).clamp(-1.0, 1.0))
}

fn race_input(play: &Play, camera: V3, collision: Option<&Collision>, waypoint: Option<V3>) -> PadInput {
    let neutral = PadInput::neutral();
    let Some(mobys) = &play.mobys else { return neutral; };
    let world = &mobys.world;
    let Some(bike) = play.hero.vehicle.moby.and_then(|id| world.mobys.get(id)) else { return neutral; };
    if bike.o_class != race::BIKE || bike.state != 2 || bike.timer != 5 { return neutral; }
    if let Some(target) = waypoint {
        return race_steering(bike, camera, target, sub(target, bike.pos));
    }

    let set = race::RouteSet::of(bike);
    let paths = &world.race.paths;
    let link = bike.pv_i(0x314) as usize;
    let route = set.links.get(link).copied().unwrap_or(set.main);
    let step = paths.step(route);
    let length = (paths.count(route) - 1) as f32 * step;
    if length <= 0.0 { return neutral; }
    // The main route is a loop. On a shortcut, follow its own points until it rejoins.
    let on_main = route == set.main;
    let progress = if on_main { bike.pv_f(0x310) } else { bike.pv_i(0x318) as f32 * step };
    let ahead = |offset| {
        let t: f32 = progress + offset;
        let t = if on_main { t.rem_euclid(length) } else { t.min(length) };
        race::along(paths, route, t).2
    };
    let near = ahead(7.0);
    let far = ahead(19.0);
    let forward = unit(sub(near, bike.pos));
    let pickup = world.groups.get(bike.pv_i(0x25c) as usize).into_iter().flatten()
        .filter_map(|&id| world.mobys.get(id as usize))
        .filter(|m| m.o_class == 0x0a99 && m.pv_i(0) == 0)
        .filter_map(|m| {
            let offset = sub(m.pos, bike.pos);
            let alongside = dot(offset, forward);
            let off_course = len(sub(offset, scale(forward, alongside)));
            (alongside > 0.0 && alongside < 17.0 && off_course < 6.0).then_some((m.pos, len(offset)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    // Route progress is measured down the centre of the track, even through obstacles.
    // Try lanes on either side with the same height as the route's authored points.
    let bend = sub(far, near);
    let side = unit(cross([0.0, 0.0, 1.0], bend));
    let lane = collision.and_then(|mesh| {
        let source = add(bike.pos, [0.0, 0.0, 0.7]);
        [0.0, -5.0, 5.0, -9.0, 9.0].into_iter().find_map(|offset| {
            let lane = scale(side, offset);
            let waypoint = add(near, lane);
            let point = add(waypoint, [0.0, 0.0, 1.0]);
            let end = add(add(far, lane), [0.0, 0.0, 1.0]);
            (coll_line(mesh, source, point, QueryFlags(4)).is_none()
                && coll_line(mesh, point, end, QueryFlags(4)).is_none()).then_some(waypoint)
        })
    }).unwrap_or(near);
    let target = if bike.pv_i(0x33c) < 3 { pickup.map_or(lane, |(point, _)| point) } else { lane };
    race_steering(bike, camera, target, bend)
}

fn race_steering(bike: &rc_game::moby::Moby, camera: V3, target: V3, bend: V3) -> PadInput {
    let to = sub(target, bike.pos);
    let heading = to[1].atan2(to[0]);
    let turn = sub_rot(heading, bike.rot[2]).abs();
    let upcoming = sub_rot(bend[1].atan2(bend[0]), heading).abs();
    let mut input = steer(bike.pos, target, camera, 1.0);
    if turn < 0.7 { input = input.press(button::CROSS); }
    if turn < 0.2 && upcoming < 0.22 { input = input.press(button::R1); }
    input
}

fn turret_combat(play: &Play) -> PadInput {
    use rc_game::moby::classes::level16::{boss, turret};

    let neutral = PadInput::neutral();
    let (Some(riding), Some(mobys)) = (play.hero.riding(), &play.mobys) else { return neutral; };
    let mobys = &mobys.world.mobys;
    if !mobys.get(riding).is_some_and(|m| m.o_class == turret::GUN && m.state == 3) { return neutral; }
    let Some(mech) = mobys.iter().find(|m| m.o_class == boss::CLASS && m.sub_state != 0 && m.state < 17) else {
        return neutral;
    };
    // The walker origin follows the ground at its feet. Target the chassis above it.
    let (eye, [forward, _, _]) = play.game.cameras.last_view;
    let to = sub(add(mech.pos, [0.0, 0.0, 24.0]), eye);
    let yaw = sub_rot(to[1].atan2(to[0]), forward[1].atan2(forward[0]));
    let pitch = to[2].atan2(to[0].hypot(to[1])) - forward[2].atan2(forward[0].hypot(forward[1]));
    let pad = neutral.stick((-yaw * 3.0).clamp(-1.0, 1.0), (pitch * 4.0).clamp(-1.0, 1.0));
    if yaw.abs() < 0.23 && pitch.abs() < 0.18 && len(to) <= 120.0 { pad.press(button::SQUARE) } else { pad }
}

fn flight_combat(play: &Play) -> PadInput {
    use rc_game::moby::classes::level05::ships as feltzin;
    use rc_game::moby::classes::level10::{carrier, ships as hrugis};
    use rc_game::moby::classes::level15::bigship;

    let (Some(ship), Some(mobys)) = (play.qa_ship(), play.mobys.as_ref()) else {
        return PadInput::neutral();
    };
    if ship.mode != 0 { return PadInput::neutral(); }
    let [forward, left, up] = ship.rows;
    let target = mobys.world.mobys.iter().filter_map(|m| {
        if m.state >= 0x80 || m.draw_dist == 0 || m.mode & mode::NO_UPDATE != 0 { return None; }
        let priority = match (m.o_class, m.state) {
            (carrier::CLASS, 1) | (bigship::CLASS, 1 | 4) => 95.0,
            (hrugis::STATION, _) => 70.0,
            (space::FIGHTER | space::GUNSHIP | feltzin::CRUISER | feltzin::FLAMER | feltzin::FIGHTER, _) => 0.0,
            _ => return None,
        };
        let offset = sub(m.pos, ship.pos);
        let distance = len(offset);
        if distance < 2.0 { return None; }
        let alignment = dot(forward, offset) / distance;
        Some((offset, distance, distance + 90.0 * (1.0 - alignment) - priority))
    }).min_by(|a, b| a.2.total_cmp(&b.2));
    let Some((offset, distance, _)) = target else { return PadInput::neutral(); };
    let ahead = dot(offset, forward);
    let across = dot(offset, left);
    let above = dot(offset, up);
    let yaw = across.atan2(ahead);
    let pitch = above.atan2(ahead.hypot(across));
    let lx = -(yaw.abs() * 2.0).sqrt().min(1.0).copysign(yaw);
    // Flight strips the first 0.3 of the vertical stick's range.
    let ly = if pitch.abs() < 0.005 { 0.0 } else { (0.3 + 0.7 * (pitch.abs() * 1.5).sqrt().min(1.0)).copysign(pitch) };
    let mut pad = PadInput::neutral().stick(lx, ly);
    // Fighters can outrun cruise speed. Close the gap while pointed toward the target.
    if distance > 48.0 && yaw.abs() < 0.32 && pitch.abs() < 0.25 {
        pad = pad.press(button::SQUARE);
    }
    if yaw.abs() < 0.12 && pitch.abs() < 0.12 {
        pad = pad.press(button::CROSS);
    }
    if ship.has_missile_lock() { pad = pad.press(button::CIRCLE); }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_witnesses_support_bursts_and_hero_actions() {
        let route = Route::parse("wait burst 40 ammo-at-most 18 298;wait punch 40 hero-state 31").unwrap();
        assert!(matches!(route.steps[0], Step::Wait {
            condition: Condition::Ammo { item: 18, count: 298, at_most: true }, ..
        }));
        assert!(matches!(route.steps[1], Step::Wait { condition: Condition::HeroState(31), .. }));
    }

    #[test]
    fn route_witnesses_require_a_bounded_wait() {
        let route = Route::parse(
            "wait landing 180 location 450 420 120 0.8; engage arrive 16000 playable 2; menu 10:press CROSS",
        ).unwrap();
        assert_eq!(route.progress(), (0, 3));
        assert!(matches!(route.steps[1], Step::Wait { input: WaitInput::Flight, condition: Condition::Playable(2), .. }));
        assert!(Route::parse("wait landing 0 location 450 420 120 0.8").is_err());
        assert!(Route::parse("engage arrive 0 playable 2").is_err());
        let race = Route::parse("race finish 17000 actor 0bbc 423 3").unwrap();
        assert!(matches!(race.steps[0], Step::Wait { input: WaitInput::Race, .. }));
        assert!(Route::parse("race finish 0 actor 0bbc 423 3").is_err());
        let bike = Route::parse("race tunnel 2300 bike-at 1 839 456 525 1.5").unwrap();
        assert!(matches!(bike.steps[0], Step::Wait { input: WaitInput::Race,
            condition: Condition::BikeAt { laps: 1, radius: 1.5, .. }, ..
        }));
        assert!(Route::parse("race tunnel 2300 bike-at 3 839 456 525 1.5").is_err());
        assert!(Route::parse("wait tunnel 100 bike-at 0 839 456 525 NaN").is_err());
        let shortcut = Route::parse("race-line divider 200 bike-at 0 635 274 535.7 2").unwrap();
        assert!(matches!(shortcut.steps[0], Step::Wait { input: WaitInput::RaceLine,
            condition: Condition::BikeAt { laps: 0, centre: [635.0, 274.0, 535.7], radius: 2.0 }, ..
        }));
        assert!(Route::parse("race-line finish 200 actor 0bbc 301 3").is_err());
        assert!(Route::parse("wait first-lock 120 dynamo-lock 0cb5 635").is_ok());
        let tractor = Route::parse("wait battery-gripped 30 tractor-lock 0fc6 624").unwrap();
        assert!(matches!(tractor.steps[0], Step::Wait { condition: Condition::Actor {
            class: 0x0fc6, placement: 624, witness: ActorWitness::TractorLocked,
        }, .. }));
        let crystals = Route::parse("wait crystal-picked-up 120 crystals 1").unwrap();
        assert!(matches!(crystals.steps[0], Step::Wait { condition: Condition::Crystals(1), .. }));
        assert!(Route::parse("electrolyze bridge-ready 4000 flag 3").is_ok());
        let fight = Route::parse("fight arena-win 10000 09ca+0b22 item 38").unwrap();
        assert!(matches!(&fight.steps[0], Step::Wait {
            input: WaitInput::Fight { classes, close_only: false }, condition: Condition::Item(38), ..
        }
            if classes == &[0x09ca, 0x0b22]));
        assert!(Route::parse("fight arena-win 10000 09ca+xyz item 38").is_err());
        let shooting = Route::parse("shoot gunship-down 9000 0c8a 487 1.5 30 flag 11").unwrap();
        assert!(matches!(shooting.steps[0], Step::Wait {
            input: WaitInput::Shoot { class: 0x0c8a, placement: 487, height: 1.5, range: 30.0 },
            condition: Condition::Flag { index: 11, .. }, ..
        }));
        assert!(Route::parse("shoot gunship-down 9000 0c8a 487 0 NaN flag 11").is_err());
        let jump = Route::parse("jump 423.1 433.5 113.52 1.55 high").unwrap();
        assert!(matches!(jump.steps[0], Step::Jump { timing: JumpTiming::High, .. }));
        let single = Route::parse("jump 350.15 344.91 110.65 1.4 single").unwrap();
        assert!(matches!(single.steps[0], Step::Jump { timing: JumpTiming::Single, .. }));
        let shimmy = Route::parse("shimmy ladder 850 hanging 608.1 710.87 107.6 0.55").unwrap();
        assert!(matches!(shimmy.steps[0], Step::Wait { input: WaitInput::Shimmy, condition: Condition::Hanging { .. }, .. }));
        assert!(Route::parse("shimmy ladder 850 location 608.1 710.87 107.6 0.55").is_err());
        let grab = Route::parse("grab-ledge dock 600 hanging 612.61 715.35 107.57 1.15").unwrap();
        assert!(grab.controls_ledge());
        let rail = Route::parse("wait freight-transfer 120 rail-at 0 507.76 332 98.76 1.5").unwrap();
        assert!(matches!(rail.steps[0], Step::Wait {
            condition: Condition::RailAt { rail: 0, radius: 1.5, .. }, ..
        }));
        assert!(Route::parse("wait freight-transfer 120 rail-at 0 507.76 332 98.76 NaN").is_err());
        let travel = Route::parse("travel endako 4500 playable 3").unwrap();
        assert!(matches!(travel.steps[0], Step::Wait { input: WaitInput::Travel, condition: Condition::Playable(3), .. }));
        assert!(Route::parse("travel endako 4500 planet 3").is_err());
        let aim = Route::parse("aim inspector 1800 actor-ahead 09bc 341 11").unwrap();
        assert!(matches!(aim.steps[0], Step::Wait { input: WaitInput::Aim, .. }));
        assert!(Route::parse("aim inspector 1800 actor 09bc 341 2").is_err());
        let escorts = Route::parse("wait escorts-arrive 900 actors-near 2 0964 4").unwrap();
        assert!(matches!(escorts.steps[0], Step::Wait {
            condition: Condition::ActorsNear { class: 0x0964, count: 2, radius: 4.0 }, ..
        }));
        assert!(Route::parse("wait escorts-arrive 900 actors-near 0 0964 4").is_err());
        assert!(Route::parse("wait escorts-arrive 900 actors-near 2 0964 NaN").is_err());
        let magnetic = Route::parse("walk-surface 273.5 201.26 115.8; jump-surface 273.5 202.8 115.8 0.9 single").unwrap();
        assert!(matches!(magnetic.steps[0], Step::Walk { along_surface: true, .. }));
        assert!(matches!(magnetic.steps[1], Step::Jump { along_surface: true, timing: JumpTiming::Single, .. }));
        let sphere = Route::parse("walk-sphere 500 170.1 498 hold CIRCLE").unwrap();
        assert!(matches!(sphere.steps[0], Step::Walk { along_surface: true, buttons: button::CIRCLE, .. }));
        let sphere_jump = Route::parse("jump-sphere 499.85 170.16 500.5 1.3").unwrap();
        assert!(matches!(sphere_jump.steps[0], Step::Jump { along_surface: true, timing: JumpTiming::Double, .. }));
        let carried_jump = Route::parse("jump 677.4 385.75 114.95 1.7 high hold CIRCLE").unwrap();
        assert!(matches!(carried_jump.steps[0], Step::Jump { buttons: button::CIRCLE, timing: JumpTiming::High, .. }));
        assert!(Route::parse("jump 677.4 385.75 114.95 hold CROSS").is_err());
        let crane = Route::parse("crane crate 800 crane-at 295 247.49 195.62 0.56").unwrap();
        assert!(matches!(crane.steps[0], Step::Wait { input: WaitInput::Crane,
            condition: Condition::Actor { class: CRANE_CLASS, placement: 295, witness: ActorWitness::CraneAt { .. } }, .. }));
        assert!(Route::parse("crane crate 800 crane-at 295 247.49 195.62 NaN").is_err());
        let crank = Route::parse("turn-crank transponder 980 actor 0118 9 4").unwrap();
        assert!(matches!(crank.steps[0], Step::Wait { input: WaitInput::TurnCrank, .. }));
        assert!(Route::parse("turn-crank transponder 980 actor 0118 9 2").is_err());
        assert!(Route::parse("wait landing 180 location 450 420 120 NaN").is_err());
        let long = Route::parse("jump 615.7 139.17 57 1.4 long").unwrap();
        assert!(matches!(long.steps[0], Step::Jump { timing: JumpTiming::Long, .. }));
        let glide = Route::parse("jump 398 237.75 162.04 3 glide").unwrap();
        let Step::Jump { timing: timing @ JumpTiming::Glide, .. } = glide.steps[0] else {
            panic!("expected a glide");
        };
        assert!(!timing.holds_cross(17));
        assert!(timing.holds_cross(29));
        assert!(timing.holds_cross(100));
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
        assert!(Route::parse("walk 1 2 3;; jump 4 5 6").is_err());
        assert!(Route::parse("walk 1 2 3 vault 0a9e+0a9f").is_ok());
        assert!(Route::parse("walk 1 2 3 vault 0a9e slalom 0a9f").is_ok());
        assert!(Route::parse("walk 1 2 3 vault crate").is_err());
        assert!(Route::parse("jump 1 2 3 1.5").is_ok());
        assert!(Route::parse("pad 0-20:press CIRCLE,30:stick 0 0; walk 1 2 3").is_ok());
        assert!(Route::parse("pad ,").is_err());
        assert!(Route::parse("jump 1 2 3 -1").is_err());
        assert!(Route::parse("jump NaN 0 0").is_err());
        assert!(Route::parse("swim 1 2 3").is_err());
        assert!(Route::parse("").is_err());
    }

    #[test]
    fn appends_route_feed_with_final_separator() {
        let mut route = Route::parse("walk 200.25 274.1 128.875").unwrap();
        route.append("walk 200.5 272.2 128; walk 203 270.4 128;\n").unwrap();
        assert_eq!(route.progress(), (0, 3));
    }

    #[test]
    fn retry_replaces_only_pending_steps_and_resets_their_budget() {
        let mut route = Route::parse("walk 200 274 128; wait stuck 20 flag 6; walk 203 270 128").unwrap();
        route.reached = 1;
        route.wait_started = Some(40);
        route.abort();
        assert!(route.replace_pending("invalid").is_err());
        assert!(route.finished());
        route.replace_pending("wait recovered 20 flag 6").unwrap();
        assert_eq!(route.progress(), (1, 2));
        assert!(!route.finished());
        assert!(route.wait_started.is_none());
        assert!(matches!(route.steps[0], Step::Walk { .. }));
        assert!(matches!(&route.steps[1], Step::Wait { label, .. } if label == "recovered"));
    }
}
