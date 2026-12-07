//! The hero's physics helpers and the move pipeline (L00 addresses; native `f32`, docs/plan/decisions.md
//! "native-first"). Each function is the R&C2 routine named in its doc; where R&C1 has the same routine the
//! R&C1 port (`rerac:rc_game::hero::physics`) is the map, never the source.
//!
//! | Routine | L00 | Here |
//! | --- | --- | --- |
//! | Approach / spring velocity / spring / angle difference / turn spring | `0x31eb18` / `0x31e9c8` / `0x31ebd8` / `0x31ef68` / `0x31f0c8` | [`approach`], [`spring_vel`], [`spring`], [`angle_diff`], [`turn_spring`] |
//! | Add / subtract rotations | `0x2efe60` / `0x2efea8` | [`add_rot`], [`sub_rot`] |
//! | Stick → target yaw and speed | `0x2b3af8` | [`Hero::stick_target`] |
//! | Run target speed | `0x2b3e18` | [`Hero::run_target`] |
//! | Turn toward the target yaw | `0x2b4000` | [`Hero::turn_to`] |
//! | Run turn rates | `0x2b4070` | [`Hero::run_turn`] |
//! | Speed approach | `0x2b42c0` | [`Hero::speed_step`] |
//! | Velocity from speed and yaw | `0x2b4310` | [`Hero::set_planar_vel`] |
//! | Wall check | `0x2b4560` | [`Hero::wall_check`] |
//! | Drag | `0x2b5600` | [`Hero::drag`] |
//! | Momentum decay | `0x2b95e0` | [`Hero::momentum_decay`] |
//! | Edge brake | `0x2ba008` | [`Hero::edge_brake`] |
//! | Gravity | `0x2d3860` (mode 0) | [`Hero::gravity`] |
//! | Capsule sizing | `0x2b3400` | [`Hero::size_capsule`] |
//! | Move: integrate, capsule, probe, snap, effective velocity, cap | `0x2b5c68` | [`Hero::move_collide`] |
//! | Capsule resolve / try | `0x2b5b90` / `0x2b56f8` | [`Hero::capsule_resolve`] |
//! | Ground probe | `0x2b4a08` | [`Hero::ground_probe`] |
//! | Step snap | `0x2b5358` (mode 0) | [`Hero::step_snap`] |
//!
//! The gravity frames (crate::gravity, `0x18c0e3` = 2): each helper keeps its world-z code for mode 0 and takes its
//! frame branch (crate::hero::frame) otherwise. Not ported here (noted where they are called): frame mode 1 (the
//! magnetic walkways), the platform carry (`0x189f20`), the water surfaces of the probe. The queries test the mobys when the engine gives
//! a moby scene ([`Env::scene`], R&C2's moby pass is R&C1's: `crate::moby`), ignoring Ratchet's own moby.

use super::Hero;
use rc_formats::collision::Collision;
use crate::collision::mobys::MobyScene;
use crate::collision::{coll_capsule_m, coll_line_m, coll_sphere_hero_groups, coll_sphere_m, CollOutput, QueryFlags};
use crate::pad::PadState;

pub type V3 = [f32; 3];
pub const PI: f32 = std::f32::consts::PI;
/// One tick at 60 Hz (the code writes speeds as `c / 60` and accelerations as `c / 3600`).
pub const DT: f32 = 1.0 / 60.0;

/// What the hero reads outside its block.
pub struct Env<'a> {
    pub coll: &'a Collision,
    pub pad: &'a PadState,
    /// The camera's yaw `0x1b8d58` (the camera update of the previous tick).
    pub cam_yaw: f32,
    /// The camera's position `0x1b8d40`.
    pub cam_pos: V3,
    /// The camera's matrix `0x1b8f70`: rows forward, left, up (the stick turns through it).
    pub cam_rows: [V3; 3],
    /// Option `0x1a7a4c`: mirrored controls.
    pub mirror: bool,
    /// The mobys the queries test (None: the world mesh only) and Ratchet's moby (`0x18c0b0`), which they ignore.
    pub scene: Option<&'a MobyScene<'a>>,
    pub hero_moby: Option<usize>,
    /// The moby loop's completed state and camera, used to build the aim list on demand.
    pub actors: &'a crate::moby::MobyWorld,
    pub target_camera: V3,
    pub target_cache: std::cell::OnceCell<Vec<super::melee::Target>>,
    /// Ratchet's hit record this tick (his moby's `+0xa8`) and the level's death height (`0x1b1a68`).
    pub hit: Option<super::damage::HitIn>,
    pub death_z: Option<f32>,
    /// Clank on Ratchet's back (`0x1a7b02`; without him `0x18c31c` is set) and the back item (`0x2adf18(3)`: 2 the
    /// Heli-Pack, 3 the Thruster-Pack; −1 none).
    pub clank: bool,
    pub pack: i32,
    /// `0x1a7b13`: the Gravity Boots; the Charge Boots on (`0x1a7b36` with the item `0x1a739c` = 0x36); the level
    /// `0x1a79f8`.
    pub boots: bool,
    pub charge_boots: bool,
    /// `0x1a7b14`: the Grind Boots; the level's grind paths (`0x1b1640`).
    pub grind_boots: bool,
    pub rails: &'a [crate::paths::GrindPath],
    pub level: i32,
    /// `0x1a9010`: Maktar's arena master out of its desk state (crate::game::GameState::arena_on).
    pub arena_on: bool,
    /// `0x1a7a48`: the cheat bytes (crate::cheats; [`Env::cheat`]).
    pub cheats: [u8; crate::cheats::LEN],
    /// The liquid grid (crate::water::grid) the water's height query `0x31d7a0` asks; None: none.
    pub liquid: Option<&'a crate::water::grid::Grid>,
}

/// `0x330368(n)`: the stick's angle `min(n, count)` ticks back in the pad's history (1: this tick).
pub fn stick_angle_ago(pad: &PadState, n: i32) -> f32 {
    let k = n.min(pad.hist_count);
    pad.hist_angle[(pad.hist_index as i32 - k).rem_euclid(0x1e) as usize].to_f32()
}

impl Env<'_> {
    pub(crate) fn targets(&self) -> &[super::melee::Target] {
        self.target_cache.get_or_init(|| self.actors.targets(self.target_camera))
    }

    pub(crate) fn actor_class(&self, id: usize) -> Option<i16> {
        self.actors.mobys.get(id).map(|actor| actor.o_class)
    }

    /// `0x2de878(a, b, flags, Ratchet, 0)`: the line query (world mesh only here).
    pub fn line(&self, a: V3, b: V3, flags: u32) -> Option<CollOutput> { coll_line_m(self.coll, self.scene, a, b, QueryFlags(flags), self.hero_moby) }
    /// `0x2df8d8(r, c, flags, Ratchet)`: the sphere query.
    pub fn sphere(&self, c: V3, r: f32, flags: u32) -> Option<CollOutput> { coll_sphere_m(self.coll, self.scene, c, r, QueryFlags(flags), self.hero_moby) }
    /// `0x2e05c8(r, h, base, flags, Ratchet)`: the capsule query.
    pub fn capsule(&self, base: V3, h: f32, r: f32, flags: QueryFlags) -> Option<CollOutput> { coll_capsule_m(self.coll, self.scene, base, h, r, flags, self.hero_moby) }
    /// Cheat byte `b` on (`0x1a7a48[b]`, crate::cheats::cheat).
    pub fn cheat(&self, b: usize) -> bool { self.cheats.get(b).is_some_and(|&c| c != 0) }
}

// ------------------------------------------------------------------------------------------------
// Kernels.

/// `0x2efe60`: `a + b` wrapped to [−π, π).
pub fn add_rot(a: f32, b: f32) -> f32 {
    let mut s = a + b;
    let low = s < -PI;
    if PI <= s { s = s - PI - PI; }
    if low { s = s + PI + PI; }
    s
}

/// `0x2efea8`: `a − b` wrapped the same way.
pub fn sub_rot(a: f32, b: f32) -> f32 { add_rot(a, -b) }

/// `0x2eff48`: the unsigned angle between two yaws (≤ π).
pub fn rot_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    if PI <= d { 2.0 * PI - d } else { d }
}

/// `0x2efef0`: `a` wrapped to [−π, π) by its fraction of a turn: `f = a/2π + ½` less its whole part as the game takes
/// it (the truncation, one less when `f`'s sign bit is set), less ½, times 2π.
pub fn wrap_turn(a: f32) -> f32 {
    let f = a * 0.159_154_94 + 0.5;
    let whole = (f as i32).wrapping_add(f.to_bits() as i32 >> 31);
    ((f - whole as f32) - 0.5) * std::f32::consts::TAU
}

/// `0x320440`: `a` wrapped into −π..π by `modf` (`0x2eff90`): the fraction of `(a + π)/2π` keeping its sign, so an
/// `a` below −π comes back as it is.
pub fn wrap(a: f32) -> f32 {
    let t = (a + PI) * 0.159_154_94;
    (t - t.trunc()) * std::f32::consts::TAU - PI
}

/// `0x31eb18(t, step, &x)`: x moves toward t by at most `step`; returns |t − x|.
pub fn approach(t: f32, step: f32, x: &mut f32) -> f32 {
    let d = (t - *x).clamp(-step, step);
    *x += d;
    (t - *x).abs()
}

/// `0x31ed78(t, accel, brake, max, &x, &v)`: x eased toward t — v speeds up by `accel` toward
/// `min(√(2·brake·|e|), max)`, brakes by `brake` (1.1·brake when it would overshoot) once the stop distance `v²/2·brake`
/// reaches the error, reverses by `brake` when moving away; x lands on t when within |v|. Returns the step.
pub fn ease(t: f32, accel: f32, brake: f32, max: f32, x: &mut f32, v: &mut f32) -> f32 {
    let e = t - *x;
    if *v == 0.0 && e == 0.0 { return 0.0; }
    if *v * e < 0.0 {
        *v += if 0.0 <= *v { -brake } else { brake };
        *x += *v;
        return *v;
    }
    let stop = *v * *v / brake * 0.5;
    if e.abs() < stop {
        approach(0.0, if stop < e.abs() + v.abs() { brake } else { brake * 1.1 }, v);
    } else {
        let s = (2.0 * brake * e).abs().sqrt().min(max);
        approach(if e < 0.0 { -s } else { s }, accel, v);
    }
    if e.abs() <= v.abs() {
        *x = t;
        return e;
    }
    *x += *v;
    *v
}

/// `0x31e9c8(e, k, d, max, &v)`: v clamped to ±|e|, `v += k·e − d·v`, clamped to ±max (max > 0) and to ±|e| again.
pub fn spring_vel(e: f32, k: f32, d: f32, max: f32, v: &mut f32) {
    let ae = e.abs();
    *v = v.clamp(-ae, ae);
    *v += k * e - d * *v;
    if 0.0 < max { *v = v.clamp(-max, max); }
    *v = v.clamp(-ae, ae);
}

/// `0x31ebd8(t, k, d, max, &x, &v)`: [`spring_vel`] on `t − x`, `x += v`; snaps to t when the error is below
/// `0.01·max`. Returns the error.
pub fn spring(t: f32, k: f32, d: f32, max: f32, x: &mut f32, v: &mut f32) -> f32 {
    spring_vel(t - *x, k, d, max, v);
    *x += *v;
    let e = t - *x;
    if e.abs() < max * 0.01 {
        *x = t;
        *v = 0.0;
    }
    e
}

/// `0x31ef68(t, x, mode)`: `sub_rot(t, x)`; with `mode` ±1 a difference of the other sign above 0.1° goes the long
/// way round.
pub fn angle_diff(t: f32, x: f32, mode: i32) -> f32 {
    let d = sub_rot(t, x);
    if mode != 0 && d * mode as f32 <= 0.0 && 0.001_745_33 < d.abs() {
        return if d <= 0.0 { d + 2.0 * PI } else { d - 2.0 * PI };
    }
    d
}

/// `0x31f0c8(t, k, d, max, &a, &v, mode)`: the angle spring. Mode 2 picks ±1 from the signs of t and a. Returns
/// the remaining difference.
pub fn turn_spring(t: f32, k: f32, d: f32, max: f32, a: &mut f32, v: &mut f32, mut mode: i32) -> f32 {
    if mode == 2 {
        mode = if (t <= 0.0 || 0.0 <= *a) && (0.0 <= t || *a <= 0.0) { 0 } else if t < 0.0 { -1 } else { 1 };
    }
    spring_vel(angle_diff(t, *a, mode), k, d, max, v);
    *a = add_rot(*a, *v);
    let e = angle_diff(t, *a, mode);
    if e.abs() < max * 0.01 {
        *a = t;
        *v = 0.0;
        return 0.0;
    }
    e
}

/// `0x31f030(t, step, &v, mode)`: `v` turned toward `t` by at most `step` ([`angle_diff`]).
pub fn approach_angle(t: f32, step: f32, v: &mut f32, mode: i32) {
    let d = angle_diff(t, *v, mode).clamp(-step, step);
    *v = add_rot(*v, d);
}

/// `0x31f230(t, accel, brake, max, &a, &v, mode)`: the angle `a` eased toward `t` ([`ease`] on the angle: the turn
/// speed `v` speeds up by `accel` toward `min(√(2·brake·|e|), max)`, brakes by `brake` once the stop distance reaches the
/// difference, reverses when turning away; `a` lands on `t` when within |v|). Mode 2 picks ±1 as [`turn_spring`].
/// Returns the step (or the last difference).
pub fn turn_ease(t: f32, accel: f32, brake: f32, max: f32, a: &mut f32, v: &mut f32, mut mode: i32) -> f32 {
    if mode == 2 {
        mode = if (t <= 0.0 || 0.0 <= *a) && (0.0 <= t || *a <= 0.0) { 0 } else if t < 0.0 { -1 } else { 1 };
    }
    let e = angle_diff(t, *a, mode);
    if *v == 0.0 && e == 0.0 { return 0.0; }
    if 0.0 <= *v * e {
        let stop = *v * *v / brake * 0.5;
        if e.abs() < stop {
            approach(0.0, if stop < e.abs() + v.abs() { brake } else { brake * 1.1 }, v);
        } else {
            let s = (2.0 * brake * e).abs().sqrt().min(max);
            approach_angle(if e < 0.0 { -s } else { s }, accel, v, 0);
        }
        if e.abs() <= v.abs() {
            *a = t;
            return e;
        }
    } else {
        *v += if 0.0 <= *v { -brake } else { brake };
    }
    *a = add_rot(*v, *a);
    *v
}

/// `0x31f4b0(t, accel, brake, max, &v)`: the speed `v` eased toward `t` as [`ease`] eases a position, without one:
/// against `t` (or `t` = 0) it brakes, clamped at `t`; else it speeds up by `accel` toward `min(√(2·brake·|t|), max)`
/// and brakes by `brake` (1.1·brake when it would overshoot) once `v²/2·brake` reaches `|t|`; within |t| it lands on
/// `t`.
pub fn ease_speed(t: f32, accel: f32, brake: f32, max: f32, v: &mut f32) {
    if t == 0.0 && *v == 0.0 { return; }
    if *v * t < 0.0 || t == 0.0 {
        *v += if 0.0 <= *v { -brake } else { brake };
        if t < 0.0 && *v < t { *v = t; return; }
        if t <= 0.0 { return; }
        if *v <= t { return; }
        *v = t;
        return;
    }
    let stop = *v * *v / brake * 0.5;
    if t.abs() < stop {
        if stop < t.abs() + v.abs() {
            approach(0.0, brake, v);
        } else {
            approach(0.0, brake * 1.1, v);
        }
    } else {
        let s = (2.0 * brake * t).abs().sqrt().min(max);
        approach(if t < 0.0 { -s } else { s }, accel, v);
    }
    if t.abs() <= v.abs() { *v = t; }
}

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn scale(a: V3, s: f32) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn len(a: V3) -> f32 { dot(a, a).sqrt() }
/// `0x2eef88`: a × b. (The game's `0x2eef88(out, a, b)` writes **b × a** — `vopmula ACC, b, a; vopmsub out, a, b` —
/// so its call is `cross(b, a)` here.)
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
/// `0x2eefd0`: the xy length.
pub fn len2(a: V3) -> f32 { (a[0] * a[0] + a[1] * a[1]).sqrt() }
/// `0x2ef138(l, out, v)`: v at length l (zero stays zero).
pub fn set_len(v: V3, l: f32) -> V3 {
    let n = len(v);
    if n <= 0.0 { [0.0; 3] } else { scale(v, l / n) }
}
/// `0x2ef188`: v at xy length l, z kept.
pub fn set_len2(v: V3, l: f32) -> V3 {
    let n = len2(v);
    if n <= 0.0 { [0.0, 0.0, v[2]] } else { [v[0] * l / n, v[1] * l / n, v[2]] }
}
pub fn unit(v: V3) -> V3 { set_len(v, 1.0) }
pub fn dist(a: V3, b: V3) -> f32 { len(sub(a, b)) }
/// `0x2ef050`: xy distance.
pub fn dist2(a: V3, b: V3) -> f32 { len2(sub(a, b)) }
/// `0x2ef510(x, y)`: `atan2(y, x)` (the VU0 polynomial in the game; libm here).
pub fn atan2(x: f32, y: f32) -> f32 { y.atan2(x) }
/// `0x2d4248(n)`: the slope of a raw normal, `atan2(|n.xy|, n.z)` (0 = flat).
pub fn slope_of(n: V3) -> f32 { len2(n).atan2(n[2]) }
/// The rotation rows of Euler angles (R = Rz·Ry·Rx), row i = image of axis i (`0x2ef6d8` + `0x2ef960`).
pub fn euler_rows(rot: V3) -> [V3; 3] {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();
    [
        [cz * cy, sz * cy, -sy],
        [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx],
        [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx],
    ]
}

/// L04 `0x456ca8` (the level library's, on levels 4, 6, 9, 10, 12, 13, 14, 16, 17; L10 `0x42d9b8`): the smooth step
/// `x²(3 − 2x)`.
pub fn smooth_step(x: f32) -> f32 { x * x * (x * -2.0 + 3.0) }

/// `0x2ef318(out, v, rows)`: `v` through the rows (`v.x·r0 + v.y·r1 + v.z·r2`: the rows as columns).
pub fn through(r: &[V3; 3], v: V3) -> V3 { std::array::from_fn(|k| v[0] * r[0][k] + v[1] * r[1][k] + v[2] * r[2][k]) }

// ------------------------------------------------------------------------------------------------
// The helpers the states call.

/// The slope above which the probe does not count the floor as ground (`0x2b4a08`: 50°).
pub const SLOPE_MAX: f32 = 0.872_664_7;

impl Hero {
    /// `0x2b3af8(scale, mode)`: the stick (`0x18bdd0`) as the target yaw `0x189fc0` (camera yaw + stick angle) and the
    /// target speed factor `0x189fd0 = scale·|stick|`; no stick: the yaw itself, factor 0. Mode 1 drops an axis under
    /// 0.12 when the other is over 0.7 (the quick-select / strafe readers). The stick sector and the strafe flag
    /// (`0x18b276/7`, strafing `0x18b274`) are not ported.
    pub fn stick_target(&mut self, env: &Env, scale: f32, mode: i32) { self.stick_target_in(&env.cam_rows, env.cam_yaw, env.mirror, scale, mode) }

    /// [`Hero::stick_target`] through the camera's rows and yaw given (the objects that call `0x2b3af8` from the moby
    /// loop: crate::moby::classes::level26::crank).
    pub fn stick_target_in(&mut self, cam_rows: &[V3; 3], cam_yaw: f32, mirror: bool, scale: f32, mode: i32) {
        let [mut x, mut y] = self.stick;
        if mode == 1 {
            if 0.7 < y.abs() && x.abs() < 0.12 { x = 0.0; }
            if 0.7 < x.abs() && y.abs() < 0.12 { y = 0.0; }
        }
        let l = (x * x + y * y).sqrt();
        if 1.0 < l { (x, y) = (x / l, y / l); }
        if x == 0.0 && y == 0.0 {
            self.target_speed = 0.0;
            // In a frame: `0x2d3630`, the facing's yaw off the slope.
            self.target_yaw = if self.gravity.mode == 0 { self.rot[2] } else { self.frame_yaw() };
            self.stick_dir = self.rows[0];
            return;
        }
        // Strafing: the stick's sector (`0x18b277`: 0 left, 1 right, 2 ahead, 3 back within 45°; `0x18b276`: back
        // past 0.15).
        if self.strafe != 0 {
            let a = atan2(x, y);
            let q = PI / 4.0;
            self.stick_sector = if rot_dist(a, PI / 2.0) < q { 3 } else if rot_dist(a, 0.0) < q { 1 } else if rot_dist(a, PI) < q { 0 } else { 2 };
            self.strafe_back = self.stick_sector == 3 && 0.15 < self.stick_mag;
        }
        self.target_yaw = add_rot(atan2(-y, -x), cam_yaw);
        let (sx, sy) = (if mirror { x } else { -x }, -y);
        // `0x2ef318(out, (−y, −x), camera)`: the stick turned into the world through the camera's rows.
        let r = cam_rows;
        self.stick_dir = [sy * r[0][0] + sx * r[1][0], sy * r[0][1] + sx * r[1][1], sy * r[0][2] + sx * r[1][2]];
        self.target_speed = scale * (x * x + y * y).sqrt();
    }

    /// `0x2b36a8`: the strafe's turn. The stick's yaw and direction are kept (`0x18b278` / `0x18b260`); the speed flips
    /// a quarter back when the stick swings from right to left within 5 ticks (and ramps back in from left to right);
    /// the facing springs to the camera's yaw (0.037, 0.25, 0.2036) on its own yaw velocity `0x18b27c`.
    pub fn strafe_turn(&mut self, env: &Env) {
        self.strafe_yaw = self.target_yaw;
        self.strafe_dir = self.stick_dir;
        if 0 < self.strafe_flip[0] { self.strafe_flip[0] -= 1; }
        if 0 < self.strafe_flip[1] { self.strafe_flip[1] -= 1; }
        let mut k = 1.0;
        if self.mode == 0 {
            if self.stick_sector == 0 {
                self.strafe_flip[1] = 5;
                if self.strafe_flip[0] != 0 { k = -0.25; }
            } else if self.stick_sector == 1 {
                self.strafe_flip[0] = 5;
                if self.strafe_flip[1] != 0 { k = (4.0 - self.strafe_flip[1] as f32) * 0.25; }
            }
        }
        self.speed *= k;
        self.target_yaw = env.cam_yaw;
        self.stick_dir = env.cam_rows[0];
        self.yaw_vel = self.strafe_yaw_vel;
        self.turn_to(0.036_999_997, 0.25, 0.203_622_93, 0);
        self.strafe_yaw_vel = self.yaw_vel;
        self.yaw_vel = 0.0;
        self.yaw_residual = 0.0;
    }

    /// `0x2b43e0(dir)`: the velocity = `dir` · speed.
    pub fn vel_along(&mut self, dir: V3) { self.vel = scale(dir, self.speed); }

    /// `0x2b4410`: on the ground (under 0.15 up) moving up against a wall steeper than 50°: the velocity's part into
    /// it taken away, and 0.03 down.
    pub fn edge_slide(&mut self) {
        // Its frame branch is not ported.
        if self.gravity.mode != 0 { return; }
        if self.air_ticks == 0 || 0.15 <= self.height || self.disp[2] <= 0.0 || self.cap_hit == 0 || self.contact_normal[2] <= 0.0 { return; }
        if slope_of(self.contact_normal) < 0.872_664_7 { return; }
        let mut n = [self.contact_normal[0], self.contact_normal[1], 0.0];
        n = unit(n);
        if 0.0 < -self.vel[0] * n[0] - self.vel[1] * n[1] {
            let f = -(self.vel[0] * n[0] + self.vel[1] * n[1]);
            self.vel = add(self.vel, scale(n, f));
            self.vel[2] -= 0.03;
        }
    }

    /// `0x2b3370(a)`: strafing (L2 / R2 held) and the facing at least `a` from the camera's yaw.
    pub fn strafe_turned(&self, env: &Env, a: f32) -> bool {
        env.pad.held & (crate::pad::button::L2 | crate::pad::button::R2) != 0 && a <= rot_dist(self.rot[2], env.cam_yaw)
    }

    /// `0x2b3e18`: [`Hero::stick_target`] (1, 0), then target speed = run speed `0x1a7dc0` (5.95) · stick magnitude
    /// `0x18c2d8` / 60 (the wading walk 0x70: × 0.8, at least 2.5 / 60).
    pub fn run_target(&mut self, env: &Env) {
        self.stick_target(env, 1.0, 0);
        if 0.0 < self.target_speed { self.target_speed = RUN_SPEED * self.stick_mag * DT; }
        if self.state == 0x70 {
            self.target_speed *= 0.8;
            if self.target_speed < 2.5 * DT { self.target_speed = 2.5 * DT; }
        }
    }

    /// `0x2b4000(k, d, max, mode)`: the yaw `0x189eb8` springs toward the target yaw (velocity `0x189fc4`); the
    /// remaining difference goes to `0x189fc8`. In a frame: `0x2b3f48` ([`Hero::frame_turn`]).
    pub fn turn_to(&mut self, k: f32, d: f32, max: f32, mode: i32) {
        if self.gravity.mode != 0 { return self.frame_turn(k, d, max, mode); }
        let (mut a, mut v) = (self.rot[2], self.yaw_vel);
        self.yaw_residual = turn_spring(self.target_yaw, k, d, max, &mut a, &mut v, mode);
        self.rot[2] = a;
        self.yaw_vel = v;
    }

    /// `0x2b4070`: the run's turn rates from the stick magnitude (k 0.01..0.022, max 0.032..0.0931 rad/tick, d 0.18;
    /// the quick turn `0x18a22f`: 0.035 / 0.1949), then [`Hero::turn_to`]. In use (`0x18c0d8`, not quick-turning) the
    /// items 0x10, 0x1c..0x1e, 0x27, 0x2e turn slower: past 0.95 of the stick k 0.017, d 0.18, max 0.1454; else k
    /// 0.009·m, d 0.15, max 0.0785·m.
    ///
    /// The original's d outside the weapon case is 0.27 (`0x3e8a3d71` in f23); the port keeps 0.18 here until the
    /// hero's feel pass takes it up (normal play is left as it was).
    pub fn run_turn(&mut self) {
        let m = self.stick_mag;
        let (mut k, mut max) = if m == 1.0 { (0.022, 0.093_084_25) } else { ((m * 0.02).clamp(0.01, 0.022), (m * 0.063_995_41).clamp(0.031_997_707, 0.093_084_25)) };
        let mut d = 0.18;
        if self.quick_turn != 0 { (k, max) = (0.035, 0.194_895_13); }
        let item = if self.items.ready == 2 { self.items.item } else { -1 };
        if matches!(item, 0x10 | 0x1c | 0x1d | 0x1e | 0x27 | 0x2e) && self.items.using && self.quick_turn == 0 {
            (k, d, max) = if 0.95 < m { (0.017, 0.18, 0.145_444_12) } else { (m * 0.009, 0.15, m * 0.078_539_83) };
        }
        self.turn_to(k, d, max, 0);
    }

    /// `0x2b42c0(acc, dec)`: the speed `0x189fd4` approaches the target `0x189fd0`, by `acc` when below it, else by
    /// `dec`.
    pub fn speed_step(&mut self, acc: f32, dec: f32) {
        let step = if self.speed < self.target_speed { acc } else { dec };
        approach(self.target_speed, step, &mut self.speed);
    }

    /// `0x2b4310(yaw)`: velocity xy = speed along `yaw` (a yaw > π: the hero's own), z = 0 (`0x325100(speed, yaw, 0)`).
    /// In a frame the yaw is not read: the speed along his forward row (`0x189e20`).
    pub fn set_planar_vel(&mut self, yaw: f32) {
        if self.gravity.mode != 0 {
            self.vel = scale(self.rows[0], self.speed);
            return;
        }
        let yaw = if PI < yaw { self.rot[2] } else { yaw };
        let (s, c) = yaw.sin_cos();
        self.vel = [self.speed * c, self.speed * s, 0.0];
    }

    /// `0x2b4560(always_forward)`: two lines (flags 2) from 0.37 and 0.111 up the body, 0.5 / 0.7 ahead along the
    /// facing (or the velocity's xy when it is longer than 0.01 and `always_forward` is 0); a hit steeper than 50°
    /// (or surface 8 / 0xc) takes the velocity's component into the wall away. Group 0x11/0x12: from the feet, 0.7
    /// ahead. Only when the velocity's xy is at least 0.1 / 60.
    pub fn wall_check(&mut self, env: &Env, always_forward: bool) {
        if self.gravity.mode != 0 { return self.frame_wall_check(env, always_forward); }
        if len2(self.vel) < 0.1 * DT { return; }
        let (h, ahead) = if matches!(self.group, 0x11 | 0x12) { (0.0, 0.7) } else { (0.37, 0.5) };
        let a = add(self.pos, [0.0, 0.0, h]);
        let a2 = add(self.pos, [0.0, 0.0, h * 0.3]);
        let fwd = if always_forward || len2(self.vel) < 0.01 {
            scale(self.rows[0], ahead)
        } else {
            let v = [self.vel[0], self.vel[1], 0.0];
            scale(set_len(v, 1.0), ahead)
        };
        let fwd2 = if always_forward || len2(self.vel) < 0.01 { scale(self.rows[0], ahead * 1.4) } else { scale(fwd, 1.4) };
        let low = env.line(a2, add(a2, fwd2), 2);
        let low_surface = low.map(|o| o.surface_id());
        let high = env.line(a, add(a, fwd), 2);
        let slope = high.map_or(0.0, |o| slope_of(o.normal));
        let hit = if SLOPE_MAX <= slope { high } else if matches!(low_surface, Some(8) | Some(0xc)) { low } else { None };
        if let Some(o) = hit {
            self.wall_moby = o.moby;
            let mut n = o.normal;
            n[2] = 0.0;
            let n = unit(n);
            let f = dot(n, self.vel);
            if f < 0.0 { self.vel = add(self.vel, scale(n, -f)); }
        }
    }

    /// `0x2b5600(k, min)`: the drag displacement `0x18a880` = `0x325100`(drag speed, drag yaw, drag pitch) · k, cut
    /// by `min` (zero below it). The drag source (`0x18a890..98`) is set by sliding floors, not ported: zero.
    pub fn drag(&mut self, k: f32, min: f32) {
        let v = scale(self.drag_src, k);
        let l = len(v);
        self.drag = if l <= min { [0.0; 3] } else { set_len(v, l - min) };
    }

    /// `0x2b95e0(dec)`: the carried momentum `0x189f80` shrinks by `dec` (xy) and is added to the velocity; below
    /// 0.001 it is cleared.
    pub fn momentum_decay(&mut self, dec: f32) {
        let l = len2(self.momentum);
        if 0.001 < l {
            self.momentum = set_len2([self.momentum[0], self.momentum[1], 0.0], (l - dec).max(0.0));
            self.vel = add(self.vel, self.momentum);
        } else {
            self.momentum = [0.0; 3];
        }
    }

    /// `0x2ba008(k, min)`: on the ground with a small stick (≤ 0.5), the velocity·k (at least `min` long) projected
    /// ahead; a line (flags 4) down from 0.3 above that point to 0.35 below it (Clank: 0.7) that finds no floor
    /// flatter than 50° brakes the move (`0x2b6220`: the velocity's xy taken away).
    pub fn edge_brake(&mut self, env: &Env, k: f32, min: f32) {
        if self.gravity.mode != 0 { return self.frame_edge_brake(env, k, min); }
        let l = len2(self.vel);
        if l == 0.0 || !(self.stick_mag <= 0.5 || self.group == 6) || self.air_ticks != 0 { return; }
        let k = if self.state == 0x1f { 2.0 } else { k };
        let mut d = scale(self.vel, k);
        // `0x2d3f78(0)` then `0x2d3b38(min)`: shorter than `min`, the facing · min instead.
        if 0.0 < min && len2(d) < min { d = self.along_facing([0.0, 0.0, d[2]], min); }
        d[2] = 0.0;
        let p = add(d, self.pos);
        let a = add(p, [0.0, 0.0, 0.3]);
        let b = add(p, [0.0, 0.0, -0.35]);
        let floor = env.line(a, b, 4).is_some_and(|o| slope_of(o.normal) <= SLOPE_MAX);
        if !floor { self.vel = [0.0, 0.0, self.vel[2]]; }
    }

    /// `0x2d3b38(k, out, v)`: v + the facing (Ratchet's moby yaw) · k; in a frame his moby's forward row · k.
    pub fn along_facing(&self, v: V3, k: f32) -> V3 {
        if self.gravity.mode != 0 { return add(v, scale(self.gravity.moby_rows[0], k)); }
        let (s, c) = self.rot[2].sin_cos();
        [v[0] + c * k, v[1] + s * k, v[2]]
    }

    /// `0x2d3860(g, vel, vel)`: mode 0 `vel.z −= g`; in a frame [`Hero::frame_gravity`].
    pub fn gravity(&mut self, g: f32) {
        if self.gravity.mode != 0 { return self.frame_gravity(self.vel, g); }
        self.vel[2] -= g;
    }

    /// `0x2d3860(g, vel, src)`: mode 0 `vel.z = src.z − g`; in a frame [`Hero::frame_gravity`].
    pub fn gravity_from(&mut self, src: V3, g: f32) {
        if self.gravity.mode != 0 { return self.frame_gravity(src, g); }
        self.vel[2] = src[2] - g;
    }

    /// `0x2b3400`: the capsule targets (top 0.8, bottom 0.7, radius 0.45; fall 6: bottom 0.5; crouch 4: top 0.35;
    /// groups 0x11/0x12: 0; Clank's body: crate::hero::body::CLANK_CAPSULE; Giant Clank's (L22 `0x2b7c70`):
    /// crate::hero::giant::CAPSULE) and their ease (top / bottom by 0.02, the
    /// radius spring 0.02 / 0.3 / 1/15).
    pub fn size_capsule(&mut self) {
        (self.cap_top_target, self.cap_bottom_target, self.cap_radius_target) = match self.mode {
            1 => super::body::CLANK_CAPSULE,
            2 => super::giant::CAPSULE,
            _ => (0.8, 0.7, 0.45),
        };
        if self.group == 4 {
            if self.jump.takeoff < self.timer && self.jump.descending == 0 { self.cap_bottom_target = self.jump.bottom; }
        } else if self.state == 6 {
            self.cap_bottom_target = 0.5;
        } else if self.state == 4 {
            self.cap_top_target = 0.35;
        } else if matches!(self.group, 0x11 | 0x12) {
            self.cap_bottom_target = 0.0;
            self.cap_top_target = 0.0;
        } else if self.state == 0x7c {
            self.cap_radius_target = 0.8;
        }
        let ease = self.cap_hit == 0 || self.prev_group == 0x12 || self.group == 0x11 || self.cap_radius * 0.5 < dist2(self.contact_point, self.pos);
        if ease {
            approach(self.cap_top_target, 0.02, &mut self.cap_top);
            approach(self.cap_bottom_target, 0.02, &mut self.cap_bottom);
            let (mut r, mut v) = (self.cap_radius, self.cap_radius_vel);
            spring(self.cap_radius_target, 0.02, 0.3, 1.0 / 15.0, &mut r, &mut v);
            (self.cap_radius, self.cap_radius_vel) = (r, v);
        }
    }

    /// `0x2b56f8(try)`: up to 8 capsule passes from the feet + bottom offset (flags 0x24: surface 0 passed through),
    /// each moving the position to the kernel's pushed centre; then the hero-only groups. `false` when the total
    /// push exceeds 1.5·r.
    fn capsule_try(&mut self, env: &Env) -> bool {
        if self.gravity.mode != 0 { return self.frame_capsule_try(env); }
        let old = self.pos;
        let off = if self.group == 0x11 { 0.0 } else { self.cap_bottom };
        self.pos[2] += off;
        let r = self.cap_radius;
        for _ in 0..8 {
            let h = (self.cap_top - self.cap_bottom).max(0.05);
            let mut o = env.capsule(self.pos, h, r, QueryFlags::exclude_surface(0) | QueryFlags::MOBY_SUBMASK);
            if let Some(g) = coll_sphere_hero_groups(env.coll, self.pos, r) { o = Some(g); }
            let Some(o) = o else { break };
            self.push_moby = o.moby;
            if let Some(pc) = o.pushed_centre { self.pos = pc; }
            self.contact_normal = o.normal;
            self.contact_point = o.point;
            self.cap_hit = 1;
        }
        self.pos[2] -= off;
        len(sub(self.pos, old)) <= r * 1.5
    }

    /// `0x2b5b90`: [`Hero::capsule_try`], rolling back through the position history (16 tries) when it is rejected.
    pub fn capsule_resolve(&mut self, env: &Env) {
        for _ in 0..16 {
            if self.capsule_try(env) { return; }
            if 2 <= self.pos_hist_count {
                self.pos_hist_count -= 1;
                self.pos_hist_idx = (self.pos_hist_idx + 31) & 31;
            }
            self.pos = self.pos_hist[self.pos_hist_idx];
        }
    }

    /// `0x2b4a08`: the ground probe. A line (flags 2) from 2.2 radii (walk group 2: 2.9) above the feet to 48 below
    /// finds the ground point `0x18a0f0`, its z `0x18a138`, the height above it `0x18a13c` (32 without; negative when
    /// the ground is above), the normal `0x18a0c0`, its yaw `0x18a14c` and slope `0x18a140`; under 0.02 with a slope ≤
    /// 50° the air ticks `0x18a16e` reset. The first hit's surface is the one under the feet (`0x18b2b0`); a water
    /// surface (0) sets the water's height `0x18a150` and the line goes on through it (flags 0x24; nothing below: no
    /// ground), a deep liquid (0xd) and quicksand (3) set theirs and the line goes on from just under them (flags 4), a
    /// pit (0xb) sets its height and is no ground, as the lava (1) is in the lava deaths 0x79 / 0x7a. The side probes for the model's tilt (`0x2b8f50`) are not ported.
    pub fn ground_probe(&mut self, env: &Env) {
        self.air_ticks = self.air_ticks.saturating_add(1);
        self.f16c = self.f16c.saturating_add(1);
        self.slope = 0.0;
        self.ground_z = 0.0;
        self.ground_point = [0.0; 3];
        self.height = 32.0;
        self.ground_normal = [0.0, 0.0, 1.0];
        self.ground_moby = None;
        self.ground_class = -1;
        self.on_moby = false;
        if self.water.under != 0 { self.water.under += 1; }
        let up = self.cap_radius * if self.group == 2 { 2.9 } else { 2.2 };
        // `0x2b48b0(.., 1)`: with the sphere on, along the last tick's down `0x18a0e0`; else along his moby's up row
        // (frame mode 1; in mode 0 the port keeps world z, the upright row).
        let framed = self.gravity.mode != 0;
        let (mut a, b) = if framed && self.gravity.on {
            let d = self.gravity.down;
            (add(self.pos, set_len(d, -up)), add(self.pos, set_len(d, 48.0)))
        } else if framed {
            let u = self.gravity.moby_rows[2];
            (add(self.pos, set_len(u, up)), add(self.pos, set_len(u, -48.0)))
        } else {
            (add(self.pos, [0.0, 0.0, up]), add(self.pos, [0.0, 0.0, -48.0]))
        };
        // The probe can extend outside the collision grid even above a legal floor.
        let line = |a, b, flags| crate::collision::clip_line_to_world(a, b).and_then(|(a, b)| env.line(a, b, flags));
        let mut hit = line(a, b, 2);
        if let Some(o) = hit {
            // `0x2e2410`: the footstep class of the hit (on a moby 0; on level 7's 1).
            self.footstep = if o.moby.is_some() { u8::from(env.level == 7) } else { o.sound_class() as u8 };
            self.surface = o.surface_id();
            match self.surface {
                0 => {
                    // `0x31d7a0`: the liquid grid's rippled height there, else the water plane's, else the face's.
                    self.surf.water_z = env.liquid.and_then(|g| g.surface(o.point)).unwrap_or(o.point[2]);
                    if self.pos[2] < self.surf.water_z && self.water.under < 1 { self.water.under = 1; }
                    hit = line(a, b, 0x24);
                    if let Some(o) = &hit { self.footstep = o.sound_class() as u8; }
                }
                0xd => {
                    self.surf.water_z = o.point[2];
                    a[2] = o.point[2] - 0.01;
                    hit = line(a, b, 4);
                }
                3 => {
                    self.surf.sand_z = o.point[2];
                    a[2] = o.point[2] - 0.01;
                    hit = line(a, b, 4);
                }
                // A pit (a death liquid: Tabora's lava streams, the falls of levels 13, 14 and 16) is no ground: Ratchet
                // sinks into it until the surface step's 0x78 / 0x74 takes him (crate::hero::surface).
                0xb => {
                    self.surf.sand_z = o.point[2];
                    hit = None;
                }
                // The lava under its deaths 0x79 / 0x7a is no ground either (he sinks into it).
                1 if matches!(self.state, 0x79 | 0x7a) => hit = None,
                _ => {}
            }
        }
        if let Some(o) = hit {
            if 0 <= o.kind {
                self.ground_moby = o.moby;
                self.ground_yaw = atan2(o.normal[0], o.normal[1]);
                self.ground_class = o.moby.and_then(|m| env.actor_class(m)).unwrap_or(-1);
                self.on_moby = o.moby.is_some();
                self.ground_point = o.point;
                // With the sphere on (`0x1a8ff0`) the ground's height is its distance from the centre (`0x326820`).
                self.ground_z = if self.gravity.on { self.gravity.height(o.point) } else { o.point[2] };
                self.height = dist(self.pos, self.ground_point);
                self.ground_normal = unit(o.normal);
                self.slope = if framed { self.frame_slope(o.normal) } else { slope_of(o.normal) };
                if 0.0 < dot(sub(self.ground_point, self.pos), self.ground_normal) { self.height = -self.height; }
                if self.height < 0.02 {
                    self.f16c = 0;
                    if self.slope <= SLOPE_MAX || framed { self.air_ticks = 0; }
                }
            }
        }
        if self.surf.water_z < self.pos[2] { self.water.under = 0; }
        if self.air_ticks == 0 {
            self.grounded_ticks += 1;
            self.last_ground_point = self.ground_point;
        } else {
            self.grounded_ticks = 0;
        }
        // `0x18a0e0`: the gravity — toward the frame's centre in mode 2, the walkways' down in mode 1.
        self.gravity.down = match self.gravity.mode {
            0 => [0.0, 0.0, -1.0],
            1 => self.walkway_down(),
            _ => self.gravity.down_at(self.pos),
        };
        self.foot_probe(env);
    }

    /// `0x2b5358` (gravity mode 0): grounded and below the ground z: snap to it when within |vel.z| + 0.01 (and the
    /// capsule is clear of the contact), else undo a downward step and spring up (0.05, 0.17, 1/12).
    pub fn step_snap(&mut self) {
        if self.gravity.mode != 0 { return self.frame_step_snap(); }
        if self.air_ticks != 0 || self.ground_z <= self.pos[2] {
            self.snap_vel = 0.0;
            return;
        }
        let depth = (self.pos[2] - self.ground_z).abs();
        if depth < self.vel[2].abs() + 0.01 {
            if self.cap_hit == 0 || self.cap_radius * 0.5 < dist2(self.contact_point, self.pos) {
                self.pos[2] = self.ground_z;
                return;
            }
        } else if self.eff_v[2] < 0.0 {
            self.pos[2] -= self.eff_v[2];
            if self.ground_z < self.pos[2] { self.pos[2] = self.ground_z; }
        }
        let (mut z, mut v) = (self.pos[2], self.snap_vel);
        spring(self.ground_z, 0.05, 0.17, 1.0 / 12.0, &mut z, &mut v);
        self.pos[2] = z;
        self.snap_vel = v;
    }

    /// `eff = vel·max(0, unit(disp)·vel)/|vel|`: the velocity cut to what the displacement allowed.
    fn project(disp: V3, vel: V3) -> V3 {
        let f = dot(unit(disp), vel).max(0.0);
        set_len(vel, f)
    }

    /// `0x2b5c68`: clamp the velocity to r − 0.02 (3-D; the jump-attack / slide states 0x14, 0x5b, 0x58, 0x81: xy and
    /// not below the ground; group 0xf: xy), integrate velocity and drag, the capsule, the ground probe, the snap; the
    /// effective velocity `0x189f40` (vertical `0x189f50`, horizontal `0x189f60`), its lengths `0x189f90/94`, the
    /// forward speed `0x189f98`, the slope ratio `0x189f9c` (±0.5) and the displacement `0x189f30`, capped at 52 / 60.
    /// First `0x2d44e0`'s air half ([`Hero::platform_air`]).
    pub fn move_collide(&mut self, env: &Env) {
        self.platform_air();
        let old = self.pos;
        let lim = self.cap_radius - 0.02;
        if matches!(self.state, 0x14 | 0x5b | 0x58 | 0x81) && self.gravity.mode != 0 {
            if lim < self.flat_len(self.vel) { self.vel = self.with_flat_len(self.vel, lim); }
            if self.local_z(self.vel) < -self.height { self.vel = self.with_local_z(self.vel, (-self.height - 0.02).min(0.0)); }
        } else if matches!(self.state, 0x14 | 0x5b | 0x58 | 0x81) {
            if lim < len2(self.vel) { self.vel = set_len2(self.vel, lim); }
            if self.vel[2] < -self.height { self.vel[2] = (-self.height - 0.02).min(0.0); }
        } else if self.group == 0xf {
            if lim < len2(self.vel) { self.vel = set_len2(self.vel, lim); }
        } else if !matches!(self.group, 0xd | 0xe) && self.state != 0x44 && lim < len(self.vel) {
            self.vel = set_len(self.vel, lim);
        }
        self.pos = add(add(self.pos, self.vel), self.drag);
        self.drag = [0.0; 3];
        self.push_moby = None;
        self.cap_hit = 0;
        // `0x189f20`: an object's push (the chutes) moves after the resolve of the own move is skipped.
        let pushed = 0.0001 < len(self.push);
        if !pushed {
            self.capsule_resolve(env);
            self.ground_probe(env);
            self.disp = sub(self.pos, old);
            self.step_snap();
        } else {
            self.ground_probe(env);
        }
        let d = sub(self.pos, old);
        self.eff = Self::project(d, self.vel);
        if self.gravity.mode != 0 {
            // `0x2d3f78(0)` / `0x2d3d00` / `0x2d3df8` / `0x2b5698`: the parts along his up and across the gravity.
            self.eff_v = Self::project(self.with_flat_len(d, 0.0), self.with_flat_len(self.vel, 0.0));
            self.eff_h = Self::project(self.flat(d), self.flat(self.vel));
            self.eff_len = len(self.eff);
            self.eff_len_xy = self.flat_len(self.eff);
            self.fwd_speed = dot(self.eff, self.gravity.moby_rows[0]).max(0.0);
        } else {
            self.eff_v = Self::project([0.0, 0.0, d[2]], [0.0, 0.0, self.vel[2]]);
            self.eff_h = Self::project([d[0], d[1], 0.0], [self.vel[0], self.vel[1], 0.0]);
            self.eff_len = len(self.eff);
            self.eff_len_xy = len2(self.eff);
            let (s, c) = self.rot[2].sin_cos();
            self.fwd_speed = (self.eff[0] * c + self.eff[1] * s).max(0.0);
        }
        self.gravity.push_step = 0.0;
        if pushed {
            // `0x189f70`: the push's step as resolved joins the carry (the slide's exit keeps it as momentum).
            let before = self.pos;
            self.pos = add(self.pos, self.push);
            self.push = [0.0; 3];
            self.capsule_resolve(env);
            self.ground_probe(env);
            self.disp = sub(self.pos, old);
            self.step_snap();
            self.carry = add(self.carry, sub(self.pos, before));
            self.gravity.push_step = len(sub(self.pos, before));
        }
        // The displacement once more after the push's snap (the slide's fall reads it).
        self.disp = sub(self.pos, old);
        self.slope_ratio = if 0.004 < self.eff_len_xy { (self.disp[2] / self.eff_len_xy).clamp(-0.5, 0.5) } else { 0.0 };
        let cap = 52.0 * DT;
        if cap < self.eff_len {
            self.disp = scale(self.disp, cap / self.eff_len);
            self.eff_len = cap;
        }
    }
}

/// The mover Ratchet last rode (`0x18a1c0`), its last step under him (`0x18a1b0`) and its platform block's flags
/// (`+0x3c`: 2 followed exactly even in the air, 0x10 its step fades fast).
#[derive(Clone, Copy, Debug)]
pub struct Plat {
    pub moby: usize,
    pub step: V3,
    pub flags: u32,
}

impl Hero {
    /// `0x2d44e0` before the move: on the ground off a mover, none is kept (on another than the kept one, none until it
    /// carries him); in the air, not climbing (0x1b) or on a ledge of a mover, the kept mover's last step joins the push
    /// `0x189f20`, its height by 1/144 a tick in the air less, its xy length by 2/3600 (0x10: 20/3600) — a flag-2 mover
    /// keeps carrying him instead (crate::moby::carry_hero).
    fn platform_air(&mut self) {
        if self.air_ticks == 0 {
            if self.plat.is_some_and(|p| Some(p.moby) != self.ground_moby) { self.plat = None; }
            return;
        }
        if (self.state == 0x1b || self.group == 3) && self.ledge.moby.is_some() { return; }
        let Some(p) = self.plat else { return };
        if p.flags & 2 != 0 { return; }
        let t = self.air_ticks as f32;
        let k = if p.flags & 0x10 != 0 { 20.0 } else { 2.0 };
        let mut z = p.step[2];
        approach(0.0, t * 0.006_944_444_5, &mut z);
        let mut l = len2(p.step);
        approach(0.0, k * 0.000_277_777_78 * t, &mut l);
        let mut s = set_len2(p.step, l);
        s[2] = z;
        self.push = add(self.push, s);
    }
}

/// `0x1a7dc0`: the run speed, units per second (L00 .lit).
pub const RUN_SPEED: f32 = 5.95;

#[cfg(test)]
mod tests {
    use super::*;
    use rc_formats::disc::level::LevelWad;

    #[test]
    fn ground_probe_clip_keeps_the_direction_of_a_tilted_ray() {
        use crate::collision::clip_line_to_world;
        assert_eq!(
            clip_line_to_world([-1.0, 1.0, 20.0], [3.0, 5.0, -20.0]),
            Some(([0.0, 2.0, 10.0], [1.0, 3.0, 0.0])),
        );
        assert!(clip_line_to_world([-1.0, 1.0, 20.0], [-1.0, 5.0, 1.0]).is_none());
    }

    #[test]
    fn ground_probe_finds_grelbin_floor_above_grid_bottom() {
        let path = rc_formats::test_data::root().join("G/LEVEL19.WAD");
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => panic!("read Grelbin: {e}"),
        };
        let coll = LevelWad::parse(&bytes).unwrap().chunk(1).unwrap().unwrap().collision;
        let mut hero = Hero::spawn([272.31973, 187.98674, 11.9], 0.0);
        let env = Env {
            coll: &coll, pad: &PadState::default(), cam_yaw: 0.0, cam_pos: [0.0; 3],
            cam_rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], mirror: false,
            scene: None, hero_moby: None, actors: &crate::moby::MobyWorld::default(),
            target_camera: [0.0; 3], target_cache: std::cell::OnceCell::new(), hit: None, death_z: Some(6.0),
            clank: false, pack: -1, boots: false, charge_boots: false, grind_boots: false,
            rails: &[], level: 19, arena_on: false, cheats: [0; crate::cheats::LEN], liquid: None,
        };
        let [x, y, z] = hero.pos;
        assert!(env.line([x, y, z + 1.0], [x, y, z - 48.0], 2).is_none());

        hero.ground_probe(&env);

        assert!(hero.grounded(), "ground probe reported height {}", hero.height);
        assert!((hero.ground_z - 11.890625).abs() < 0.001);
    }
}
