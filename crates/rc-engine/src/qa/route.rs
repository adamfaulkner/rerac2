//! Grounded route steps driven through the same pad and physics as ordinary play.

use crate::input_map::Script;
use rc_game::{hero::{physics::V3, Hero}, pad::{button, PadInput}};

#[derive(Debug)]
enum Step {
    Walk(V3),
    Jump { goal: V3, radius: f32 },
    Pad(Script),
}

#[derive(Debug)]
pub(super) struct Route {
    steps: Vec<Step>,
    reached: usize,
    jump: Option<Jump>,
    pad_tick: u64,
    failed: bool,
}

#[derive(Debug)]
struct Jump {
    started: u64,
    airborne: bool,
}

impl Route {
    pub(super) fn parse(route: &str) -> anyhow::Result<Self> {
        let steps = route.split(';').map(|step| {
            if let Some(("pad", script)) = step.trim().split_once(char::is_whitespace) {
                let script = Script::parse(script).map_err(anyhow::Error::msg)?;
                anyhow::ensure!(script.has_remaining(0), "Empty guided pad script");
                return Ok(Step::Pad(script));
            }
            let words: Vec<_> = step.split_whitespace().collect();
            let [action, x, y, z, rest @ ..] = words.as_slice() else {
                anyhow::bail!("Route step needs `walk x y z`, `jump x y z [radius]` or `pad SCRIPT`: {step:?}");
            };
            let goal = [x.parse::<f32>()?, y.parse()?, z.parse()?];
            anyhow::ensure!(goal.iter().all(|n| n.is_finite()), "Nonfinite route step: {step:?}");
            match (*action, rest) {
                ("walk", []) => Ok(Step::Walk(goal)),
                ("jump", []) => Ok(Step::Jump { goal, radius: 0.9 }),
                ("jump", [radius]) => {
                    let radius: f32 = radius.parse()?;
                    anyhow::ensure!(radius.is_finite() && radius > 0.0, "Invalid landing radius: {step:?}");
                    Ok(Step::Jump { goal, radius })
                }
                _ => anyhow::bail!("Invalid route step: {step:?}"),
            }
        }).collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Self { steps, reached: 0, jump: None, pad_tick: 0, failed: false })
    }

    pub(super) fn progress(&self) -> (usize, usize) { (self.reached, self.steps.len()) }

    pub(super) fn using_pad_script(&self) -> bool {
        !self.failed && matches!(self.steps.get(self.reached), Some(Step::Pad(_)))
    }

    pub(super) fn abort(&mut self) { self.failed = true; }

    pub(super) fn pad(&mut self, hero: &Hero, forward: V3, level: i32, tick: u64, traversing: bool) -> PadInput {
        let neutral = PadInput::neutral();
        while let Some(step) = self.steps.get(self.reached).filter(|_| !self.failed) {
            if !traversing && !matches!(step, Step::Pad(_)) { return neutral; }
            let pos = super::position(hero.pos);
            let supported = hero.grounded() && !(hero.surf.sand || hero.surf.hot || hero.surf.pit || hero.surf.deep);
            match *step {
                Step::Pad(ref script) => {
                    if script.has_remaining(self.pad_tick) {
                        let input = script.at(self.pad_tick);
                        self.pad_tick += 1;
                        return input;
                    }
                    self.pad_tick = 0;
                }
                Step::Walk(goal) => {
                    if !supported || !near(pos, goal, 0.35) {
                        // Keep a running approach when the next step is a jump.
                        let run_up = matches!(self.steps.get(self.reached + 1), Some(Step::Jump { .. }));
                        let pace = if run_up { 1.0 } else { (super::horizontal(pos, goal) * 1.5).min(1.0) };
                        return steer(pos, goal, forward, pace);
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
    fn heading_compensates_for_camera_rotation() {
        assert_eq!(steer([0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 1.0),
            PadInput::neutral().stick(0.0, -1.0));
        assert_eq!(steer([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0),
            PadInput::neutral().stick(1.0, 0.0));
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
