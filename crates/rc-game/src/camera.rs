//! Going Commando's follow camera, type 0 (L00): the camera update `0x2d9f38` → the current camera's type update
//! (table `0x2a3a0c`, 0x14 bytes a type: update, …, init) → type 0's update `0x4278c8`, init `0x428518` /
//! `0x424908`. Native `f32` (docs/plan/decisions.md "native-first"). R&C2's type-0 camera is R&C1's evolved — the
//! same steps in the same order with R&C2's constants and some additions (docs/plan/bringup.md §6.5) — so this
//! follows the R&C1 port's organisation (`crate::camera`), each step read from R&C2's code.
//!
//! | Step | L00 | Here |
//! | --- | --- | --- |
//! | collision flags | `0x2d9ba8` | [`FollowCamera::pre_flags`] |
//! | up vectors, hero motion, smoothed hero z, yaw history | `0x2d9760` | [`FollowCamera::pre_motion`] |
//! | update: platform carry, state tweaks, targets … rows, spring back | `0x4278c8` | [`FollowCamera::update`] |
//! | the point the camera looks at (feet + up · 1.6) | `0x427990` | [`target_point`] |
//! | platform carry | `0x421dc8` | [`FollowCamera::platform_carry`] |
//! | hero-state tweaks | `0x4239d0` | [`FollowCamera::state_tweaks`] |
//! | targets, look, pivot, ceiling lines | `0x423150` | [`FollowCamera::targets`] |
//! | target modes | `0x422138` | [`FollowCamera::target_mode`] |
//! | vertical target | `0x4227b8` (`0x4219d0` ground target, `0x421c88` view angle) | [`FollowCamera::vertical_target`] |
//! | look smoothing | `0x423050` | in [`FollowCamera::targets`] |
//! | leash | `0x4269a0` | [`FollowCamera::leash`] |
//! | stick read / apply | `0x4264a8` / `0x426628` | [`FollowCamera::stick`] |
//! | avoidance: sphere chain `0x4255e8` (re-aim `0x4251b8`), end sphere `0x424eb8`, the reduction, the line | `0x4258d0` | [`FollowCamera::avoidance`] |
//! | placement (distance rate `0x426fa8`) | `0x4271e0` | [`FollowCamera::placement`] |
//! | rows | `0x426a70` | [`FollowCamera::rows`] |
//! | spring back to the defaults | `0x423768` | [`FollowCamera::spring_back`] |
//! | init: defaults, target reset `0x421b38`, snap `0x424548` | `0x424908` | [`FollowCamera::new`] |
//!
//! The camera-tweak requests (`0x2d7468` / `0x2d7508` / `0x2d7568`: 32 slots objects and regions fill, the highest
//! priority applied each tick through the camera's setters) are [`CamTweaks`]; the hero-state tweaks `0x4239d0`
//! follow the hero's groups (water, glide, Clank, the bounce, the Charge Boots, strafing). Mobys that turn the view
//! by writing the follow record's yaw script directly (Endako's boss, its mod vendor 0x0ddc) go through [`CamTurn`]
//! ([`CamTweaks::turn_toward`]).
//!
//! **Not ported**: D+0x250 in Giant Clank's branch of `0x4239d0` (crate::hero::giant), the focus
//! mobys `0x1b8e84` / `0x18b270` (the Lock On mod's lock, crate::moby::lock_on: the turn to it at `0x4240c4`), the stick auto-centre (`$gp+0x2540` is 0 on the disc),
//! the knock-down view (state 0x74, mode 11), and the settle after the walkway and the gravity frames (D+0x14e:
//! 15 ticks of re-blending once `0x18a168` / `0x1a8ff0` go off; not the water's); the other camera classes (first
//! person `0x427bf8` needs Ratchet's camera mode 4 / 0x51, script 5, 6, the Swingshot's 7, 0x1b), the blends between
//! cameras (`0x2d8168` / `0x2d8ab0` / `0x2d9488`) and the FOV blend `0x2d7b70`. The underwater test `0x2d9a58` is
//! crate::fog's. The shakes are [`Shakes`] (set by the Gravity Bomb's blast; the blast `0x320538` and the
//! others that ask for one are not ported).

use crate::hero::physics::{add, add_rot, cross, dot, len, scale, sub, sub_rot, wrap_turn, V3};
use crate::moby::countdown_s;
use crate::hero::Hero;
use rc_formats::collision::Collision;
use crate::collision::mobys::MobyScene;
use crate::collision::{coll_line_m, coll_sphere_m, QueryFlags};

const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;

/// One camera shake (`{amplitude, value, timer, length}`): the asker sets the amplitude and the timer, and the length
/// to 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shake {
    pub amp: f32,
    pub value: f32,
    pub timer: i32,
    pub max: i32,
}

/// The camera shakes (`0x1b8d60` / `0x1b8d70` / `0x1b8d80`): up and down, back and forth, and a roll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shakes(pub [Shake; 3]);

impl Shakes {
    /// A shake asked for, as the askers write it (L00 `0x1b8d60 + 0x10·slot`, L25 `0x1b91a0 + …`): its size and
    /// ticks set, its length cleared (the value kept); a new ask replaces the running one.
    pub fn ask(&mut self, slot: usize, amp: f32, ticks: i32) {
        let s = &mut self.0[slot];
        (s.amp, s.timer, s.max) = (amp, ticks, 0);
    }

    /// `0x2d9f38`'s three `0x2d9528` calls after the camera's update, on the frame's eye and rows (forward, left, up)
    /// — the camera itself keeps its own. While its timer runs (the length the largest it was, the timer one down,
    /// t = timer / length): the eye moves `amp · cos(2·timer) · t²` along up (0) or forward (1); the rows roll about
    /// forward by the quaternion of half-angle sine `amp · sin(elapsed · 2001° / 60 − 10 · 2001°) · t³` eased in over the
    /// first 10 ticks (2). Not ported: the current camera of type 6 (`0x1b8d90 + 0x86`) stopping them.
    pub fn apply(&mut self, eye: &mut V3, rows: &mut [V3; 3]) {
        for (axis, s) in self.0.iter_mut().enumerate() {
            if s.timer == 0 {
                s.max = 0;
                continue;
            }
            if s.max < s.timer { s.max = s.timer; }
            crate::moby::countdown(&mut s.timer);
            let t = s.timer as f32 / s.max as f32;
            if axis < 2 {
                s.value = s.amp * wrap_turn(s.timer as f32 * 2.0).cos() * t * t;
                *eye = add(*eye, crate::hero::physics::set_len(if axis == 0 { rows[2] } else { rows[0] }, s.value));
            } else {
                let k = 2001.0 * 0.017_453_294;
                let gone = (s.max - s.timer) as f32;
                let ease = (gone * 0.016_666_668 * 6.0).min(1.0);
                s.value = s.amp * wrap_turn(gone * 0.016_666_668 * k - k * 10.0).sin() * t * t * t * ease;
                let q = crate::quat::axis_quat(s.value, rows[0]);
                *rows = rows.map(|r| crate::quat::rotate(q, r));
            }
        }
    }
}

/// `$gp+0x2474` (40°) and `+0x2470` (1.75°): the stick pitch's range and step.
const DEG40: f32 = 0.698_131_7;
const DEG1_75: f32 = 0.030_543_262;
/// The pitch limit of the rows (70°).
const DEG70: f32 = 1.221_730_6;
/// `$gp+0x2568` + 4·option `0x1a7bb4` (`0x4278c8`): the yaw rate (rad/tick) the stick turns at (the Camera page's
/// Slow, Medium, Fast).
const YAW_RATES: [f32; 3] = [0.017_453_294, 0.022_689_28, 0.038_397_24];

fn lerp(a: V3, b: V3, t: f32) -> V3 { add(a, scale(sub(b, a), t)) }
fn norm(v: V3, l: f32) -> V3 {
    let n = len(v);
    if n == 0.0 { [0.0; 3] } else { scale(v, l / n) }
}
fn asin(x: f32) -> f32 { x.clamp(-1.0, 1.0).asin() }

/// `0x2d7e98(cur, tgt, k, d, max, &v)`: `v += k·(tgt − cur) − d·v`, clamped to ±max (max ≠ 0) and ±|tgt − cur|;
/// returns `cur + v`.
pub(crate) fn interp(cur: f32, tgt: f32, k: f32, d: f32, max: f32, v: &mut f32) -> f32 {
    let e = tgt - cur;
    *v += k * e - d * *v;
    if max != 0.0 { *v = v.clamp(-max, max); }
    *v = v.clamp(-e.abs(), e.abs());
    cur + *v
}

/// [`interp`] per component.
fn interp3(cur: V3, tgt: V3, k: f32, d: f32, v: &mut V3) -> V3 {
    std::array::from_fn(|c| interp(cur[c], tgt[c], k, d, 0.0, &mut v[c]))
}

/// `0x2d7f80`: [`interp`] on wrapped angles.
pub(crate) fn ang_interp(cur: f32, tgt: f32, k: f32, d: f32, max: f32, v: &mut f32) -> f32 {
    let e = sub_rot(tgt, cur);
    *v += k * e - d * *v;
    if max != 0.0 { *v = v.clamp(-max, max); }
    *v = v.clamp(-e.abs(), e.abs());
    add_rot(cur, *v)
}

/// `0x321c00(θ, out, v, axis)`: v rotated by θ about `axis` (counter-clockwise; below 1e-5 unchanged).
pub(crate) fn rot(v: V3, theta: f32, axis: V3) -> V3 {
    if theta.abs() < 1e-5 { return v; }
    let k = norm(axis, 1.0);
    let (s, c) = theta.sin_cos();
    let kxv = [k[1] * v[2] - k[2] * v[1], k[2] * v[0] - k[0] * v[2], k[0] * v[1] - k[1] * v[0]];
    add(add(scale(v, c), scale(kxv, s)), scale(k, dot(k, v) * (1.0 - c)))
}

/// `0x31bdc0(a, b, t)`: the cosine blend.
pub(crate) fn cos_interp(a: f32, b: f32, t: f32) -> f32 {
    if t == 0.0 { return a; }
    if t == 1.0 { return b; }
    a + (b - a) * (1.0 - (t * std::f32::consts::PI).cos()) * 0.5
}

/// `0x427990` / `0x427a70`: the point the camera looks at, the feet + Ratchet's up axis · 1.6 (Clank 0.75, Giant Clank
/// 9.5: crate::first_person::eye_height).
pub fn target_point(hero: &Hero) -> V3 { add(hero.pos, scale(hero.rows[2], crate::first_person::eye_height(hero))) }

/// Render mesh of a static exhibit that obstructs the follow camera.
pub struct FollowObstacle {
    pub bounds: [V3; 2],
    pub triangles: Vec<[V3; 3]>,
}

/// What the camera reads each tick besides the hero.
#[derive(Clone, Copy)]
pub struct CamInput<'a> {
    pub hero: &'a Hero,
    pub coll: Option<&'a Collision>,
    /// The right stick (`0x138280` / `0x138284`), up / left negative.
    pub rstick: [f32; 2],
    /// Options `0x1a7bb0` (yaw normal) and `0x1a7bac` (pitch normal), and the rotation speed `0x1a7bb4` (0..=2).
    pub yaw_normal: bool,
    pub pitch_normal: bool,
    pub speed: usize,
    /// The mobys the queries test (None: the world only); they ignore Ratchet's moby.
    pub scene: Option<&'a MobyScene<'a>>,
    pub hero_moby: Option<usize>,
    /// World bounds for placed exhibits that only obstruct the follow camera.
    pub follow_obstacles: &'a [FollowObstacle],
    /// The level (`0x1a79f8`) and L2 / R2 held (`0x138320 & 3`, the strafe's camera).
    pub level: i32,
    pub strafe_held: bool,
    /// The moby under Ratchet's feet (`0x18a15c`): its index, class and height (the carry follows its rise).
    pub ground: Option<(usize, i16, f32)>,
}

/// One camera-tweak request (`0x1bb970 + 0x40·i`, `0x2d7468`): −1 / 0 leave a field alone.
#[derive(Clone, Copy, Debug)]
pub struct CamTweak {
    /// `+0x00` distance, `+0x04` pivot height, `+0x08` look height, `+0x0c` scripted pitch, `+0x10` field of view,
    /// `+0x14` the global `$gp − 0x66f0`.
    pub dist: f32,
    pub pivot_h: f32,
    pub look_h: f32,
    pub pitch: f32,
    pub fov: f32,
    pub g14: f32,
    /// `+0x18` / `+0x19`: the firm springs (look from the smoothed target); `+0x1a`: the stick's yaw and pitch off;
    /// `+0x1c` priority, `+0x1d` in use; `+0x1e` face `+0x20` once, `+0x1f` face it again after the stick rests
    /// `+0x32` ticks (counter `+0x30`); `+0x34` the yaw rate (degrees); `+0x38` ticks to live (−1 forever);
    /// `+0x3c` the global `$gp + 0x258c`.
    pub firm: bool,
    pub firm2: bool,
    pub no_stick: bool,
    pub priority: u8,
    pub active: bool,
    pub face_once: bool,
    pub face_rest: bool,
    pub dir: V3,
    pub rest_t: i16,
    pub rest_len: i16,
    pub rate_deg: i32,
    pub life: i32,
    pub g3c: bool,
}

impl Default for CamTweak {
    fn default() -> Self {
        CamTweak {
            dist: -1.0, pivot_h: -1.0, look_h: -1.0, pitch: -1.0, fov: -1.0, g14: -1.0, firm: false, firm2: false, no_stick: false,
            priority: 0, active: false, face_once: false, face_rest: false, dir: [0.0; 3], rest_t: 0, rest_len: 0x78, rate_deg: 6, life: -1, g3c: false,
        }
    }
}

/// A moby's turn of the follow camera for one tick: what its update writes straight into the follow record (the
/// current camera `0x1b8d90` (L03 `0x1b99d0`) `+0x70` → D+; L03 `0x3f7b28`, `0x40a8a8`): the script bits D+0x1d0 or'd
/// in (1 the stick's yaw off, 2 its pitch), the scripted yaw D+0x1dc and the yaw rate D+0x1d4. The camera's next
/// update takes it before its own steps, as the original's moby loop runs before the camera; its spring back
/// (`0x423768`) clears the fields after the tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CamTurn {
    pub script: u32,
    pub yaw: f32,
    pub rate: f32,
}

/// The 32 request slots and the last applied one (`$gp + 0x2814`).
#[derive(Clone, Debug)]
pub struct CamTweaks {
    pub slots: [CamTweak; 32],
    pub last: i32,
    /// The field of view the camera blends to (`0x2d7a60`, `0x1b8fd4`; 1.1243 the default).
    pub fov: f32,
    /// A moby's turn this tick ([`CamTurn`]; none: the camera as it is).
    pub turn: Option<CamTurn>,
    /// The follow camera's offset from its pivot (D+0x160) as its last update left it: what the turners read.
    pub off: V3,
    /// The field of view's blend toward [`CamTweaks::fov`] ([`FovBlend`]).
    pub blend: FovBlend,
    /// A moby's ask this tick for the follow camera's distance and pivot height (`0x422648(d, rate, 0)` /
    /// `0x422690(h, rate)`: [`FollowCamera::set_dist`] / [`FollowCamera::set_pivot_h`] as its update starts).
    pub follow_dist: Option<(f32, f32)>,
    pub follow_pivot: Option<(f32, f32)>,
    /// A moby's other asks this tick of the follow camera's setters ([`FollowAsks`]; the glider 0x0905's,
    /// crate::moby::classes::glider).
    pub follow: FollowAsks,
    /// `$gp+0x3054` / `+0x3058` (L08; L00's in its code): the smoothed look's spring and damping (`0x423050`, 0.01 and
    /// 0.2), which the glider changes while it flies. Kept across ticks.
    pub look_spring: [f32; 2],
    /// `0x1b8fc0`: the camera's own shift this tick (a moby's: the sinking pit's lift, crate::moby::classes::level14::
    /// pit), added to the platform carry (`0x4278c8`) and cleared by the camera update (`0x2d9f38`).
    pub shift: V3,
}

impl Default for CamTweaks {
    fn default() -> Self { CamTweaks { slots: [CamTweak::default(); 32], last: -1, fov: 1.124_3, turn: None, off: [0.0; 3], blend: FovBlend::default(), follow_dist: None, follow_pivot: None, follow: FollowAsks::default(), look_spring: LOOK_SPRING, shift: [0.0; 3] } }
}

/// The smoothed look's spring and damping (`0x423050`'s `$gp` pair) as the level starts.
pub const LOOK_SPRING: [f32; 2] = [0.01, 0.2];

/// A moby's asks of the follow camera's setters for one tick, taken as its update starts (as the moby loop runs
/// before the camera): the look height `0x425f98(h, rate, add)`, the scripted pitch `0x426030`, the horizontal and
/// vertical springs `0x426080` / `0x4260c8`, the look from the smoothed target `0x426138` (D+0x136 = 1 while the follow
/// camera is current) and the run-toward lock `0x426110`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FollowAsks {
    pub look_h: Option<(f32, f32, bool)>,
    pub pitch: Option<f32>,
    pub h_spring: Option<(f32, f32)>,
    pub v_spring: Option<(f32, f32)>,
    pub look_from_s: bool,
    pub lock_toward: bool,
}

/// `0x3f8fea69`: the play's field of view (the level start's `0x32c858` and the weapons put away blend back to it).
pub const PLAY_FOV: f32 = 1.124_341_1;

/// The field of view's blend (`0x1b8fd0..0x1b8ff0`): `0x2d7a60` starts it ([`CamTweaks::set_fov`]), the camera
/// update's tail `0x2d7b70` runs it ([`CamTweaks::fov_step`]) and sets the view's tangent `0x1bd2f0` from it. Its first
/// user is the Pulse Rifle's zoom (crate::moby::classes::pulse_rifle). Port: the tangent is the engine's view only once
/// a blend has run this level ([`FovBlend::tan`]); until then the play's own (`0x32c858`'s blend to [`PLAY_FOV`] at the
/// level start ends on the same view).
///
/// Not ported: the modes 1 / 2 (over a count of ticks, linear and cosine: no user found).
#[derive(Clone, Copy, Debug)]
pub struct FovBlend {
    /// `0x1b8fd8`: the field of view now; `0x1b8fd0` its speed.
    pub cur: f32,
    pub v: f32,
    /// `0x1b8fdc` / `0x1b8fe0` / `0x1b8fe4`: mode 3's spring (`0x2d7f80`: its pull, its damping, the most a tick).
    pub k: f32,
    pub d: f32,
    pub max: f32,
    /// `0x1b8fe8`: 0 at once, 3 the spring; `0x1b8fe9`: running.
    pub mode: u8,
    pub on: bool,
    /// `0x1bd2f0` as the blend last set it (None: no blend ran this level).
    pub tan: Option<f32>,
}

impl Default for FovBlend {
    fn default() -> Self { FovBlend { cur: PLAY_FOV, v: 0.0, k: 0.0, d: 0.0, max: 0.0, mode: 0, on: false, tan: None } }
}

impl CamTweaks {
    /// `0x2d7a60(fov, k, d, max, ticks, mode)`: blend the field of view to `fov` — mode 0 at once, 3 by the spring
    /// (`k`, `d`, `max`); the other modes are not ported (module docs of [`FovBlend`]).
    pub fn set_fov(&mut self, fov: f32, k: f32, d: f32, max: f32, mode: u8) {
        let b = &mut self.blend;
        match mode {
            0 => b.mode = 0,
            3 => (b.k, b.d, b.max, b.mode) = (k, d, max, 3),
            _ => return,
        }
        self.fov = fov;
        b.on = true;
    }

    /// `0x2d7b70` (the camera update `0x2d9f38`'s tail): a running blend steps — mode 0 takes the field of view at once
    /// and stops, mode 3 springs toward it (`0x2d7f80`) and stops once its speed is under 0.0001 — and the view's tangent
    /// is `tan(fov / 2)`.
    pub fn fov_step(&mut self) {
        let b = &mut self.blend;
        if !b.on { return; }
        match b.mode {
            0 => {
                b.on = false;
                b.cur = self.fov;
            }
            3 => {
                b.cur = ang_interp(b.cur, self.fov, b.k, b.d, b.max, &mut b.v);
                if b.v.abs() < 0.0001 { b.on = false; }
            }
            _ => {}
        }
        let half = b.cur * 0.5;
        b.tan = Some(half.sin() / half.cos());
    }

    /// `0x1bd2f0`: the view's tangent (the play's own, `tan(PLAY_FOV / 2)`, until a blend has run).
    pub fn view_tan(&self) -> f32 { self.blend.tan.unwrap_or_else(|| (PLAY_FOV * 0.5).tan()) }

    /// The turners' common code (L03 `0x3f7b28`, `0x40a8a8`): the gap between the yaw `to` and the yaw of the camera's
    /// offset (D+0x160's x, y: `0x2f04d0`) plus `behind` (0 or π) eased to 0 by `0x3206d8(0, accel, accel, max, &gap,
    /// v, 0)` (crate::hero::physics::turn_ease, its speed `v` the moby's), then the scripted yaw 1 at the rate −v and
    /// the script bits `script` ([`CamTurn`]).
    pub fn turn_toward(&mut self, to: f32, behind: f32, accel: f32, max: f32, v: &mut f32, script: u32) {
        let mut gap = sub_rot(to, add_rot(crate::hero::physics::atan2(self.off[0], self.off[1]), behind));
        crate::hero::physics::turn_ease(0.0, accel, accel, max, &mut gap, v, 0);
        let t = self.turn.get_or_insert_with(CamTurn::default);
        t.script |= script;
        (t.yaw, t.rate) = (1.0, -*v);
    }

    /// `0x2d7468(priority)`: a free slot, reset; `None` when all 32 are in use.
    pub fn request(&mut self, priority: u8) -> Option<usize> {
        let i = self.slots.iter().position(|s| !s.active)?;
        self.slots[i] = CamTweak { priority, active: true, ..Default::default() };
        Some(i)
    }

    /// `0x2d7508(slot)`: released (one that set the field of view puts it back).
    pub fn release(&mut self, i: usize) {
        let Some(s) = self.slots.get_mut(i) else { return };
        s.active = false;
        if 0.0 <= s.fov { self.fov = 1.124_3; }
    }

    /// `0x2d7568`: the slots' lives counted down (released at 0), the highest priority applied through the camera's
    /// setters. Returns the slot applied.
    pub fn apply(&mut self, cam: &mut FollowCamera, inp: &CamInput) -> Option<usize> {
        let mut best: Option<usize> = None;
        for i in 0..32 {
            if !self.slots[i].active { continue; }
            let s = &mut self.slots[i];
            if s.life != 0 {
                s.life -= 1;
                if s.life == 0 {
                    self.release(i);
                    continue;
                }
            }
            if best.map_or(true, |b| self.slots[b].priority < self.slots[i].priority) { best = Some(i); }
        }
        if let (Some(b), true) = (best, 0 <= self.last) {
            let l = self.last as usize;
            if b != l && 0.0 <= self.slots[l].fov && self.slots[b].fov < 0.0 { self.fov = 1.124_3; }
        }
        self.last = best.map_or(-1, |b| b as i32);
        let i = best?;
        let s = self.slots[i];
        if 0.0 <= s.dist {
            cam.set_dist(s.dist, 0.001, false);
            if s.dist < 4.64 || 6.0 < s.dist { cam.toward_lock = 1; }
        }
        if 0.0 <= s.pivot_h { cam.set_pivot_h(s.pivot_h, 0.001); }
        if 0.0 <= s.pitch { cam.script_pitch = s.pitch; }
        if 0.0 <= s.look_h { cam.set_look_h(s.look_h, 0.005, false); }
        if s.no_stick { cam.script |= 3; }
        if s.firm {
            cam.toward_lock = 1;
            cam.leash = 0;
            cam.look_from_s = 1;
            cam.set_v_spring(0.01, 0.2);
            cam.set_h_spring(0.03, 0.2);
        }
        if s.firm2 {
            cam.look_from_s = 1;
            cam.set_h_spring(0.03, 0.2);
            cam.set_v_spring(0.007_5, 0.2);
        }
        if 0.0 <= s.fov { self.fov = s.fov; }
        let rate = s.rate_deg as f32 * 0.017_453_294;
        if s.face_once { cam.face_toward(rate, s.dir, 0.0); }
        if s.face_rest {
            let sl = &mut self.slots[i];
            // `0x2eeae0`: done (already 0, or just run out) → face the direction.
            if sl.rest_t <= 1 {
                sl.rest_t = 0;
                cam.face_toward(rate, sl.dir, 0.0);
            } else {
                sl.rest_t -= 1;
            }
            if 0.01 < inp.rstick[0].abs() || 0.01 < inp.rstick[1].abs() { sl.rest_t = sl.rest_len; }
        }
        Some(i)
    }
}

impl CamInput<'_> {
    /// `0x2de878(a, b, flags, Ratchet, 0)`: the hit point.
    fn line(&self, a: V3, b: V3, flags: u32) -> Option<V3> { self.coll.and_then(|c| coll_line_m(c, self.scene, a, b, QueryFlags(flags), self.hero_moby)).map(|o| o.point) }
    /// `0x2df8d8(r, c, flags, …)`: the closest point and the pushed-out centre.
    pub fn sphere(&self, r: f32, c: V3, flags: u32) -> Option<(V3, V3)> {
        self.coll.and_then(|m| coll_sphere_m(m, self.scene, c, r, QueryFlags(flags), self.hero_moby)).map(|o| (o.point, o.pushed_centre.unwrap_or(c)))
    }

    /// Keep the eye on Ratchet's side of a visual obstruction, using the snap's wall clearance.
    fn shorten_follow_view(&self, eye: V3) -> Option<V3> {
        if self.follow_obstacles.is_empty() || self.hero.gravity.mode != 0 || self.hero.gravity.on { return None; }
        let look = target_point(self.hero);
        let ray = sub(eye, look);
        let start = look.map(f32::to_bits);
        let end = eye.map(f32::to_bits);
        let direction = ray.map(f32::to_bits);
        let mut nearest = 1.0f32.to_bits();
        for obstacle in self.follow_obstacles {
            if !segment_overlaps_box(look, ray, obstacle.bounds) { continue; }
            for triangle in &obstacle.triangles {
                let [a, b, c] = triangle.map(|v| v.map(f32::to_bits));
                if let Some((t, ..)) = crate::collision::line_tri(0x10, direction, start, end, a, b, c, nearest) {
                    // Contact at the aim point leaves no room for the eye on this segment.
                    if f32::from_bits(t) > 0.0 { nearest = t; }
                }
            }
        }
        let t = f32::from_bits(nearest);
        if t >= 1.0 { return None; }
        let clearance = (0.5 / len(ray)).min(t * 0.5);
        Some(add(look, scale(ray, t - clearance)))
    }
}

/// Test the segment against an exhibit's bounds. The triangles decide if its actual surface blocks the view.
fn segment_overlaps_box(origin: V3, ray: V3, [min, max]: [V3; 2]) -> bool {
    let (mut entry, mut exit) = (0.0f32, 1.0f32);
    for axis in 0..3 {
        if ray[axis] == 0.0 {
            if !(min[axis]..=max[axis]).contains(&origin[axis]) { return false; }
            continue;
        }
        let a = (min[axis] - origin[axis]) / ray[axis];
        let b = (max[axis] - origin[axis]) / ray[axis];
        entry = entry.max(a.min(b));
        exit = exit.min(a.max(b));
    }
    entry <= exit
}

#[cfg(test)]
mod follow_obstacle_tests {
    use super::{segment_overlaps_box, target_point, CamInput, FollowObstacle, Hero};

    #[test]
    fn bounds_test_accepts_a_segment_that_starts_inside() {
        let bounds = [[-1.0; 3], [1.0; 3]];
        assert!(segment_overlaps_box([2.0, 0.0, 0.0], [-4.0, 0.0, 0.0], bounds));
        assert!(!segment_overlaps_box([2.0, 0.0, 0.0], [0.0, -4.0, 0.0], bounds));
        assert!(!segment_overlaps_box([2.0, 0.0, 0.0], [-0.5, 0.0, 0.0], bounds));
        assert!(segment_overlaps_box([0.0; 3], [-4.0, 0.0, 0.0], bounds));
        assert!(segment_overlaps_box([0.0; 3], [-0.5, 0.0, 0.0], bounds));
    }

    #[test]
    fn triangle_inside_the_bounds_shortens_the_view_only_when_hit() {
        let hero = Hero::spawn([0.0, 0.0, 0.0], 0.0);
        let look = target_point(&hero);
        let bounds = [FollowObstacle {
            bounds: [[-0.2, -1.0, look[2] - 1.0], [0.2, 1.0, look[2] + 1.0]],
            triangles: vec![
                [[0.0, -1.0, look[2] - 1.0], [0.0, 0.0, look[2] + 1.0], [0.0, 1.0, look[2] - 1.0]],
                [[0.1, -1.0, look[2] - 1.0], [0.1, 1.0, look[2] - 1.0], [0.1, 0.0, look[2] + 1.0]],
            ],
        }];
        let inp = CamInput { hero: &hero, coll: None, rstick: [0.0; 2], yaw_normal: true, pitch_normal: true, speed: 0,
            scene: None, hero_moby: None, follow_obstacles: &bounds, level: 21, strafe_held: false, ground: None };
        let clear = inp.shorten_follow_view([1.0, 0.0, look[2]]).unwrap();
        assert!((clear[0] - 0.05).abs() < 1e-6);
        assert_eq!(inp.shorten_follow_view([0.13, 1.0, look[2] + 1.0]), None);
    }
}

/// The camera record (`0x1b9150 + 0xa0·i`: rows +0x00, position +0x30, saved forward +0x40) and its follow record
/// (+0x70 → `0x1bb130`), with the camera globals (`0x1b8dc0..0x1b8e60`). Field names are R&C1's port's; each carries
/// the R&C2 offset in the follow record (D+) or the global's address.
#[derive(Clone, Debug, Default)]
pub struct FollowCamera {
    /// Record +0x00..+0x20 (forward, left, up), +0x30 position; D+0x40 the saved forward of the row blend.
    pub rows: [V3; 3],
    pub pos: V3,
    saved_fwd: V3,
    /// D+0x00: the desired position (pivot + offset).
    desired: V3,
    /// D+0x10 (u16): the leash on; D+0x20 / +0x44: the row blend's timer / 1 over its length.
    leash: i16,
    row_blend: i16,
    row_blend_inv: f32,
    /// D+0x22: the pitch went negative this tick.
    pitch_neg: u8,
    /// D+0x24 / +0x2c, D+0x28 / +0x30: the look and pivot heights as the rows smooth them.
    look_h_s: f32,
    look_h_v: f32,
    pivot_h_s: f32,
    pivot_h_v: f32,
    /// D+0x48: the view's yaw off the look direction (the rows turn by it), sprung toward the yaw target D+0x4c at the
    /// rates D+0x54 / +0x58 (velocity D+0x50; [`FollowCamera::set_yaw_target`], the spring back).
    yaw_off: f32,
    yaw_tgt: f32,
    yaw_off_v: f32,
    yaw_accel: f32,
    yaw_brake: f32,
    /// D+0x158 / +0x15c: the moby under Ratchet the carry follows and its height last tick; `0x1b9004`: the camera's
    /// updates (the carry's yaw waits 31 of them on class 0x22d).
    plat_moby: Option<usize>,
    plat_z: f32,
    ticks: u32,
    /// D+0x240: the level camera driving this one through its setters (the slot; `0x425e88` / `0x425e50`).
    owner: Option<usize>,
    /// D+0x34 / +0x38 / +0x3c / +0x40: the pitch bias, its velocity and spring.
    bias: f32,
    bias_v: f32,
    bias_k: f32,
    bias_d: f32,
    /// D+0x60 / +0x70: the target and the vertical target; +0x80 / +0x90 the raise's ends; +0xa0 the look point;
    /// +0xb0 the pivot; +0xc0 the smoothed target; +0xd0 / +0xe0 the springs' velocities; +0xf0 / +0x100 the smoothed
    /// look and its velocities.
    target: V3,
    vtarget: V3,
    raise_a: V3,
    raise_b: V3,
    look: V3,
    pivot: V3,
    smooth: V3,
    vel_h: V3,
    vel_v: V3,
    look_s: V3,
    look_s_vel: V3,
    /// D+0x110 look height (+0x114 target, +0x118 rate, +0x11c velocity, +0x13a override).
    look_h: f32,
    look_h_tgt: f32,
    look_h_rate: f32,
    look_h_vel: f32,
    look_h_ovr: u8,
    /// D+0x124 target mode, +0x125 previous, +0x126 / +0x128 its blend timer and 1 / length; the raise: +0x134 timer,
    /// +0x12c 1 / length, +0x137 frozen.
    mode: u8,
    mode_prev: u8,
    mode_t: i16,
    mode_inv: f32,
    raise_t: i16,
    raise_inv: f32,
    raise_frozen: u8,
    /// D+0x136 look from the smoothed target; +0x138 / +0x14c the blend's timer / length (90).
    look_from_s: u8,
    look_blend: i16,
    look_blend_len: i16,
    /// D+0x13c / +0x140 horizontal spring, +0x144 / +0x148 vertical spring.
    kh: f32,
    dh: f32,
    kv: f32,
    dv: f32,
    /// D+0x150: the vertical gap of the smoothed target; +0x154 the grounded countdown of the air spring.
    vgap: f32,
    vgap_t: i32,
    /// D+0x160 the offset from the pivot, +0x170 the placed offset; +0x180 / +0x184 / +0x188 the elevation, yaw and
    /// distance velocities of the placement.
    off: V3,
    placed: V3,
    el_v: f32,
    yaw_v: f32,
    dist_v: f32,
    /// D+0x18c distance, +0x190 pivot height; +0x194 / +0x198 this tick's yaw / pitch step; the overrides: distance
    /// +0x19c / +0x1a0 / +0x1a4 / +0x1a8, pivot height +0x19e / +0x1ac / +0x1b0 / +0x1b4; +0x1b8 the base distance.
    dist: f32,
    pivot_h: f32,
    yaw_step: f32,
    pitch_step: f32,
    dist_ovr: u8,
    dist_tgt: f32,
    dist_ovr_v: f32,
    dist_rate: f32,
    ph_ovr: u8,
    ph_tgt: f32,
    ph_v: f32,
    ph_rate: f32,
    base_dist: f32,
    /// D+0x1c0 / +0x1c4 the yaw input and its velocity, +0x1c8 / +0x1cc the pitch input; +0x1d0 the script bits,
    /// +0x1d4 the yaw rate, +0x1dc the scripted yaw, +0x1e0 the platform yaw, +0x1e4 the scripted pitch.
    yaw_in: f32,
    yaw_in_v: f32,
    pitch_n: f32,
    pitch_n_v: f32,
    script: u32,
    yaw_rate: f32,
    script_yaw: f32,
    plat_yaw: f32,
    script_pitch: f32,
    /// D+0x220 the distance reduction, +0x224 its restore timer (2000), +0x22a fast restore; +0x228 the end sphere's
    /// class; +0x22c / +0x230 / +0x234 the sphere chain's scale, count and step; +0x238 the end sphere's flags;
    /// +0x23c the blocked ticks; +0x23e no chain.
    red: f32,
    rec_t: i16,
    fast_rec: u8,
    end_class: i16,
    sph_scale: f32,
    sph_count: f32,
    sph_step: f32,
    end_flags: u32,
    blocked: i16,
    no_chain: u8,
    /// D+0x244 / +0x246 / +0x248 / +0x24c: running toward the camera (timer, lock, pull, pull limit 6).
    toward_t: i16,
    toward_lock: u8,
    pull: f32,
    pull_max: f32,
    /// `0x1a8900`: the leash's blend (0.85).
    leash_k: f32,
    /// The globals: `0x1b8dc0` smoothed up, `0x1b8dd0` up (−gravity), `0x1b8de0` its previous, `0x1b8df0` the
    /// spring's velocity; `0x1b8e00` the hero last tick, `0x1b8e20` his motion's horizontal direction, `0x1b8e44` its
    /// length; `0x1b8da0` the smoothed hero (z springs, `0x1b8db0`); `0x1b8e4c` the yaw history.
    up_s: V3,
    up2: V3,
    up2_prev: V3,
    up_vel: V3,
    prev_hero: V3,
    move_dir: V3,
    h_speed: f32,
    hero_s: V3,
    hero_s_v: f32,
    yaw_hist: [f32; 5],
    /// `0x1b17cc` / `0x1b17d0`: the line and sphere chain flags; `0x1b8e60`: the last liquid's surface bits the line
    /// keeps passing through (0x100 lava, 0xb00 a pit, 0x300 quicksand, 0xd00 a deep liquid; cleared over water).
    line_flags: u32,
    sph_flags: u32,
    liquid_bits: u32,
    /// The defaults the spring back returns to (`0x1bafc0`: the record as the reset left it, `0x2d7d80`).
    d0_dist: f32,
    d0_pivot_h: f32,
    d0_look_h: f32,
}

impl FollowCamera {
    /// The camera's reset (`0x2da160`): the follow camera current, the motion pre-step, the init `0x424908`, the
    /// defaults kept (`0x2d7d80`).
    pub fn new(inp: &CamInput) -> FollowCamera {
        let h = inp.hero;
        let up = norm(h.rows[2], 1.0);
        let mut c = FollowCamera {
            up_s: up, up2: up, up2_prev: up, prev_hero: h.pos, hero_s: h.pos, yaw_hist: [h.rot[2]; 5],
            line_flags: 0xb4, sph_flags: 0x94, end_flags: 0x14, ..Default::default()
        };
        c.pre_motion(inp);
        c.init(inp, None);
        (c.d0_dist, c.d0_pivot_h, c.d0_look_h) = (c.dist, c.pivot_h, c.look_h);
        c
    }

    /// [`FollowCamera::new`] switched in over a releasing camera whose pose carries over (`0x2d8168` with the old
    /// camera's release flag 3 or 5: its rows and position copied into the slot, entered 2; the script camera's
    /// release kinds 1 and 4, `crate::script_camera`): the init keeps `pos` and `rows`.
    pub fn from_pose(inp: &CamInput, pos: V3, rows: [V3; 3]) -> FollowCamera {
        let h = inp.hero;
        let up = norm(h.rows[2], 1.0);
        let mut c = FollowCamera {
            up_s: up, up2: up, up2_prev: up, prev_hero: h.pos, hero_s: h.pos, yaw_hist: [h.rot[2]; 5],
            line_flags: 0xb4, sph_flags: 0x94, end_flags: 0x14, ..Default::default()
        };
        c.pre_motion(inp);
        c.init(inp, Some((pos, rows)));
        (c.d0_dist, c.d0_pivot_h, c.d0_look_h) = (c.dist, c.pivot_h, c.look_h);
        c
    }

    /// `0x424908`: the defaults, then the snap behind Ratchet (`0x421b38`, `0x424548(1)`), or with `pose` (the slot
    /// entered 2) `0x4247a0`: the targets at Ratchet, the springs at rest, the pivot and the look point above him
    /// along up, the offset from the kept position, the rows kept and blended from over 90 ticks (`$gp+0x24c8`).
    fn init(&mut self, inp: &CamInput, pose: Option<(V3, [V3; 3])>) {
        let h = inp.hero;
        self.target = h.pos;
        self.look_h = 1.5;
        (self.mode, self.look_from_s, self.look_blend_len) = (0, 0, 90);
        (self.kh, self.kv, self.dh, self.dv) = (0.015, 0.0125, 0.2, 0.2);
        self.look_h_rate = 0.005;
        (self.mode_t, self.look_blend, self.look_h_ovr, self.look_h_tgt, self.look_h_vel) = (0, 0, 0, 0.0, 0.0);
        (self.vgap, self.vgap_t) = (0.0, 0);
        (self.pivot_h, self.dist, self.base_dist) = (2.0, 4.64, 4.64);
        (self.dist_rate, self.ph_rate) = (0.003, 0.003);
        (self.yaw_step, self.pitch_step, self.dist_v, self.yaw_v, self.el_v) = (0.0, 0.0, 0.0, 0.0, 0.0);
        (self.dist_ovr, self.ph_ovr, self.dist_ovr_v, self.ph_v) = (0, 0, 0.0, 0.0);
        self.leash = 1;
        self.leash_k = 0.85;
        self.row_blend = 0;
        (self.bias_k, self.bias_d, self.bias, self.bias_v) = (0.005, 0.2, 0.0, 0.0);
        (self.pivot_h_v, self.look_h_v, self.pitch_neg) = (0.0, 0.0, 0);
        (self.yaw_in, self.yaw_in_v, self.pitch_n, self.pitch_n_v) = (0.0, 0.0, 0.0, 0.0);
        self.yaw_rate = YAW_RATES[0];
        (self.script, self.script_yaw, self.plat_yaw, self.script_pitch) = (0, 0.0, 0.0, 0.0);
        (self.toward_t, self.toward_lock, self.pull, self.pull_max) = (0, 0, self.dist, 6.0);
        (self.red, self.fast_rec, self.end_class, self.blocked, self.no_chain) = (0.0, 0, 0, 0, 0);
        self.rec_t = 2000;
        (self.sph_scale, self.sph_count, self.sph_step) = (1.0, 8.0, 0.1);
        match pose {
            None => {
                self.target_reset(inp);
                self.snap(inp);
            }
            Some((pos, rows)) => {
                let (s, hp) = (self.up2, h.pos);
                (self.target, self.smooth) = (hp, hp);
                self.vtarget = scale(s, dot(hp, s));
                (self.vel_h, self.vel_v, self.look_s_vel) = ([0.0; 3], [0.0; 3], [0.0; 3]);
                self.pivot = add(hp, scale(s, self.pivot_h));
                self.look = add(hp, scale(s, self.look_h));
                self.look_s = self.look;
                (self.pos, self.rows, self.owner) = (pos, rows, None);
                self.saved_fwd = rows[0];
                (self.row_blend, self.row_blend_inv) = (90, 1.0 / 90.0);
            }
        }
        self.off = sub(self.pos, self.pivot);
        self.placed = self.off;
        self.desired = self.pos;
        let hz = [self.off[0], self.off[1], 0.0];
        self.red = self.dist - len(hz);
        if self.red < -0.1 { self.fast_rec = 1; }
        self.pivot_h_s = self.pivot_h;
        self.look_h_s = self.look_h;
    }

    /// `0x421b38`: the target from the ground target, the look and the pivot above it, the springs at rest.
    fn target_reset(&mut self, inp: &CamInput) {
        let (tg, _) = self.ground_target(inp, false);
        let v = scale(self.up2, dot(tg, self.up2));
        self.vtarget = v;
        self.target = add(sub(tg, v), v);
        self.look = add(scale(self.up_s, self.look_h), self.target);
        self.look_s = self.look;
        self.look_s_vel = [0.0; 3];
        (self.mode, self.mode_inv, self.mode_prev, self.mode_t) = (0, 1.0, 0, 0);
        self.smooth = self.target;
        self.vel_h = [0.0; 3];
        self.vel_v = [0.0; 3];
        self.pivot = add(scale(self.up_s, self.pivot_h), self.target);
    }

    /// `0x424548(1)`: behind Ratchet at the distance and pivot height (his rows), pulled in 0.5 short of a wall on the
    /// line from the look point; the rows look at the look point.
    fn snap(&mut self, inp: &CamInput) {
        let r = inp.hero.rows;
        let (b, u) = (-self.dist, self.pivot_h);
        let mut pos = add(self.target, add(scale(r[0], b), scale(r[2], u)));
        let look = add(self.target, scale(r[2], self.look_h));
        if let Some(hit) = inp.line(look, pos, self.line_flags) {
            let w = sub(hit, look);
            let l = len(w);
            pos = if l == 0.0 { look } else { add(look, scale(w, (l - 0.5) / l)) };
        }
        let pos = inp.shorten_follow_view(pos).unwrap_or(pos);
        self.pos = pos;
        let look = add(scale(self.up2, self.look_h), self.target);
        let fwd = norm(sub(look, pos), 1.0);
        let left = norm(cross(self.up2, fwd), 1.0);
        let up = cross(fwd, left);
        self.rows = [fwd, left, up];
        self.saved_fwd = fwd;
    }

    /// `0x4219d0(flag)`: the hero, or (in the air, `0x18a16c` ≠ 0) the ground under him — straight down by the height
    /// when `flag` and he is under 30 high, else a line (flags 0x12) from 0.2 up to 30 down (none: the hero, −1).
    fn ground_target(&self, inp: &CamInput, flag: bool) -> (V3, i32) {
        let h = inp.hero;
        if h.f16c == 0 { return (h.pos, 1); }
        if h.height < 30.0 && flag { return (add(h.pos, scale(self.up2, -h.height)), 1); }
        let a = add(h.pos, scale(self.up2, 0.2));
        let b = add(h.pos, scale(self.up2, -30.0));
        match inp.line(a, b, 0x12) {
            Some(p) => (p, 0),
            None => (h.pos, -1),
        }
    }

    /// One camera update (`0x2d9f38` with the follow camera current): the flags, the motion pre-step, the type-0
    /// update `0x4278c8`.
    /// A moby's turn ([`CamTurn`]) is taken first; the offset is left for the turners after.
    pub fn update(&mut self, inp: &CamInput, tweaks: &mut CamTweaks) {
        if let Some(t) = tweaks.turn.take() {
            self.script |= t.script;
            (self.script_yaw, self.yaw_rate) = (t.yaw, t.rate);
        }
        if let Some((d, rate)) = tweaks.follow_dist.take() { self.set_dist(d, rate, false); }
        if let Some((h, rate)) = tweaks.follow_pivot.take() { self.set_pivot_h(h, rate); }
        let a = std::mem::take(&mut tweaks.follow);
        if let Some((h, rate, add)) = a.look_h { self.set_look_h(h, rate, add); }
        if let Some(p) = a.pitch { self.set_script_pitch(p); }
        if let Some((k, d)) = a.h_spring { self.set_h_spring(k, d); }
        if let Some((k, d)) = a.v_spring { self.set_v_spring(k, d); }
        if a.look_from_s { self.look_from_s = 1; }
        if a.lock_toward { self.lock_toward(); }
        self.step(inp, tweaks);
        tweaks.off = self.off;
        tweaks.shift = [0.0; 3];
    }

    /// `0x2d9f38`'s steps with the follow camera current (see [`FollowCamera::update`]).
    fn step(&mut self, inp: &CamInput, tweaks: &mut CamTweaks) {
        self.ticks += 1;
        self.pre_flags(inp);
        self.pre_motion(inp);
        self.platform_carry(inp, tweaks.shift);
        let req = tweaks.apply(self, inp);
        self.state_tweaks(inp, req);
        self.targets(inp, tweaks.look_spring);
        self.leash();
        self.stick(inp);
        if self.avoidance(inp) { return; }
        self.placement(inp);
        self.rows(inp);
        self.spring_back();
    }

    /// The camera's yaw (`0x1b8d58`): the forward row's.
    pub fn yaw(&self) -> f32 { self.rows[0][1].atan2(self.rows[0][0]) }
    /// `0x1b8dd0`: the camera's up (the smoothed up the motion pre-step keeps).
    pub fn up(&self) -> V3 { self.up2 }
    /// The pitch from the forward row.
    pub fn pitch(&self) -> f32 { (-self.rows[0][2]).atan2((self.rows[0][0] * self.rows[0][0] + self.rows[0][1] * self.rows[0][1]).sqrt()) }

    /// Whether world geometry blocks the current eye's view of the controlled body.
    pub fn hero_view_blocked(&self, inp: &CamInput) -> bool {
        inp.line(target_point(inp.hero), self.pos, self.line_flags).is_some()
    }

    /// `0x2d9ba8`: the end sphere's flags `0x1b17d4` 0x14 and the sphere chain's `0x1b17d0` 0x94 — through the water
    /// (0x34 / 0xb4) only in level 6's pool (x 485.7..570.7, y 250..334.5) in groups 0x11 / 0x12 or the wading walk
    /// 0x70 (the camera above the water out of group 0x11 keeps 0x14; the water value written first is otherwise
    /// overwritten); the line's `0x1b17cc` 0xb4 through the water, or through the liquid under him instead (lava
    /// 0x1b4, a pit 0xbb4, quicksand 0x3b4, a deep liquid 0xdb4), kept (`0x1b8e60`) until he is over water again.
    fn pre_flags(&mut self, inp: &CamInput) {
        let h = inp.hero;
        let mut in_water = 0x14;
        if matches!(h.group, 0x11 | 0x12) || h.state == 0x70 { in_water = 0x34; }
        if h.group != 0x11 && h.surf.water_z < self.pos[2] { in_water = 0x14; }
        let mut end = 0x14;
        if inp.level == 6 && 485.7 < h.pos[0] && h.pos[0] < 570.7 && 250.0 < h.pos[1] {
            end = in_water;
            if h.pos[1] < 334.5 { end = 0x34; }
        }
        self.end_flags = end;
        self.sph_flags = end | 0x80;
        let s = &h.surf;
        let bits = if s.hot { 0x100 } else if s.pit { 0xb00 } else if s.sand { 0x300 } else if s.deep { 0xd00 } else if s.water { 0 } else { self.liquid_bits };
        self.line_flags = bits | 0xb4;
        self.liquid_bits = bits;
    }

    /// `0x2d9760`: up = −gravity, its smoothed copy (0.015, 0.2; nudged off a flip below −0.98), the hero's horizontal
    /// motion (direction and length), the smoothed hero (z springs 0.0075 / 0.175 unless in a jump, `0x18c2c0` =
    /// 0x50), the yaw history.
    fn pre_motion(&mut self, inp: &CamInput) {
        let h = inp.hero;
        // `0x2ef138(−1, up, 0x18a0e0)`: the magnetic frame sets Ratchet's down independently of sphere gravity.
        let mut u = if h.gravity.on || (h.gravity.mode == 1 && !h.gravity.cylinder) {
            norm(h.gravity.down, -1.0)
        } else {
            [0.0, 0.0, 1.0]
        };
        self.up2_prev = self.up2;
        self.up2 = u;
        if dot(self.up_s, u) < -0.98 { u = add(u, [0.2; 3]); }
        self.up_s = interp3(self.up_s, u, 0.015, 0.2, &mut self.up_vel);
        self.up_s = norm(self.up_s, 1.0);
        let delta = sub(h.pos, self.prev_hero);
        let hm = sub(delta, scale(self.up2, dot(delta, self.up2)));
        self.h_speed = len(hm);
        self.move_dir = if self.h_speed == 0.0 { [0.0; 3] } else { scale(hm, 1.0 / self.h_speed) };
        self.prev_hero = h.pos;
        self.hero_s[0] = h.pos[0];
        self.hero_s[1] = h.pos[1];
        if !(h.cam_mode == 0x50 && h.state != 0x11) {
            self.hero_s[2] = interp(self.hero_s[2], h.pos[2], 0.0075, 0.175, 0.0, &mut self.hero_s_v);
        }
        self.yaw_hist.rotate_left(1);
        self.yaw_hist[4] = h.rot[2];
    }

    /// `0x421dc8`: the tick's platform carry (`0x189f70`) moves the camera's points with Ratchet — the vertical target
    /// along the up only, the height by the moby under him when it rose more (D+0x158 / +0x15c; not on a magnetic
    /// walkway) — and turns the yaw by the carry's turn (D+0x1e0; class 0x22d after 31 updates); the rigid follow of
    /// the slide states 0xb / 0xc. The camera's own shift `0x1b8fc0` ([`CamTweaks::shift`]) is added to the carry
    /// (its yaw `+0xc` is not ported: no writer sets it).
    fn platform_carry(&mut self, inp: &CamInput, shift: V3) {
        let h = inp.hero;
        let mut d = add(h.carry, shift);
        let magnet = h.surf.boots != 0;
        match inp.ground {
            // The frames (`0x1a8ff0`) drop the moby as the walkway does.
            Some((id, _, z)) if !magnet && !h.gravity.on => {
                if self.plat_moby == Some(id) {
                    let rise = z - self.plat_z;
                    if 0.0 < rise && d[2] < rise { d[2] = rise; }
                } else {
                    self.plat_moby = Some(id);
                }
                self.plat_z = z;
            }
            _ => self.plat_moby = None,
        }
        for p in [&mut self.pos, &mut self.smooth, &mut self.target, &mut self.look_s, &mut self.raise_b, &mut self.desired] { *p = add(*p, d); }
        self.vtarget = add(self.vtarget, scale(self.up2, dot(d, self.up2)));
        if !magnet && !(inp.ground.is_some_and(|g| g.1 == 0x22d) && self.ticks < 0x1f) { self.plat_yaw = h.carry_yaw; }
        if h.state == 0xb || h.state == 0xc {
            self.leash = 0;
            let s = scale(self.move_dir, self.h_speed);
            for p in [&mut self.pos, &mut self.smooth, &mut self.target, &mut self.look_s, &mut self.desired] { *p = add(*p, s); }
        }
    }

    /// `0x4239d0`, the branches for Ratchet on foot: the vertical spring follows the vertical gap (D+0x150, at most 2:
    /// `kv = (0.0125 − 0.002)·gap/2 + 0.002`) in the air and for 15 ticks after landing; the knock-down states 0x78 /
    /// 0x7c drop the sphere chain. The other branches (groups 0x1e, 0x11, 5, 0x10, the bodies, the focus mobys, the
    /// auto-centre, the camera-tweak requests) are not ported.
    fn state_tweaks(&mut self, inp: &CamInput, req: Option<usize>) {
        let h = inp.hero;
        if h.state == 0x7c || h.state == 0x78 { self.no_chain = 1; }
        if h.grounded_ticks == 0 || self.vgap_t != 0 {
            let g = self.vgap.min(2.0);
            self.kv = (0.0125 - 0.002) * g * 0.5 + 0.002;
            if h.grounded_ticks == 0 { self.vgap_t = 0xf; } else { self.vgap_t -= 1; }
        }
        if h.group == 0x1e {
            self.look_h = 0.75;
            self.set_v_spring(0.04, 0.2);
        }
        if inp.level == 1 && h.state == 0x30 && 75.0 < h.pos[2] && h.pos[2] < 105.0 {
            self.script_pitch = 0.872_664_6;
            self.script |= 3;
        }
        if h.cam_mode == 0xd && h.ledge.cooldown != 0 {
            let y = crate::hero::physics::add_rot(h.ledge.yaw, std::f32::consts::PI);
            self.face_toward(0.209_439_5, [y.cos(), y.sin(), 0.0], 0.0);
            self.look_from_s = 1;
        }
        if h.group == 0x11 {
            self.look_h = 0.25;
            self.set_pivot_h(0.5, 0.003);
        }
        let glide = h.group == 5;
        // Not in the gravity frames (`0x1a8ff0`).
        if glide && !h.gravity.on {
            self.look_h = 0.25;
            self.set_pivot_h(if h.mode == 1 && req.is_none() { 1.5 } else { 2.5 }, 0.003);
        }
        if h.group == 0x10 { self.look_h = 0.25; }
        // Clank (`0x18c0d4` = 1): the distance 3 and heights 1 unless a level camera holds this one (D+0x240) or a
        // tweak request is in force.
        if h.mode == 1 {
            if self.owner.is_none() && req.is_none() {
                self.set_dist(3.0, 0.003, true);
                if !glide {
                    self.look_h = 1.0;
                    self.set_pivot_h(1.0, 0.003);
                }
            }
            self.sph_scale = 0.6;
        }
        // Giant Clank (`0x18c0d4` = 2; L22 `0x424dd0`, L23 `0x43a408`, the values `$gp+0x274c..` / L23 `$gp+0x2dfc..`):
        // the look height 9, the distance 12 and the pivot 15 (unless D+0x250 is 2 or more: not kept, 0 here), snapped
        // behind him in the camera's first two updates (`0x1b9004`); running toward the camera does not pull it in; the
        // sphere chain at scale 2, step 0.14.
        if h.mode == 2 {
            self.set_look_h(9.0, 0.005, false);
            self.set_dist(12.0, 0.003, true);
            self.set_pivot_h(15.0, 0.003);
            if self.ticks < 2 {
                (self.dist, self.pivot_h, self.look_h) = (12.0, 15.0, 9.0);
                (self.pivot_h_s, self.look_h_s) = (15.0, 9.0);
                self.snap(inp);
            }
            self.lock_toward();
            (self.sph_scale, self.sph_step) = (2.0, 0.14);
        }
        if h.state == 0x81 {
            self.look_from_s = 1;
            self.set_h_spring(1.0, 1.0);
            self.set_v_spring(0.06, 0.2);
            self.toward_lock = 1;
        }
        if h.state == 0x7b {
            self.set_h_spring(0.04, 0.2);
            self.face_toward(0.785_398_2, h.rows[0], 0.0);
            self.set_dist(3.0, 0.003, false);
            self.toward_lock = 1;
        }
        // Strafing (L2 / R2 held): no leash, the look from the smoothed target, a firm horizontal spring.
        if h.state != 0x81 && (h.state == 0x7e || h.state == 0x82 || h.strafe != 0) && inp.strafe_held {
            self.leash = 0;
            self.look_from_s = 1;
            self.set_h_spring(0.04, 0.2);
        }
    }

    /// `0x425f18(d, rate, base)`: the distance overridden toward `d`; with `base`, the base distance too.
    pub fn set_dist(&mut self, d: f32, rate: f32, base: bool) {
        (self.dist_ovr, self.dist_rate, self.dist_tgt) = (1, rate, d);
        if base { self.base_dist = d; }
    }
    /// `0x425f60(h, rate)`: the pivot height overridden toward `h`.
    pub fn set_pivot_h(&mut self, h: f32, rate: f32) { (self.ph_rate, self.ph_ovr, self.ph_tgt) = (rate, 1, h); }
    /// `0x425f98(h, rate, add)`: the look height overridden toward `h` (with `add`, the default's + `h`).
    pub fn set_look_h(&mut self, h: f32, rate: f32, add: bool) {
        (self.look_h_ovr, self.look_h_rate) = (1, rate);
        self.look_h_tgt = if add { self.d0_look_h + h } else { h };
    }
    /// `0x425fe8(yaw, a, b)`: the yaw target, its rates in arc seconds a tick.
    pub fn set_yaw_target(&mut self, yaw: f32, a: f32, b: f32) {
        self.yaw_tgt = yaw;
        (self.yaw_accel, self.yaw_brake) = (a * 4.848_137_5e-6, b * 4.848_137_5e-6);
    }
    /// `0x426110`: running toward the camera does not pull it in this tick.
    pub fn lock_toward(&mut self) { self.toward_lock = 1; }
    /// `0x426058`: the leash on or off for the tick.
    pub fn set_leash(&mut self, on: bool) { self.leash = on as i16; }
    /// `0x426030`: the scripted pitch for the tick.
    pub fn set_script_pitch(&mut self, p: f32) { self.script_pitch = p; }
    /// `0x425e88(slot, priority)`: taken by level camera `slot` when free, already its, or held by one of a lower
    /// priority (`priority_of`).
    pub fn take(&mut self, slot: usize, priority_of: impl Fn(usize) -> u8) -> bool {
        match self.owner {
            None => self.owner = Some(slot),
            Some(o) if o == slot => {}
            Some(o) if priority_of(o) < priority_of(slot) => self.owner = Some(slot),
            Some(_) => return false,
        }
        true
    }
    /// `0x425e50(slot)`: given back by `slot`.
    pub fn release(&mut self, slot: usize) { if self.owner == Some(slot) { self.owner = None; } }
    /// No stick turn this tick (D+0x194 and D+0x1c8 within 0.01; the placed view's test).
    pub fn stick_still(&self) -> bool { self.yaw_step.abs() <= 0.01 && self.pitch_n.abs() <= 0.01 }

    /// The placed view's snap (`0x42b428`'s first two ticks): the camera at `at`, `dist` from Ratchet across and
    /// `height` above him, its yaw offset `yaw` and look height `look_h`; the pivot, offset, look point, targets and
    /// the rows' smoothed heights set from them, the motion's springs at rest.
    pub fn placed_snap(&mut self, at: V3, hero: V3, dist: f32, height: f32, yaw: f32, look_h: f32) {
        let up = self.up2;
        self.pos = at;
        self.desired = at;
        (self.dist, self.pivot_h, self.yaw_off, self.look_h) = (dist, height, yaw, look_h);
        self.pivot = add(hero, scale(up, height));
        self.off = sub(at, self.pivot);
        self.placed = self.off;
        self.look = add(hero, scale(up, look_h));
        self.look_s = self.look;
        (self.target, self.smooth) = (hero, hero);
        self.red = 0.0;
        (self.bias, self.bias_v) = (0.0, 0.0);
        (self.look_h_s, self.look_h_v, self.pivot_h_s, self.pivot_h_v) = (look_h, 0.0, height, 0.0);
        self.pitch_neg = 0;
    }

    /// `0x426080` / `0x4260c8`: the horizontal / vertical springs (0 keeps a value).
    pub fn set_h_spring(&mut self, k: f32, d: f32) {
        if k != 0.0 { self.kh = k; }
        if d != 0.0 { self.dh = d; }
    }
    pub fn set_v_spring(&mut self, k: f32, d: f32) {
        if k != 0.0 { self.kv = k; }
        if d != 0.0 { self.dv = d; }
    }
    /// `0x426410(rate, 0, dir)` / `0x4261a0`: the yaw input scripted toward `dir` (the angle between it and the
    /// camera's offset across the up, smoothed and capped at 1, its sign the side), at the yaw rate `rate`.
    pub fn face_toward(&mut self, rate: f32, dir: V3, limit: f32) {
        if rate == 0.0 { return; }
        self.yaw_rate = rate;
        let up = self.up_s;
        let flat = |v: V3| sub(v, scale(up, dot(v, up)));
        let (a, b) = (flat(dir), flat(self.off));
        let (la, lb) = (len(a), len(b));
        if la == 0.0 || lb == 0.0 { return; }
        let c = (dot(a, b) / (la * lb)).clamp(-1.0, 1.0);
        // `0x2ef478` is asin (π/2 − √(1 − x)·P(x)).
        let ang = c.asin();
        let side = if 0.0 <= dot(cross(up, a), b) { 1.0 } else { -1.0 };
        let f = std::f32::consts::FRAC_PI_2 - ang;
        let gap = crate::hero::physics::sub_rot(std::f32::consts::PI, f);
        if limit == 0.0 || gap.abs() <= limit {
            // `0x31bc68(−1, 0, 1, 0, x)`: the smooth step over −1..1.
            let x = (gap * 0.636_619_75).clamp(-1.0, 1.0);
            self.script_yaw = (x * (1.5 - 0.5 * x * x)).min(1.0) * side;
        }
    }

    /// `0x422138`: the target mode (D+0x124). From mode 0: group 2 / 0x1e → 1 (10 ticks); state 0xf → 3 (the raise 3.0
    /// over 85, look 30); 0xc → 8 (30); 0xb → 6 (the raise 1.0 over 35, 30); 0xd / 0xe → 5 (the raise 3.5 over 45, 30);
    /// group 4 → 2 (30). From the others as R&C1's `0x30fb08`, with group 0x1e beside 2 and 4.
    fn target_mode(&mut self, inp: &CamInput) {
        let h = inp.hero;
        let set = |c: &mut FollowCamera, prev: u8, m: u8, k: i16| {
            c.mode_prev = prev;
            c.mode = m;
            c.mode_t = k;
            c.mode_inv = 1.0 / k as f32;
        };
        let raise = |c: &mut FollowCamera, ticks: i16, ht: f32| {
            c.raise_t = ticks;
            c.raise_inv = 1.0 / ticks as f32;
            c.raise_frozen = 0;
            let base = c.ground_target(inp, true).0;
            c.raise_b = scale(c.up2, dot(c.up2, add(scale(c.up_s, ht), base)));
            c.raise_a = c.vtarget;
        };
        let m = self.mode;
        if m == 0 {
            if h.group == 2 || h.group == 0x1e {
                set(self, 0, 1, 10);
            } else if h.state == 0xf {
                set(self, 0, 3, 30);
                raise(self, 85, 3.0);
            } else if h.state == 0xc {
                set(self, 0, 8, 30);
            } else if h.state == 0xb {
                set(self, 0, 6, 30);
                raise(self, 35, 1.0);
            } else if h.state == 0xd || h.state == 0xe {
                set(self, 0, 5, 30);
                raise(self, 45, 3.5);
            } else if h.group == 4 {
                set(self, 0, 2, 30);
            }
            return;
        }
        if m == 2 && (h.state == 0x81 || h.state == 0x5b) { return set(self, 2, 1, 10); }
        if m != 9 && m != 1 && h.state == 0x14 {
            self.mode_prev = m;
            self.mode = 9;
            self.mode_t = 0;
            self.mode_inv = 1.0;
            raise(self, 30, 1.5);
            return;
        }
        if (m == 1 || m == 2) && !matches!(h.group, 4 | 2 | 0x1e) && h.state != 0x81 {
            self.mode = 0;
            self.mode_inv = 1.0;
            self.mode_t = 0;
            return;
        }
        let to_six = |c: &mut FollowCamera, prev: u8| {
            set(c, prev, 6, 30);
            raise(c, 35, 1.0);
        };
        if m == 7 {
            if h.jump.descending == 0 { return to_six(self, 7); }
            if h.group == 2 { return set(self, 7, 1, 20); }
        }
        if m == 4 && h.group != 4 { return set(self, 4, if h.group == 2 { 1 } else { 0 }, 20); }
        if m == 3 && h.state == 0xb { return to_six(self, 3); }
        if m == 5 && h.state == 0xc { return set(self, 5, 8, 30); }
        if m == 8 && h.state != 0xc { return set(self, 8, 0, 20); }
        if m == 6 && h.state != 0xb {
            self.mode_prev = 6;
            self.mode = 0;
            return;
        }
        if (m == 3 || m == 5) && h.group != 4 {
            self.mode_prev = m;
            self.mode = 0;
            return;
        }
        if (m == 9 || m == 10) && (h.group == 2 || 0x36 < h.f16c) {
            set(self, m, 1, 20);
            self.row_blend = 90;
            self.row_blend_inv = 1.0 / 90.0;
            self.saved_fwd = self.rows[0];
            return;
        }
        if m == 9 && h.state != 0x14 { return set(self, 9, 10, 30); }
        if m == 10 && countdown_s(&mut self.raise_t) { set(self, 10, 0, 20); }
    }

    /// `0x421c88(look height)`: the signed angle between the view and the hero's look point (the left component
    /// removed).
    fn view_angle(&self, h: &Hero) -> f32 {
        let p = add(h.pos, scale(self.up_s, self.look_h));
        let v = sub(p, self.pos);
        let v = sub(v, scale(self.rows[1], dot(v, self.rows[1])));
        let l = len(v);
        if l == 0.0 { return 0.0; }
        let a = HALF_PI - asin(dot(v, self.rows[0]) / l);
        if dot(v, self.rows[2]) < 0.0 { -a } else { a }
    }

    /// `0x4227b8`: the vertical target (D+0x70) and the target (D+0x60, horizontal). In mode 2 (a jump) the vertical
    /// target holds until the hero is back on the ground or comes down toward it (landing ETA `0x18a2ce` < 16, here
    /// computed as the jump does), and the mode drops
    /// to 1 when the hero leaves the view (−0.01 rad .. π/2); the raise modes 3 / 5 / 6 / 7 blend from the raise's
    /// start to its end (frozen when the camera touches something); 9 / 10 halfway to the raise's start.
    fn vertical_target(&mut self, inp: &CamInput) -> V3 {
        let h = inp.hero;
        let up2 = self.up2;
        let hero = h.pos;
        let hz = |p: V3| sub(p, scale(up2, dot(p, up2)));
        if h.gravity.on || h.surf.boots != 0 {
            // The sphere flag (`0x1a8ff0`) or magnetic attachment (`0x18a168`): look from the smoothed target,
            // blend length 15, and project the target along up (D+0x80 too). Its countdown
            // D+0x14e (the settle once they go off) and the raise's restart `0x422098` are not ported.
            self.look_from_s = 1;
            self.look_blend_len = 0xf;
            self.vtarget = scale(up2, dot(self.target, up2));
            self.raise_a = self.vtarget;
        }
        match self.mode {
            2 => {
                let leave = h.state == 0x11 || (h.jump.descending != 0 && 0.2 < h.height && {
                    let a = self.view_angle(h);
                    a < -0.01 || HALF_PI < a
                });
                if leave {
                    self.mode = 1;
                    self.mode_t = 10;
                    self.mode_inv = 0.1;
                }
                let mut hold = true;
                if h.f16c == 0 || (h.jump.descending != 0 && h.land_eta(h.jump.g) < 16.0) {
                    let (g, r) = self.ground_target(inp, true);
                    if r == 1 && len(self.vtarget) <= dot(g, up2) { hold = false; }
                }
                if !hold {
                    let (g, _) = self.ground_target(inp, true);
                    let v = scale(up2, dot(g, up2));
                    self.target = sub(g, v);
                    return v;
                }
                self.target = hz(hero);
                self.vtarget
            }
            3 | 5 | 6 | 7 => {
                self.vtarget = lerp(self.raise_b, self.raise_a, self.raise_t as f32 * self.raise_inv);
                if self.raise_frozen == 0 && inp.sphere(0.2, self.pos, 0x12).is_some() {
                    self.raise_b = self.vtarget;
                    self.raise_frozen = 1;
                }
                let v = self.vtarget;
                self.target = hz(hero);
                if countdown_s(&mut self.raise_t) {
                    if self.mode == 6 {
                        self.mode = 7;
                        self.raise_t = 35;
                        self.raise_b = self.raise_a;
                        self.raise_a = self.vtarget;
                    } else {
                        self.mode = 4;
                        self.mode_t = 20;
                        self.mode_inv = 1.0 / 20.0;
                    }
                }
                v
            }
            8 => {
                self.target = hz(hero);
                self.vtarget
            }
            9 | 10 => {
                let v = scale(up2, dot(hero, up2));
                self.target = hz(hero);
                lerp(v, self.raise_a, 0.5)
            }
            _ => {
                let v = scale(up2, dot(hero, up2));
                self.target = hz(hero);
                v
            }
        }
    }

    /// `0x423150`: the target mode and the vertical target, the springs of the smoothed target (horizontal kh / dh,
    /// vertical kv / dv), the look point (blended from the target to the smoothed one over 90 ticks while
    /// `look_from_s`), the smoothed look (`0x423050`), the pivot, and the ceiling / floor lines 20 along up from 0.5
    /// above the feet that keep the pivot inside. `spring`: the smoothed look's ([`CamTweaks::look_spring`]).
    fn targets(&mut self, inp: &CamInput, spring: [f32; 2]) {
        let h = inp.hero;
        self.target_mode(inp);
        let v = self.vertical_target(inp);
        self.vtarget = v;
        let (up2, up_s) = (self.up2, self.up_s);
        let mut sv = scale(up2, dot(up2, self.smooth));
        let mut sh = sub(self.smooth, sv);
        self.vgap = len(sub(sv, self.vtarget));
        sv = interp3(sv, self.vtarget, self.kv, self.dv, &mut self.vel_v);
        sh = interp3(sh, self.target, self.kh, self.dh, &mut self.vel_h);
        self.target = add(self.target, self.vtarget);
        self.smooth = add(sh, sv);
        let lo = scale(up_s, self.look_h);
        if self.look_from_s == 0 {
            countdown_s(&mut self.look_blend);
            if self.look_blend < 0 { self.look_blend = 0; }
        } else {
            self.look_blend = (self.look_blend + 1).min(self.look_blend_len);
        }
        let tt = self.look_blend as f32 / self.look_blend_len.max(1) as f32;
        self.look = add(lo, lerp(self.target, self.smooth, tt));
        // `0x423050`: the smoothed look, faster in modes 1 / 3 / 5 / 6 / 7 at the mode's start.
        if countdown_s(&mut self.mode_t) { self.mode_prev = self.mode; }
        let tm = self.mode_t as f32 * self.mode_inv;
        let tgt = add(lo, if self.mode == 1 { h.pos } else { self.target });
        let (k, dd) = if matches!(self.mode, 1 | 3 | 5 | 6 | 7) { (0.06 + (spring[0] - 0.06) * tm, 0.4 + (spring[1] - 0.4) * tm) } else { (spring[0], spring[1]) };
        self.look_s = interp3(self.look_s, tgt, k, dd, &mut self.look_s_vel);
        // The pivot and the lines.
        let base = add(h.pos, scale(up_s, 0.5));
        self.pivot = add(scale(up_s, self.pivot_h), self.target);
        let hh = 0.25 + (self.sph_step * self.sph_scale) * (self.sph_count - 1.0);
        let top = add(base, scale(up_s, 20.0));
        let bottom = sub(base, scale(up_s, 20.0));
        let cc = inp.line(base, top, self.line_flags).unwrap_or(top);
        let mut ff = inp.line(base, bottom, self.line_flags).unwrap_or(bottom);
        let p = if len(sub(ff, cc)) < hh + hh {
            scale(add(cc, ff), 0.5)
        } else if len(sub(cc, self.target)) <= self.pivot_h + hh {
            sub(cc, scale(up_s, hh))
        } else {
            if dot(ff, up2) < dot(self.target, up2) { ff = self.target; }
            self.pivot = add(scale(up_s, self.pivot_h), ff);
            return;
        };
        self.pivot = p;
        self.ph_tgt = dot(sub(p, self.target), up_s);
        self.ph_rate = 0.006;
        self.ph_ovr = 1;
    }

    /// `0x4269a0`: the offset blends toward desired − pivot (`0x1a8900`), kept between distance − reduction and the
    /// distance.
    fn leash(&mut self) {
        if self.leash <= 0 { return; }
        let w = sub(self.desired, self.pivot);
        self.off = lerp(self.off, w, self.leash_k);
        let mut l = len(self.off);
        if self.dist < l {
            l = self.dist;
            self.off = norm(self.off, l);
        } else {
            let e = self.dist - self.red;
            if l < e {
                l = e;
                self.off = norm(self.off, l);
            }
        }
        self.red = self.dist - l;
    }

    /// `0x4264a8` + `0x426628`: the right stick turns the offset about up (the yaw input springs 1 / 1, times the yaw
    /// rate; no input: the platform's yaw) and tilts it (the pitch input past a 0.3 dead zone, ×1/0.7, springs at 0.02,
    /// or 0.01 while easing back; the elevation aimed at = input · 40°, stepped by at most 1.75° a tick).
    fn stick(&mut self, inp: &CamInput) {
        let [rx, ry] = inp.rstick;
        let mut yi = if self.script & 1 != 0 { 0.0 } else if inp.yaw_normal { -rx } else { rx };
        if yi == 0.0 {
            if self.script_yaw != 0.0 { yi = self.script_yaw; }
        } else {
            self.yaw_rate = YAW_RATES[inp.speed.min(2)];
        }
        let pi = if self.script & 2 != 0 {
            self.script_pitch / DEG40
        } else {
            let p = if inp.pitch_normal { -ry } else { ry };
            if p == 0.0 { self.script_pitch / DEG40 } else { p }
        };
        let up_s = self.up_s;
        self.yaw_in = interp(self.yaw_in, yi, 1.0, 1.0, 0.0, &mut self.yaw_in_v);
        self.yaw_step = self.yaw_rate * self.yaw_in;
        let p = if pi < -0.3 { (pi + 0.3) * 1.428_571_5 } else if 0.3 < pi { (pi - 0.3) * 1.428_571_5 } else { 0.0 };
        let cur = self.pitch_n;
        let easing = p.abs() < cur.abs() && ((p < 0.0 && cur < 0.0) || (0.0 < p && 0.0 < cur));
        let rate = if p == 0.0 || easing { 0.01 } else { 0.02 };
        self.pitch_n = interp(cur, p, 1.0, 1.0, rate, &mut self.pitch_n_v);
        let tgt = self.pitch_n * DEG40;
        self.off = rot(self.off, if yi == 0.0 { self.plat_yaw } else { self.yaw_step }, up_s);
        let e = dot(self.off, up_s);
        let l = len(self.off);
        let ax = norm(cross(self.off, up_s), 1.0);
        let el = e.atan2(l);
        if el.abs() < tgt.abs() && rate == 0.01 { self.pitch_n = el / DEG40; }
        self.pitch_step = if el < tgt {
            if tgt < add_rot(el, DEG1_75) { sub_rot(tgt, el) } else { DEG1_75 }
        } else if tgt < el {
            if self.end_class < 0 { 0.0 } else if add_rot(el, -DEG1_75) < tgt { sub_rot(tgt, el) } else { -DEG1_75 }
        } else {
            0.0
        };
        if tgt < 0.0 { self.pitch_neg = 1; }
        self.off = rot(self.off, self.pitch_step, ax);
    }

    /// `0x4258d0`: the sphere chain and the end sphere pull the offset in (the reduction D+0x220, at most down to 1.5
    /// from the distance); the reduction restores over 2000 ticks once nothing blocks and the right stick is still; a
    /// line pivot → camera blocked for 30 ticks resets the camera (`0x2da160`; returns true then).
    fn avoidance(&mut self, inp: &CamInput) -> bool {
        // The mobys about the camera's line (`0x2e14b0`, a sphere midway between the pivot and the camera): the five
        // classes it steers around turn it 1° away when within 25° of its offset; the others without a mesh (only
        // primitives, `0x31d100`) and 0xb6b are left out of the avoidance's tests.
        let off = self.near_mobys(inp);
        let without;
        let scene;
        let filtered;
        let inp = match (inp.scene, off.is_empty()) {
            (Some(sc), false) => {
                without = crate::collision::mobys::Without { inner: sc.mobys, off: &off };
                scene = MobyScene { mobys: &without, grid: sc.grid, classes: sc.classes, cache: sc.cache };
                filtered = CamInput { scene: Some(&scene), ..*inp };
                &filtered
            }
            _ => inp,
        };
        let mut blocked = false;
        if self.no_chain == 0 && self.sphere_chain(inp) { blocked = true; }
        if self.end_sphere(inp) { blocked = true; }
        if self.dist - self.red < 1.5 {
            self.rec_t = 2000;
            self.red = self.dist - 1.5;
        }
        let [rx, ry] = inp.rstick;
        let rec = if self.fast_rec != 0 {
            true
        } else if blocked {
            false
        } else if 0 < self.rec_t && self.rec_t < 2000 {
            true
        } else {
            rx < 0.3 && ry < 0.3
        };
        if rec {
            if countdown_s(&mut self.rec_t) { self.fast_rec = 0; }
            if self.fast_rec != 0 && countdown_s(&mut self.rec_t) { self.fast_rec = 0; }
            self.red = cos_interp(0.0, self.red, self.rec_t as f32 / 2000.0);
        } else if 2000 < self.rec_t {
            countdown_s(&mut self.rec_t);
        } else {
            self.rec_t = 2000;
        }
        self.off = norm(self.off, self.dist - self.red);
        let e = add(self.off, self.pivot);
        if inp.hero.state == 0x31 || self.no_chain != 0 {
            self.blocked = 0;
        } else if inp.line(self.pivot, e, self.line_flags).is_some() {
            self.blocked += 1;
            if 0x1d < self.blocked {
                *self = FollowCamera::new(inp);
                return true;
            }
        } else {
            self.blocked = 0;
        }
        false
    }

    /// `0x4258d0`'s first pass: the mobys the camera leaves out this tick, after the yaw nudges.
    fn near_mobys(&mut self, inp: &CamInput) -> Vec<usize> {
        let Some(sc) = inp.scene else { return Vec::new() };
        let mid = lerp(self.pivot, self.pos, 0.5);
        let r = (self.dist - self.red + 1.5) * 0.5;
        let mut off = Vec::new();
        let candidates = crate::collision::mobys::coll_sphere_mobys_matching(sc, mid, r, QueryFlags(1),
            inp.hero_moby, |m, blob| m.o_class == 0xb6b || blob.faces.is_empty());
        for id in candidates {
            let Some(m) = sc.mobys.moby(id) else { continue };
            if !m.collision { continue; }
            if matches!(m.o_class, 0x8ba | 0xd07 | 0x10d0 | 0x477 | 0xb) {
                let c = sub(m.position.map(f32::from_bits), self.pivot);
                let flat = norm(sub(c, scale(self.up2, dot(self.up2, c))), 1.0);
                let ang = (HALF_PI - asin(dot(flat, self.off) / (self.dist - self.red))).abs();
                if ang < 0.436_332_35 {
                    let side = norm(cross(self.up2, self.off), 1.0);
                    let d = if 0.0 < dot(side, c) { -0.017_453_29 } else { 0.017_453_29 };
                    self.off = rot(self.off, d, self.up_s);
                }
            } else {
                off.push(id);
            }
        }
        off
    }

    /// `0x4255e8`: spheres along pivot → offset (radius growing by step · scale from 0.25); a hit that is not behind the
    /// pivot re-aims (`0x4251b8`), and with the right stick moving sideways the reduction grows by 0.075.
    fn sphere_chain(&mut self, inp: &CamInput) -> bool {
        let rx = inp.rstick[0];
        let mut p = self.pivot;
        let mut dir = norm(self.off, 1.0);
        let mut r = 0.25;
        let mut acc = 0.0;
        let mut blocked = false;
        let n = (self.sph_count - 1.0) as i32;
        for i in 0..n {
            if 0 < i {
                if let Some((hit, _)) = inp.sphere(r, p, self.sph_flags) {
                    let behind = i == 1 && dot(sub(hit, p), self.off) < 0.0;
                    if !behind {
                        let q = p;
                        if self.reaim(inp, acc, r, &mut p) {
                            blocked = true;
                            if 0.05 < rx.abs() {
                                let u = norm(sub(hit, q), 1.0);
                                if dot(self.up2, u).abs() < 0.75 {
                                    self.rec_t = 0x884;
                                    self.red += 0.075;
                                    if self.dist - self.red < 0.2 { self.red = self.dist - 0.2; }
                                }
                            }
                            self.off = norm(sub(p, self.pivot), self.dist - self.red);
                            dir = norm(self.off, 1.0);
                        }
                    }
                }
            }
            let s = (self.dist - self.red) / self.dist;
            r += self.sph_step * self.sph_scale;
            acc += r;
            p = add(p, scale(dir, r * s));
        }
        blocked
    }

    /// `0x4251b8`: push the sphere's centre so the pivot → camera segment clears the hit point (three passes).
    fn reaim(&mut self, inp: &CamInput, acc: f32, r: f32, p: &mut V3) -> bool {
        let hh = 0.25 + (self.sph_step * self.sph_scale) * (self.sph_count - 1.0);
        let p0 = *p;
        let a = self.pivot;
        let bp = add(a, self.off);
        let eff = self.dist - self.red;
        let Some((mut hit, mut pc)) = inp.sphere(r, p0, self.sph_flags) else { return false };
        let mut disp = [0.0; 3];
        let mut ret = false;
        for pass in 0..3 {
            if 0 < pass {
                match inp.sphere(r, pc, self.sph_flags) {
                    Some((h2, pc2)) => {
                        hit = add(h2, sub(p0, pc));
                        pc = pc2;
                    }
                    None => break,
                }
            }
            let (dd, c) = seg_dist(hit, a, bp);
            let tt = len(sub(a, c));
            let allow = (0.25 + (hh - 0.25) * (tt / eff)) * 0.75;
            if dd >= allow { break; }
            ret = true;
            let c2 = add(c, norm(sub(c, hit), allow - dd));
            let x = add(a, norm(sub(c2, a), acc));
            let push = sub(x, p0);
            disp = if pass == 0 { push } else { add(disp, push) };
        }
        *p = add(p0, disp);
        ret
    }

    /// `0x424eb8`: the camera's own sphere (radius hh) pushed out up to three times; a floor / ceiling contact keeps
    /// the length, a wall shortens the offset (not below 0.2).
    fn end_sphere(&mut self, inp: &CamInput) -> bool {
        let group = inp.hero.group;
        let rx = inp.rstick[0];
        let mut e = add(self.pivot, self.off);
        self.end_class = 2;
        let hh = 0.25 + (self.sph_step * self.sph_scale) * (self.sph_count - 1.0);
        let mut hit = false;
        for _ in 0..3 {
            let Some((pt, pc)) = inp.sphere(hh, e, self.end_flags) else { break };
            hit = true;
            if self.end_class != 0 {
                let c = dot(self.up2, norm(sub(pt, e), 1.0));
                self.end_class = if 0.75 < c { 1 } else if c < -0.75 { -1 } else { 0 };
            }
            e = pc;
        }
        let l0 = len(self.off);
        self.off = sub(e, self.pivot);
        let ret;
        if self.end_class != 0 {
            self.off = norm(self.off, self.dist - self.red);
            ret = hit;
        } else {
            let mut l = len(self.off);
            if 0.05 < rx.abs() && hit {
                l -= 0.075;
                self.rec_t = 0x884;
            }
            if group != 2 && l0 < l {
                self.off = scale(self.off, l0 / l);
                self.red = self.dist - l0;
                ret = hit;
            } else {
                if l < 0.2 {
                    self.off = if l <= 1e-4 { norm(inp.hero.rows[0], -0.2) } else { scale(self.off, 0.2 / l) };
                    l = 0.2;
                }
                self.red = self.dist - l;
                ret = true;
            }
        }
        if self.end_class == 2 { self.end_class = 0; }
        ret
    }

    /// `0x426fa8`: the distance spring (0.02 / 0.2; running toward the camera: up to 0.04 / 0.3 and pulled out toward
    /// the pull limit).
    fn dist_rate(&mut self, inp: &CamInput) -> (f32, f32) {
        let h = inp.hero;
        let toward = self.toward_lock == 0
            && ((self.toward_t != 0 && self.h_speed == 0.0 && dot(h.rows[0], self.rows[0]) <= -0.3)
                || (1e-4 < self.h_speed.abs() && dot(self.move_dir, self.rows[0]) <= -0.3));
        if toward {
            self.toward_t = 0x78;
            let f = (self.h_speed * 14.2857).min(1.0);
            let x = self.base_dist + (self.pull_max - self.base_dist) * f;
            if self.pull < x { self.pull = x; }
            self.dist_tgt = self.pull;
            self.dist_rate = 0.003;
            self.dist_ovr = 1;
            (0.02 + (0.04 - 0.02) * f, 0.2 + (0.3 - 0.2) * f)
        } else {
            if self.toward_t != 0 {
                self.toward_t = 0;
                self.pull = self.base_dist;
            }
            (0.02, 0.2)
        }
    }

    /// `0x4271e0`: the placed offset springs toward the offset in length (the distance rate), elevation (0.015 / 0.2)
    /// and yaw (0.015 / 0.2); the position = smoothed target + pivot height + placed; then a 0.25 sphere (flags 0x36)
    /// pushes it out of what it touches up to three times, moving the targets with it.
    fn placement(&mut self, inp: &CamInput) {
        let (up_s, up2) = (self.up_s, self.up2);
        let (k, dd) = self.dist_rate(inp);
        self.desired = add(self.pivot, self.off);
        let ddist = self.dist - self.red;
        let ln = interp(len(self.placed), ddist, k, dd, 0.0, &mut self.dist_v);
        let e1 = dot(self.off, up_s);
        let el_d = if 1e-4 <= ddist.abs() { asin(e1 / ddist) } else { 0.0 };
        let e2 = dot(self.placed, up_s);
        let el_p = if 1e-4 <= ln.abs() { asin(e2 / ln) } else { 0.0 };
        let el = ang_interp(el_p, el_d, 0.015, 0.2, 0.0, &mut self.el_v);
        let oh = sub(self.off, scale(up_s, e1));
        let ph = sub(self.placed, scale(up_s, e2));
        let m = len(oh) * len(ph);
        let a = if 1e-4 <= m { HALF_PI - asin(dot(oh, ph) / m) } else { 0.0 };
        let mut ys = ang_interp(0.0, a, 0.015, 0.2, 0.0, &mut self.yaw_v);
        if dot(cross(up_s, ph), oh) < 0.0 { ys = -ys; }
        let v = rot(ph, ys, up_s);
        let v = rot(v, el, cross(v, up_s));
        self.placed = norm(v, ln);
        let base = add(scale(up2, self.pivot_h), self.smooth);
        self.pos = add(base, self.placed);
        let before = self.pos;
        let mut moved = false;
        for _ in 0..3 {
            let Some((pt, pc)) = inp.sphere(0.25, self.pos, 0x36) else { break };
            if dot(self.rows[2], norm(sub(pt, self.pos), 1.0)).abs() <= 0.5 { break; }
            self.pos = pc;
            moved = true;
        }
        if moved {
            let d = sub(self.pos, before);
            for p in [&mut self.target, &mut self.smooth, &mut self.look_s, &mut self.raise_b] { *p = add(*p, d); }
        }
        if let Some(clear) = inp.shorten_follow_view(self.pos) {
            self.placed = add(self.placed, sub(clear, self.pos));
            self.pos = clear;
        }
    }

    /// `0x426a70`: forward toward the look point (horizontal), left, then the pitch toward the look height (the pivot
    /// and look heights smoothed at 0.004 / 0.2), less the bias (on the ground, from the offset's elevation below
    /// −0.1·40°), at most 70°; the row blend toward the saved forward.
    fn rows(&mut self, inp: &CamInput) {
        let up_s = self.up_s;
        let mut fwd = self.rows[0];
        let lh = sub(self.look, scale(up_s, dot(self.look, up_s)));
        let ph = sub(self.pos, scale(up_s, dot(self.pos, up_s)));
        let mut hv = sub(lh, ph);
        if self.yaw_off != 0.0 { hv = rot(hv, self.yaw_off, up_s); }
        let l = len(hv);
        if 0.05 <= l { fwd = scale(hv, 1.0 / l); }
        let left = norm(cross(up_s, fwd), 1.0);
        self.pivot_h_s = interp(self.pivot_h_s, self.pivot_h, 0.004, 0.2, 0.0, &mut self.pivot_h_v);
        self.look_h_s = interp(self.look_h_s, self.look_h, 0.004, 0.2, 0.0, &mut self.look_h_v);
        let dh = self.pivot_h_s - self.look_h_s;
        let e = dot(self.placed, up_s);
        let a = sub(scale(up_s, -e), hv);
        let w = sub(sub(self.pos, a), scale(up_s, -dh));
        let v = sub(w, self.pos);
        let lv = len(v);
        if lv != 0.0 {
            let mut pit = HALF_PI - asin(dot(fwd, v) / lv);
            let up = cross(fwd, left);
            if dot(up, v) < 0.0 { pit = -pit; }
            let mut tb = 0.0;
            if inp.hero.grounded_ticks != 0 {
                let mut q = dot(self.off, up_s).atan2(len(self.off)) / DEG40;
                if q < -0.1 {
                    q = -q;
                    if 0.5 < q { q = 1.0 - q; }
                    tb = (q + q) * 0.261_799_42;
                }
            }
            self.bias = ang_interp(self.bias, tb, self.bias_k, self.bias_d, 0.0, &mut self.bias_v);
            let p = sub_rot(pit, self.bias).clamp(-DEG70, DEG70);
            fwd = norm(rot(fwd, p, left), 1.0);
        }
        if self.row_blend != 0 {
            countdown_s(&mut self.row_blend);
            fwd = norm(lerp(fwd, self.saved_fwd, self.row_blend as f32 * self.row_blend_inv), 1.0);
        }
        let left = norm(cross(up_s, fwd), 1.0);
        let up = cross(fwd, left);
        self.rows = [fwd, left, up];
    }

    /// `0x423768`: the tick's settings back — the yaw rate, the scripted inputs off; the distance, pivot height and look
    /// height spring to their overrides or the defaults (rates +0x1a8 / +0x1b4 / +0x118, 0.2); the springs, the
    /// sphere chain (scale 1, count 8, step 0.1), the pull limit 6, the look blend 90 and the leash restored.
    fn spring_back(&mut self) {
        self.yaw_rate = YAW_RATES[0];
        (self.script_yaw, self.plat_yaw, self.script, self.script_pitch) = (0.0, 0.0, 0, 0.0);
        let t = if self.dist_ovr != 0 { self.dist_tgt } else { self.d0_dist };
        self.dist = interp(self.dist, t, self.dist_rate, 0.2, 0.0, &mut self.dist_ovr_v);
        let t = if self.ph_ovr != 0 { self.ph_tgt } else { self.d0_pivot_h };
        self.pivot_h = interp(self.pivot_h, t, self.ph_rate, 0.2, 0.0, &mut self.ph_v);
        let t = if self.look_h_ovr != 0 { self.look_h_tgt } else { self.d0_look_h };
        self.look_h = interp(self.look_h, t, self.look_h_rate, 0.2, 0.0, &mut self.look_h_vel);
        (self.dist_ovr, self.ph_ovr, self.look_h_ovr) = (0, 0, 0);
        // The yaw offset toward its target, else back to 0 (`0x31ed78`, capped at 1); the target is the tick's.
        if self.yaw_tgt != 0.0 || self.yaw_off != 0.0 {
            approach(self.yaw_tgt, self.yaw_accel, self.yaw_brake, 1.0, &mut self.yaw_off, &mut self.yaw_off_v);
        }
        self.yaw_tgt = 0.0;
        (self.dist_tgt, self.ph_tgt, self.look_h_tgt) = (0.0, 0.0, 0.0);
        self.base_dist = self.d0_dist;
        self.leash = 1;
        self.pitch_neg = 0;
        self.look_from_s = 0;
        (self.kh, self.dh, self.kv, self.dv) = (0.015, 0.2, 0.0125, 0.2);
        (self.bias_k, self.bias_d) = (0.005, 0.2);
        self.look_blend_len = 90;
        (self.sph_scale, self.sph_count, self.sph_step) = (1.0, 8.0, 0.1);
        self.pull_max = 6.0;
        (self.toward_lock, self.no_chain) = (0, 0);
    }
}

/// `0x31ed78(target, a, b, max, x, v)`: `x` toward `target` at a speed `v` that brakes by `b` a tick against the way
/// to go, eases off by `b` (1.1·`b` when it would overshoot less) within its stopping distance `v²/2b`, else heads for
/// √(2b·|d|) (at most `max`) by `a` a tick (`0x31eb18`); `x` lands on the target once the step reaches it.
pub(crate) fn approach(target: f32, a: f32, b: f32, max: f32, x: &mut f32, v: &mut f32) {
    let d = target - *x;
    if *v == 0.0 && d == 0.0 { return; }
    let toward = |v: &mut f32, goal: f32, step: f32| *v += (goal - *v).clamp(-step, step);
    if *v * d < 0.0 {
        *v += if 0.0 <= *v { -b } else { b };
        *x += *v;
        return;
    }
    let stop = if b == 0.0 { f32::INFINITY } else { *v * *v / b * 0.5 };
    if d.abs() < stop {
        toward(v, 0.0, if stop < d.abs() + v.abs() { b } else { b * 1.1 });
    } else {
        let s = (2.0 * b * d).abs().sqrt().min(max);
        toward(v, if d < 0.0 { -s } else { s }, a);
    }
    if d.abs() <= v.abs() { *x = target } else { *x += *v }
}

/// The distance from `p` to the segment a → b and the closest point.
fn seg_dist(p: V3, a: V3, b: V3) -> (f32, V3) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 == 0.0 { 0.0 } else { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) };
    let c = add(a, scale(ab, t));
    (len(sub(p, c)), c)
}

/// The camera record the renderer and the sound layer read (`0x167240`.. in R&C1, R&C2's equivalent): position, Euler,
/// rows (forward, left, up), the current camera's class and the fly-by phase, as PS2 floats.
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraView {
    /// 0x167240: position.
    pub pos: PV4,
    /// 0x167250: Euler (x roll, y pitch, z yaw); **yaw 0x167258 = atan2(fwd.y, fwd.x)**.
    pub euler: PV4,
    /// 0x167450 / 0x167460 / 0x167470: forward, left, up.
    pub rows: [PV4; 3],
    /// The current camera's class (`[0x167280]+0x86`: [`Camera::current_class`]), as this update left it.
    pub class: i32,
    /// The fly-by's phase (class 19's D+0x54, [`flyby`]) while class 19 is current; 0 otherwise.
    pub flyby_phase: i16,
}

impl CameraView {
    pub fn pos_f32(&self) -> [f32; 3] { to_f32x3(self.pos) }
    pub fn rows_f32(&self) -> [[f32; 3]; 3] { self.rows.map(to_f32x3) }
}

// ------------------------------------------------------------------------------------------------
// Math (spec §0).

// ------------------------------------------------------------------------------------------------

// ------------------------------------------------------------------------------------------------
// The first-person camera (type 4) and the camera switch blend

/// A PS2-float vector (x, y, z, w).
pub type PV4 = [crate::ps2v::Pf; 4];

fn to_f32x3(v: PV4) -> [f32; 3] { [v[0].to_f32(), v[1].to_f32(), v[2].to_f32()] }
