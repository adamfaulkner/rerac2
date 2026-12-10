//! Ratchet in Going Commando: the hero block (L00 `0x189e20..0x18c330`), the per-tick update `0x2a6dd0` and its
//! sub-steps. Organised like R&C1's port (`rerac:rc_game::hero`), because R&C2's hero code is R&C1's evolved: the same
//! driver, dispatchers and helpers, with R&C2's constants and additions (docs/plan/bringup.md §6.4).
//! Native `f32` (docs/plan/decisions.md "native-first"); the shared pad (`crate::pad`: R&C2's `0x3306b0` is R&C1's
//! `ProcessPadInput`), collision queries (`crate::collision`) and Ratchet's animation player
//! (`crate::hero::anim`: R&C2's SetAnim `0x2d2508` is R&C1's `0x247a90`).
//!
//! * [`registry`]: every state id of R&C2's machine (SetState `0x2c4560`'s cases), its movement group, owning
//!   module and whether the port has it. [`states`]: SetState and the two dispatchers, per-state physics
//!   `0x2ba8e0` and transitions `0x2cb650`.
//! * Ported groups: [`ground`] (idle 0, stop 3, crouch 4), [`walk`] (2), [`air`] (fall 6), [`jump`] (7, 9).
//! * [`physics`]: kernels, the helpers the states call and the move pipeline.
//!
//! The update (`0x2a6dd0`, mode 0, the parts ported): Ratchet's advance (`0x2d2888`), the input + physics + move
//! step `0x2b37e8` ([`Hero::input_physics_move`]), the transitions `0x2cb650`, the write-back.
//! The water / surface check `0x2aca80` is [`surface`], the swim [`water`]. Not ported yet: the gadget, weapon,
//! damage and HUD sub-steps of the update (`0x2ae140` … `0x2a97d8`).
//!
//! Field names are ours; each carries its L00 address.

pub mod air;
pub mod anim;
pub mod back;
pub mod body;
pub mod clank;
pub mod commands;
pub mod damage;
pub mod extras;
pub mod frame;
pub mod giant;
pub mod hypno;
pub mod grind;
pub mod ground;
pub mod items;
pub mod jump;
pub mod layers;
pub mod ledge;
pub mod melee;
pub mod misc;
pub mod pack;
pub mod physics;
pub mod posture;
pub mod quat;
pub mod registry;
pub mod script;
pub mod states;
pub mod surface;
pub mod swing;
pub mod vehicle;
pub mod walk;
pub mod wall;
pub mod water;

use physics::{euler_rows, Env, V3};
use crate::hero::anim::{AnimCtl, AnimView};
use crate::ps2v::Pf;

/// Ring size of the position / yaw histories (`0x18bbb0`, `0x18c15c`).
pub const HISTORY: usize = 32;

/// The jump block (`0x18a250..0x18a350`, the fields the on-foot jumps use).
#[derive(Clone, Copy, Debug, Default)]
pub struct JumpBlock {
    /// `0x18a2cc` (s16): takeoff tick (the windup before leaving the ground).
    pub takeoff: i32,
    /// `0x18a2be`: descending.
    pub descending: u8,
    /// `0x18a2bc`: landed (counts ticks since landing; 0 in the air).
    pub landed: u8,
    /// `0x18a2d8`: capsule bottom target after takeoff.
    pub bottom: f32,
    /// `0x18a2b0`: reference height (rises with the ground, never above the feet).
    pub ref_z: f32,
    /// `0x18a280`: position at takeoff.
    pub takeoff_pos: V3,
    /// `0x18a328` / `0x18a32c`: minimum / maximum height; `0x18a2c8`: the height aimed at.
    pub hmin: f32,
    pub hmax: f32,
    pub h: f32,
    /// `0x18a338` (s16): ticks over which the height ramps from min to max while ✕ is held.
    pub ramp: i32,
    /// `0x18a340`: gravity (u/tick²); `0x18a278`: gravity once descending (0: keep).
    pub g: f32,
    pub g_down: f32,
    /// `0x18a2c4`: air stick factor.
    pub air_speed: f32,
    /// `0x18a320` / `0x18a324`: windup accel / decel.
    pub acc: f32,
    pub dec: f32,
    /// `0x18a2ec` / `0x18a2f0`: anim frames (apex, landing); `0x18a2e8`: frame of the hold before touchdown.
    pub f_apex: f32,
    pub f_land: f32,
    pub f_hold: f32,
    /// `0x18a33a` (s16): ticks before the jump gives way to the fall 6; `0x18a34a` (s16).
    pub max_air: i32,
    pub f34a: i32,
    /// `0x18a330`: fall-over height.
    pub fallover_h: f32,
    /// `0x18a344` (s16): blocked ahead in the first 10 ticks.
    pub blocked: u8,
    /// `0x18a348` (s16): keep the ground speed as the air target.
    pub keep_speed: u8,
    /// `0x18a34c` / `0x18a34e` / `0x18a34f`: double jump allowed, …
    pub f34c: u8,
    pub f34e: u8,
    pub can_double: u8,
    /// `0x18a334`.
    pub f334: f32,
    /// `0x18a2b4`: the air turn rate cap (rad/tick; it keeps its value after the jump, the fall turns with it);
    /// `0x18a2c0`: the fall speed cap (u/tick).
    pub air_turn: f32,
    pub terminal: f32,
    /// The vertical speed the jump applied (`0x18a2d0` / `0x18a2d4`).
    pub applied: f32,
    pub pending: f32,
    /// `0x18a2ce` (s16): the landing ETA in ticks, as the descending animation timing last computed it.
    pub land_eta: i16,
    /// `0x18a2bf`: no double jump from this jump (set by the flip 0xb and the scripted jumps).
    pub no_double: u8,
    /// `0x18a346` (s16): the ticks before the glide may start.
    pub f346: i32,
    /// The flip 0xb: `0x18a2f4` its direction (`0x2c3cf8`: 0 left, 1 right, 2 forward, 3 back), `0x18a2e4` the yaw 10
    /// ticks before, `0x18a2a0` the forward row, `0x18a2e0` / `0x18a290` the stick's target yaw and direction,
    /// `0x18a2f8` the ground speed carried (above 0.025), `0x18a2fc` the push along the stick.
    pub flip_dir: i32,
    pub flip_yaw: f32,
    pub flip_fwd: V3,
    pub flip_target_yaw: f32,
    pub flip_stick_dir: V3,
    pub flip_speed: f32,
    pub flip_push: f32,
    /// `0x18a34d`: the strafing flip (the stick's strafe yaw and direction instead, the push to stick · 1/12).
    pub flip_strafe: bool,
    /// `0x18a2dc`: the climb's forward push.
    pub climb_push: f32,
    /// The scripted vertical curve (`0x18a2bd` on): `0x18a264` the table (per row: a base / 3600 when not −999999,
    /// a step / 3600 added every tick, the row's ticks), from tick `0x18a250` to `0x18a254`; `0x18a268` / `0x18a26c`
    /// the row and its tick, `0x18a270` the vertical push; `0x18a258` / `0x18a25c` / `0x18a260` the animation's
    /// frames for the timing.
    pub curve: &'static [(f32, f32, i32)],
    pub curve_on: bool,
    pub curve_start: i32,
    pub curve_end: i32,
    pub curve_row: i32,
    pub curve_tick: i32,
    pub curve_v: f32,
    pub curve_frame: f32,
    pub curve_hold: f32,
    pub curve_last: i32,
    /// `0x18a274`: the Thruster-Pack jump's target speed.
    pub thrust: f32,
    /// The wall jump 0x11: `0x18a310` the direction off the wall and `0x18a31c` its yaw, `0x18a2b8`.
    pub wall_dir: V3,
    pub wall_yaw: f32,
    pub wall_speed: f32,
    /// `0x18a33c` / `0x18a33e` (the lava hop's).
    pub f33c: i16,
    pub f33e: i16,
}

/// The hero block. Addresses are L00 (the boot ELF's .bss: the same in every level).
#[derive(Clone, Debug)]
pub struct Hero {
    /// `0x189e20`: rotation rows (forward, left, up) from the Euler angles; copied to moby +0xc0.
    pub rows: [V3; 3],
    /// **`0x189ea0`: position (feet).**
    pub pos: V3,
    /// `0x189eb0`: Euler rotation; `[2]` (`0x189eb8`) = **yaw**.
    pub rot: V3,
    /// **`0x189f10`: velocity (u/tick).**
    pub vel: V3,
    /// `0x189f30`: displacement this tick (capped at 52 / 60).
    pub disp: V3,
    /// `0x189f40` / `0x189f50` / `0x189f60`: effective velocity, its vertical and horizontal parts.
    pub eff: V3,
    pub eff_v: V3,
    pub eff_h: V3,
    /// `0x189f80`: carried momentum.
    pub momentum: V3,
    /// `0x189f90` / `0x189f94` / `0x189f98` / `0x189f9c`: |eff|, |eff.xy|, forward speed, slope ratio.
    pub eff_len: f32,
    pub eff_len_xy: f32,
    pub fwd_speed: f32,
    pub slope_ratio: f32,
    /// `0x189fb0`: the stick's direction in the world.
    pub stick_dir: V3,
    /// `0x189fc0` / `0x189fc4` / `0x189fc8`: target yaw, yaw velocity, yaw residual.
    pub target_yaw: f32,
    pub yaw_vel: f32,
    pub yaw_residual: f32,
    /// `0x189fd0` / `0x189fd4`: target speed / speed (u/tick).
    pub target_speed: f32,
    pub speed: f32,
    /// **`0x189fd8`: state timer** (++ at the start of the post-move; 0 on every SetState); `0x189fdc` group timer.
    pub timer: i32,
    pub group_timer: i32,
    /// `0x189fe0` / `0x189fe4`: ticks since the substate / Ratchet's sequence changed (reset by the physics' end and
    /// SetState).
    pub substate_timer: i32,
    pub seq_timer: i32,
    /// **`0x18c2ec`: health** (0: only the death states can be set).
    pub hp: i32,
    /// `0x18a000` (s16): the landing lag (ticks; counted down by the post-move).
    pub land_lag: i16,
    /// `0x18c2cc`: the stop's deceleration.
    pub stop_decel: f32,
    /// `0x18a8a0` / `0x18a8a4`: the fall's gravity and its horizontal deceleration.
    pub fall_g: f32,
    pub fall_dec: f32,
    /// `0x18a230`: the run keeps its kept direction; `0x18a22e`: the walk's sequence change waits for the blend.
    pub run_keep: u8,
    pub walk_gate: u8,
    /// `0x18a15c` ≠ 0: the ground under the feet is a moby (never here: the probe is world-only).
    pub on_moby: bool,
    /// `0x18a070` / `0x18a074` / `0x18a084` (+ velocity `0x18a088`): capsule top, bottom offset, radius, and their
    /// targets `0x18a078` / `0x18a07c` / `0x18a080`.
    pub cap_top: f32,
    pub cap_bottom: f32,
    pub cap_radius: f32,
    pub cap_radius_vel: f32,
    pub cap_top_target: f32,
    pub cap_bottom_target: f32,
    pub cap_radius_target: f32,
    /// `0x18a0a7`: the capsule hit something this tick; `0x18a060` / `0x18a050`: contact point / normal (raw).
    pub cap_hit: u8,
    pub contact_point: V3,
    pub contact_normal: V3,
    /// `0x18a0f0` / `0x18a138` / `0x18a13c` / `0x18a0c0` / `0x18a140`: ground point, ground z, height above it,
    /// normal, slope; `0x18a100`: the last ground point.
    pub ground_point: V3,
    pub ground_z: f32,
    pub height: f32,
    pub ground_normal: V3,
    pub slope: f32,
    pub last_ground_point: V3,
    /// `0x18b2b0`: surface id under the feet.
    pub surface: i32,
    /// `0x18b2bd`: the ground's footstep class (`0x2e2410`, the hit's sound bits; 0 on a moby).
    pub footstep: u8,
    /// `0x18a160`: ticks on the ground; **`0x18a16e`: ticks in the air** (0 = grounded); `0x18a16c`.
    pub grounded_ticks: i32,
    pub air_ticks: i16,
    pub f16c: i16,
    /// `0x18a164`: the snap spring's velocity.
    pub snap_vel: f32,
    /// `0x18a880` / `0x18a890..`: the drag displacement and its source (sliding floors).
    pub drag: V3,
    pub drag_src: V3,
    /// `0x18bdd0`: the stick (d-pad below 0.25); `0x18c2d8` / `0x18c2dc`: its magnitude this / last tick.
    pub stick: [f32; 2],
    /// `0x138288` / `0x13828c`: the left stick as the pad read left it (no d-pad; the Hoverbomb's steering).
    pub pad_stick: [f32; 2],
    pub stick_mag: f32,
    pub stick_mag_prev: f32,
    /// `0x18a22c` / `0x18a22f`: the run keeps its last direction; quick turn.
    pub run_hold: u8,
    pub quick_turn: u8,
    /// `0x18a210` / `0x18a228`: the run's kept facing row and yaw.
    pub run_dir: V3,
    pub run_yaw: f32,
    /// `0x18aa40`: Ratchet's animation playback speed.
    pub anim_speed: f32,
    /// **`0x18c0b4` state**, `0x18c0b8` substate, **`0x18c0bc` movement group**; `0x18c0c0` / `0x18c0c4` the previous
    /// state / group, `0x18c0cc` / `0x18c0d0` the ones before; `0x18c0c8` the previous state's timer.
    pub state: i32,
    pub substate: i32,
    pub group: i32,
    pub prev_state: i32,
    pub prev_group: i32,
    pub prev2_state: i32,
    pub prev2_group: i32,
    pub prev_timer: i32,
    /// `0x18c2c0`: the camera's view of the state (0x50 in the jumps, 0 otherwise; the follow camera holds its smoothed
    /// height while 0x50).
    pub cam_mode: u8,
    /// `0x18c0d4`: the body (0 = Ratchet).
    pub mode: u8,
    /// `0x18c0d5`: the view lock — 1 set by the first-person camera once its blend in is over (crate::first_person;
    /// SetState clears a 1): Ratchet hidden with his items (the hand item drawn as the first-person weapon,
    /// crate::hero::items), facing the view in the look stance.
    pub view_lock: u8,
    pub jump: JumpBlock,
    /// `0x18bbb0` (32 × vec4) and `0x18c1e4` / `0x18c1e8`: position history, index, count; `0x18c15c` / `0x18c1dc` /
    /// `0x18c1e0`: yaw history.
    pub pos_hist: [V3; HISTORY],
    pub pos_hist_idx: usize,
    pub pos_hist_count: usize,
    pub yaw_hist: [f32; HISTORY],
    pub yaw_hist_idx: usize,
    pub yaw_hist_count: usize,
    /// The wrench (`0x18a9e0..`) and the item slots (`0x18b040..`).
    pub melee: melee::MeleeBlock,
    pub items: items::ItemBlock,
    /// The back slot (`0x18b130..`): Clank on the back, the pack, his head glow ([`back`]).
    pub back: back::BackSlot,
    /// `0x189f70` / `0x189f7c`: the platform carry of this tick (the movers' steps, `crate::moby::carry_hero`) and its
    /// turn; cleared before the moby loop.
    pub carry: V3,
    pub carry_yaw: f32,
    /// `0x18a1c0` / `0x18a1b0` / the block's `+0x3c`: the mover last ridden, its last step and its platform flags
    /// (crate::moby::carry_hero; off it in the air its step fades, [`physics`]'s move).
    pub plat: Option<physics::Plat>,
    /// The ledge block (`0x18a370..`) and the regrab cooldown `0x189ff0`.
    pub ledge: ledge::LedgeBlock,
    /// `0x18aa58`: Ratchet's animation frame as the last advance left it (the probes read it).
    pub anim_frame: f32,
    /// The damage block; the damage of the hit the intake took (the hurt's entry applies it); this tick's request
    /// to show the health (`0x30d9f8(n)`).
    pub damage: damage::DamageBlock,
    pub pending_damage: Option<i32>,
    pub show_health: Option<i32>,
    /// This tick's write of the underwater flag `0x1b9000` (crate::fog; the engine applies it to the game state).
    pub underwater_write: Option<bool>,
    /// The surface flags (`0x18b2b0..`, `0x2aca80`), the wall jump's wall (`0x2ac5f0`), the ahead probe's wall and
    /// edge (`0x2c3068`).
    pub surf: surface::SurfaceBlock,
    pub wall: wall::WallBlock,
    pub ahead: wall::AheadBlock,
    pub edge: wall::EdgeAhead,
    /// `0x1b1948`: the frame counter the probes space themselves by.
    pub frame: u32,
    /// `0x18a15c`: the moby under the feet and its o_class.
    pub ground_moby: Option<usize>,
    pub ground_class: i16,
    /// `0x18a090`: the moby the wall check last hit (cleared each tick); `0x18a08c`: the moby the last capsule push-out
    /// pass touched (cleared at the move). The TNT crates read them.
    pub wall_moby: Option<usize>,
    pub push_moby: Option<usize>,
    /// `$gp − 0x7318` / `$gp − 0x7314`: the bounce height and gravity (× 1/3600). Joba's arena sets the height.
    pub bounce: [f32; 2],
    /// `0x18a8b8`: the glide's vertical spring velocity; `0x18c2e8`: its sink factor override (0: none).
    pub glide_vz: f32,
    pub glide_sink: f32,
    /// `0x18b6e0`: the lava hops in a row.
    pub hot_hops: i32,
    /// `0x18a022`: the ticks stuck falling (crate::hero::air).
    /// `0x2a61c8(0x18b2bd, foot, sound, volume)` asked this tick besides the walk's footsteps: `(foot, sound, volume)`
    /// (the engine plays the sounds at `(volume << 10) / 0x1e`; crate::hero::posture::dust_pass leaves the
    /// footprints). `0x18c20c..`'s queue (`0x2b9d60` / `0x2b9db0`): the landing's right foot `land_late` ticks on.
    pub steps: Vec<(u8, bool, i32)>,
    pub land_late: i16,
    /// The tick's feet for the footprints (the engine's, with the walk's footsteps).
    pub prints: Vec<u8>,
    pub stuck: i16,
    /// `0x18a00e`: after a glide's landing the next jump's ✕ window is 1 tick (counted down); `0x18a220` / `0x18a224`:
    /// the ice slide's speed along the stick and the slope it last had.
    pub glide_lag: i16,
    pub ice_along: f32,
    pub ice_slope: f32,
    /// `0x18b274`: strafing (L2 / R2 held: 1; counted down when let go; never in the Thruster-Pack's boost); `0x18b278`
    /// / `0x18b260`: the strafe's kept yaw and facing.
    pub strafe: i16,
    pub strafe_yaw: f32,
    pub strafe_dir: V3,
    /// `0x18b277` / `0x18b276`: the stick's sector while strafing and "back"; `0x18b28c` / `0x18b28e`: the ticks since
    /// it was right / left; `0x18b27c`: the strafe turn's yaw velocity.
    pub stick_sector: u8,
    pub strafe_back: bool,
    pub strafe_flip: [i16; 2],
    pub strafe_yaw_vel: f32,
    /// `0x18a14c`: the ground normal's yaw (the mud slides down it).
    pub ground_yaw: f32,
    /// The slide 0x30's chute (`0x18a960..`, written by the chute moby `0x39f588`): its yaw, its bank, the ticks it
    /// holds Ratchet (`0x18a020`), the bank springs' velocities `0x18a974` / `0x18a978`.
    pub slide_yaw: f32,
    pub slide_bank: f32,
    pub slide_hold: i16,
    pub slide_vel: [f32; 2],
    /// `0x18a96c`: the chute's push speed.
    pub slide_speed: f32,
    /// `0x18a00c`: the stagger's ticks; `0x189ec0`: the tumble's pitch / roll velocities; `0x18aa10`: the bonk's yaw.
    pub stagger: i16,
    pub rot_vel: [f32; 2],
    pub bonk_yaw: f32,
    /// `0x189f20`: a push objects give (moved after the own move, then resolved).
    pub push: V3,
    /// The gravity frames (crate::gravity: the flag `0x1a8ff0`, the centre `0x189ed0`, his frame mode `0x18c0e3` and
    /// down `0x18a0e0`).
    pub gravity: crate::gravity::Gravity,
    pub swing: swing::SwingBlock,
    /// `0x18a026`: the Swingshot's rest after a swing.
    pub swing_cooldown: i16,
    pub gear: extras::GearBlock,
    pub grind: grind::GrindBlock,
    pub water: water::WaterBlock,
    /// `0x18c0dc`-like menu lock for △ (a script's).
    pub no_menu: u8,
    /// The random calls the hero's own code makes (`0x31ba38`: the fidgets).
    pub rng: crate::rng::Rng,
    /// A state an object asked for, the scripted walk's target, the fidgets' rests (`0x25bbe0` + 0x70·i) and the gap
    /// after one (`0x18a028`); `0x18c0dd`: the hero's updates off (0x31).
    pub state_req: Option<script::StateReq>,
    /// An object's `0x2c7c68(blend, seq, frame)` (L01): Ratchet's sequence, after any state asked for.
    pub anim_req: Option<(f32, u8, i32)>,
    pub walk_to: script::WalkTo,
    pub fidget_rest: [i32; 4],
    pub fidget_gap: i16,
    pub no_update: bool,
    /// Hits Ratchet's body deals this tick (the Thruster-Pack's ram), delivered by the item pass.
    pub hits_out: Vec<HeroHit>,
    /// His class sounds of this tick (`0x2b9c90(index, flags)`: `0x3605f0` on his moby), played by the engine.
    pub sounds: Vec<(i32, i32)>,
    /// The level sound table's defs past its split he asks this tick (`0x3607e8(index, flags, Ratchet)`, L02
    /// `0x367ff0`), on his moby (crate::audio::level_sounds), played by the engine.
    pub level_sounds: Vec<(i32, u8)>,
    /// His looping sounds (`0x18c24c + 4k`, 9 channels): `0x2b9cb8(k, Ratchet, index)` this tick keeps channel k
    /// playing (started looped, flags 4, when its slot no longer plays his sound), `loop_stops` the channels a state
    /// stops (`0x3602f0`), `loops_off` every channel stopped (`0x2a6708`: the movement group changed).
    pub loops: Vec<(usize, i32)>,
    pub loop_stops: Vec<usize>,
    pub loops_off: bool,
    /// His posture's joint records (`posture`).
    pub posture: posture::Posture,
    /// His pose layers (the holding layers, the face: [`layers`]).
    pub layers: layers::Layers,
    /// `0x189ef0`: the point the enemies aim at — the ground under him raised 0.5 while he is within 4 of it, else
    /// as it was (`0x2c3330`).
    pub aim_point: V3,
    /// States the port has not got, reported once each.
    pub unported_seen: Vec<i32>,
    /// The port's: his warps so far ([`Self::teleport`]). The warp `0x2bd368` ends a live Spiderbot
    /// (`0x3fb028(0, 0)`); the bot, which [`Self::teleport`] cannot reach, ends itself on a new one
    /// (crate::moby::classes::spiderbot).
    pub warps: u32,
    /// The body switch's block (`0x18aa34`, `0x18c2f0`, `0x18c312`, `0x18c31c`: [`body`]).
    pub body: body::BodyBlock,
    /// Giant Clank's block (`0x18b694`, `0x18a002`, `0x18aa1c`, the level's record `0x1b18a0`: [`giant`]).
    pub giant: giant::GiantBlock,
    /// The Hypnomatic's body's block (its time, Ratchet's place, the capture's flag: [`hypno`]).
    pub hypno: hypno::HypnoBlock,
    /// The vehicle block (`0x18b650..0x18b668`: [`vehicle`]).
    pub vehicle: vehicle::VehicleBlock,
}

/// A hit Ratchet's body deals (`0x2e14b0` + `0x31d4c8`): a sphere, the damage, the flags, the direction.
#[derive(Clone, Copy, Debug)]
pub struct HeroHit {
    pub centre: V3,
    pub r: f32,
    pub damage: f32,
    pub flags: u32,
    pub dir: V3,
    /// Centred between two of Ratchet's joints instead (the item pass reads them).
    pub joints: Option<[usize; 2]>,
}

impl Default for Hero {
    fn default() -> Self { Hero::new() }
}

impl Hero {
    pub fn new() -> Hero {
        Hero {
            rows: euler_rows([0.0; 3]), pos: [0.0; 3], rot: [0.0; 3], vel: [0.0; 3], disp: [0.0; 3], eff: [0.0; 3], eff_v: [0.0; 3],
            eff_h: [0.0; 3], momentum: [0.0; 3], eff_len: 0.0, eff_len_xy: 0.0, fwd_speed: 0.0, slope_ratio: 0.0,
            stick_dir: [1.0, 0.0, 0.0], target_yaw: 0.0, yaw_vel: 0.0, yaw_residual: 0.0, target_speed: 0.0, speed: 0.0,
            timer: 0, group_timer: 0, substate_timer: 0, seq_timer: 0, hp: 8, land_lag: 0, stop_decel: 0.0,
            fall_g: 0.006_111_111_5, fall_dec: 0.001_944_444_5, run_keep: 0, walk_gate: 0, on_moby: false, cap_top: 0.8, cap_bottom: 0.7, cap_radius: 0.45, cap_radius_vel: 0.0,
            cap_top_target: 0.8, cap_bottom_target: 0.7, cap_radius_target: 0.45, cap_hit: 0, contact_point: [0.0; 3],
            contact_normal: [0.0; 3], ground_point: [0.0; 3], ground_z: 0.0, height: 32.0, ground_normal: [0.0, 0.0, 1.0],
            slope: 0.0, last_ground_point: [0.0; 3], surface: -1, footstep: 0, grounded_ticks: 0, air_ticks: 0, f16c: 0, snap_vel: 0.0,
            drag: [0.0; 3], drag_src: [0.0; 3], stick: [0.0; 2], pad_stick: [0.0; 2], stick_mag: 0.0, stick_mag_prev: 0.0, run_hold: 0,
            quick_turn: 0, run_dir: [1.0, 0.0, 0.0], run_yaw: 0.0, anim_speed: 1.0, state: 0, substate: 0, group: 0,
            prev_state: 0, prev_group: 0, prev2_state: 0, prev2_group: 0, prev_timer: 0, cam_mode: 0, mode: 0, view_lock: 0, jump: JumpBlock { air_turn: 0.250_011_4, terminal: 0.833_333_3, ..JumpBlock::default() },
            pos_hist: [[0.0; 3]; HISTORY], pos_hist_idx: 0, pos_hist_count: 0, yaw_hist: [0.0; HISTORY], yaw_hist_idx: 0,
            yaw_hist_count: 0, melee: Default::default(), items: Default::default(), back: Default::default(), carry: [0.0; 3], carry_yaw: 0.0, plat: None, ledge: Default::default(), anim_frame: 0.0, damage: Default::default(), pending_damage: None, show_health: None, underwater_write: None,
            surf: Default::default(), wall: Default::default(), ahead: Default::default(), edge: Default::default(), frame: 0, ground_moby: None, ground_class: -1, wall_moby: None, push_moby: None,
            bounce: [37.0, 13.0], glide_vz: 0.0, glide_sink: 0.0, hot_hops: 0, steps: Vec::new(), land_late: 0, prints: Vec::new(), stuck: 0, glide_lag: 0, ice_along: 0.0, ice_slope: 0.0, strafe: 0, strafe_yaw: 0.0, strafe_dir: [1.0, 0.0, 0.0], stick_sector: 2, strafe_back: false, strafe_flip: [0; 2], strafe_yaw_vel: 0.0,
            ground_yaw: 0.0, slide_yaw: 0.0, slide_bank: 0.0, slide_hold: 0, slide_vel: [0.0; 2], slide_speed: 0.0, stagger: 0, rot_vel: [0.0; 2], bonk_yaw: 0.0, push: [0.0; 3], gravity: Default::default(), swing: Default::default(), swing_cooldown: 0, gear: Default::default(), grind: Default::default(), water: Default::default(), no_menu: 0, rng: Default::default(), state_req: None, anim_req: None, walk_to: Default::default(), fidget_rest: [0; 4], fidget_gap: 0, no_update: false, hits_out: Vec::new(), sounds: Vec::new(), level_sounds: Vec::new(), loops: Vec::new(), loop_stops: Vec::new(), loops_off: false, posture: Default::default(), layers: Default::default(), aim_point: [0.0; 3], unported_seen: Vec::new(), warps: 0,
            body: Default::default(),
            giant: Default::default(),
            hypno: Default::default(),
            vehicle: Default::default(),
        }
    }

    /// Placed at a spawn point (`pos`, yaw): idle, standing.
    pub fn spawn(pos: V3, yaw: f32) -> Hero {
        let mut h = Hero::new();
        h.pos = pos;
        h.rot[2] = yaw;
        h.target_yaw = yaw;
        h.rows = euler_rows(h.rot);
        h.pos_hist = [pos; HISTORY];
        h.pos_hist_count = 1;
        h
    }

    pub fn grounded(&self) -> bool { self.air_ticks == 0 }

    /// `SetAnim(blend, seq, frame)` (`0x2d2508`) through the shared player.
    pub fn set_anim(&mut self, anim: &mut dyn AnimCtl, blend: f32, seq: u8, frame: i32) {
        // A sequence the level does not hold (its `ratchet_seqs` entry is empty): the game would read a null
        // sequence; the port keeps the current one (reported once a sequence) rather than show the bind pose.
        if anim.frame_count(seq) == 0 {
            if !self.unported_seen.contains(&(0x1000 + seq as i32)) {
                self.unported_seen.push(0x1000 + seq as i32);
                eprintln!("rc_game::hero: sequence {seq:#x} (state {:#x}) is not in this level's Ratchet sequences: kept the current one", self.state);
            }
            return;
        }
        anim.set_anim(Pf::f(blend), seq, frame);
        self.anim_speed = 1.0;
        // `0x2d1fe0` (no body): the back's sequences follow (crate::hero::back).
        if self.mode == 0 { self.back_set_anim(blend, seq, frame); }
        // `0x2d2508`'s end: a use that does not keep the stance ends with another sequence (`0x18c0d8`).
        if self.mode == 0 && !self.items.keep && seq as i32 != self.items.use_seq { self.items.using = false; }
    }

    /// `0x2a4e48(0)`: the idle sequence — 0x51 with 1 health left, 0x67 on ice, else 0. (`0x2a4e48(1)` gives the
    /// held item's use sequence while a use keeps the stance; the look states that call it skip their sequence then,
    /// [`items::ItemBlock::keep`].)
    pub fn idle_seq(&self) -> u8 {
        if self.mode == 1 { 0 } else if self.hp == 1 { 0x51 } else if self.surf.ice { 0x67 } else { 0 }
    }

    /// `0x2b3a08`: the stick's magnitude, `(max(|x|, |y|) + |stick|) / 2`, at most 1.
    fn stick_magnitude(&self) -> f32 {
        let [x, y] = self.stick;
        ((x.abs().max(y.abs()) + (x * x + y * y).sqrt()) * 0.5).min(1.0)
    }

    /// `0x2b37e8`: the stick (the d-pad below 0.25), the per-state physics, the histories, the rows, the capsule, the
    /// move and the post-move. `false` when the state has no ported physics.
    pub fn input_physics_move(&mut self, env: &Env, anim: &mut dyn AnimCtl) -> bool {
        if env.pad.held & (crate::pad::button::L2 | crate::pad::button::R2) == 0 {
            if 0 < self.strafe { self.strafe -= 1; }
        } else if self.strafe < 1 {
            self.strafe = 1;
        }
        if self.state == 0x10 { self.strafe = 0; }
        self.wall_moby = None;
        // `0x2c3330`: the ticks since the last strafe (the head's idle look waits 20).
        if self.strafe == 0 { self.posture.not_strafing += 1 } else { self.posture.not_strafing = 0 }
        self.stick_mag_prev = self.stick_magnitude();
        self.stick = [env.pad.lx.to_f32(), env.pad.ly.to_f32()];
        self.pad_stick = self.stick;
        if (self.stick[0] * self.stick[0] + self.stick[1] * self.stick[1]).sqrt() < 0.25 {
            let b = env.pad.raw;
            let x = ((b >> 13) & 1) as i32 - ((b >> 15) & 1) as i32;
            let y = ((b >> 14) & 1) as i32 - ((b >> 12) & 1) as i32;
            self.stick = [x as f32, y as f32];
        }
        self.stick_mag = self.stick_magnitude();
        // Scripted vehicles still read the decoded stick while they own the pose.
        if self.no_update { return true; }
        // `0x18be50` and `0x2d37a0`: the tick's start and the frame mode (crate::gravity); the moby's rows as the last
        // write-back left them.
        self.gravity.tick_start = self.pos;
        self.gravity.mode = self.frame_mode(env);
        if self.gravity.mode != 0 { self.gravity.moby_rows = euler_rows(self.rot); }
        if !self.state_physics(env, anim) { return false; }
        self.yaw_hist[self.yaw_hist_idx] = self.rot[2];
        self.yaw_hist_idx = (self.yaw_hist_idx + 1) & 31;
        self.yaw_hist_count = (self.yaw_hist_count + 1).min(HISTORY);
        self.pos_hist[self.pos_hist_idx] = self.pos;
        self.pos_hist_idx = (self.pos_hist_idx + 1) & 31;
        self.pos_hist_count = (self.pos_hist_count + 1).min(HISTORY);
        self.rows = euler_rows(self.rot);
        self.size_capsule();
        self.move_collide(env);
        self.ahead_probe(env);
        self.post_move();
        true
    }

    /// The start of `0x2c3330`: the state, group and sequence timers. Its ~35 countdown timers belong to states not
    /// ported yet.
    fn post_move(&mut self) {
        // `0x2b9488`: in a frame (or while `0x18a038` counts) his up springs toward the frame's up; its mode-0 branch
        // (the pitch and roll easing back to 0) runs only after a frame (crate::gravity::Gravity::tilted).
        if !self.no_update && (self.gravity.mode != 0 || self.gravity.walkway_hold != 0) {
            self.frame_align();
            self.gravity.tilted = true;
        } else if !self.no_update && self.gravity.tilted {
            self.frame_release();
        }
        self.timer += 1;
        self.group_timer += 1;
        self.substate_timer += 1;
        self.seq_timer += 1;
        if self.land_lag != 0 { self.land_lag -= 1; }
        if self.jump.landed != 0 { self.jump.landed = self.jump.landed.saturating_add(1); }
        if 0 < self.ledge.cooldown { self.ledge.cooldown -= 1; }
        // `0x18a038`: the walkways' hold of frame mode 1 (`0x2eeae0`).
        if 0 < self.gravity.walkway_hold { self.gravity.walkway_hold -= 1; }
        if 0 < self.damage.invincible { self.damage.invincible -= 1; }
        if 0 < self.wall.timer { self.wall.timer -= 1; }
        if 0 < self.wall.regrab { self.wall.regrab -= 1; }
        if 0 < self.glide_lag { self.glide_lag -= 1; }
        if 0 < self.stagger { self.stagger -= 1; }
        if 0 < self.fidget_gap { self.fidget_gap -= 1; }
        if 0 < self.swing_cooldown { self.swing_cooldown -= 1; }
        if 0 < self.gear.updraft { self.gear.updraft -= 1; }
        if 0 < self.grind.rest { self.grind.rest -= 1; }
        if 0 < self.grind.wide { self.grind.wide -= 1; }
        if 0 < self.grind.pole_rest { self.grind.pole_rest -= 1; }
        for r in &mut self.fidget_rest { if 0 < *r { *r -= 1; } }
        if 0 < self.slide_hold { self.slide_hold -= 1; }
        if 0 < self.items.swap_face { self.items.swap_face -= 1; }
        if 0 < self.back.flash { self.back.flash -= 1; }
        // `0x2b9db0`: the landing's right foot, 7 ticks after the left (at 0x32).
        if 0 < self.land_late {
            self.land_late -= 1;
            if self.land_late == 0 { self.steps.push((1, true, 0x32)); }
        }
        // Stuck falling: in the air, moving down, the history full and its last 8 ticks under 1/60 a tick.
        if self.air_ticks == 0 || 0.0 <= self.local_z(self.vel) {
            self.stuck = 0;
        } else if self.pos_hist_count == HISTORY {
            let (a, b) = (self.pos_hist[(self.pos_hist_idx + 31) & 31], self.pos_hist[(self.pos_hist_idx + 23) & 31]);
            let d = physics::len(physics::sub(a, b));
            if d * 0.125 < f32::from_bits(0x3c88_8889) { self.stuck = self.stuck.saturating_add(1) } else { self.stuck = 0 }
        }
        self.frame_hold();
    }

    /// `0x2ae0e8(n)`: the yaw `n` ticks before the newest in the history (at most 31, at most what it holds).
    pub fn yaw_ago(&self, n: usize) -> f32 {
        let k = n.min(31).min(self.yaw_hist_count);
        self.yaw_hist[(self.yaw_hist_idx + 63 - k) & 31]
    }

    /// `0x2b9e68(pos, rot)`: placed (the rows from the angles, in the air for the probe, the carried motion off).
    pub fn teleport(&mut self, pos: V3, rot: V3) {
        self.pos = pos;
        self.rot = rot;
        self.rows = euler_rows(rot);
        self.air_ticks = 1;
        // Under water only when he swims under it (group 0x11).
        self.underwater_write = Some(self.group == 0x11);
        self.gear.floating = false;
        self.vel = [0.0; 3];
        self.momentum = [0.0; 3];
        self.push = [0.0; 3];
        self.pos_hist = [pos; HISTORY];
        self.plat = None;
        self.warps = self.warps.wrapping_add(1);
    }

    /// Write-back to Ratchet's moby: position, Euler angles, rows.
    pub fn moby_pose(&self) -> (V3, V3, [V3; 3]) { (self.pos, self.rot, self.rows) }
}

/// The result of one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeroTick {
    Ran,
    /// A state the port has not got: the hero stands still.
    Unported(i32),
}

/// `0x2a6dd0` for Ratchet (the parts ported): his advance, the input + physics + move step, the transitions.
pub fn hero_update(hero: &mut Hero, env: &Env, anim: &mut dyn AnimCtl) -> HeroTick {
    if !registry::implemented(hero.state) {
        if !hero.unported_seen.contains(&hero.state) {
            hero.unported_seen.push(hero.state);
            eprintln!("rc_game::hero: state {:#x} is not ported; the hero stands still", hero.state);
        }
        return HeroTick::Unported(hero.state);
    }
    hero.frame = hero.frame.wrapping_add(1);
    hero.hits_out.clear();
    // The pad as the item pass reads it (`0x2b13c8`, the weapons' updates).
    hero.items.held = env.pad.held;
    hero.items.pressed = env.pad.pressed;
    hero.items.square_recent = env.pad.pressed_within(crate::pad::button::SQUARE, 3).is_some();
    hero.items.square_ago = env.pad.pressed_within(crate::pad::button::SQUARE, 32);
    hero.vehicle.square = env.pad.pressure[7].to_f32();
    hero.vehicle.dpad = std::array::from_fn(|k| env.pad.pressure[k].to_f32());
    if let Some(r) = hero.state_req.take() { hero.set_state(anim, env, r.id, r.play); }
    if let Some((blend, seq, frame)) = hero.anim_req.take() { hero.set_anim(anim, blend, seq, frame); }
    hero.wrench_catch(anim);
    anim.advance(Pf::f(hero.anim_speed));
    hero.anim_frame = anim.view().frame;
    // `0x2d2888`'s `0x2d2278`: the back plays at his speed in its table's sequences (crate::hero::back).
    hero.back_advance(anim.view().seq_b);
    hero.input_physics_move(env, anim);
    // The ship and other scripted controls own Ratchet's pose in state 0x31.
    if hero.no_update { return HeroTick::Ran; }
    if hero.height < 4.0 {
        // `0x2d3b18(0.5)`: 0.5 up (in a frame against his down).
        hero.aim_point = if hero.gravity.mode == 0 {
            [hero.ground_point[0], hero.ground_point[1], hero.ground_point[2] + 0.5]
        } else {
            physics::sub(hero.ground_point, physics::scale(hero.gravity.down, 0.5))
        };
    }
    // `0x2aca80`: the surface under the feet (the lava hop, the slides, the liquids).
    if hero.surface_check(env, anim) { return HeroTick::Ran; }
    // `0x2ad000(pos, rot, 0x18a370)`: the ledge ahead; `0x2adbb8` / `0x2adda8`: a rail and a pole in reach.
    // A body's tick (`0x2a65d8`): the ledge for Clank's only (then `0x2b8a38`, not ported), no rail or pole.
    if hero.mode == 0 || hero.mode == 1 { hero.ledge_tick(env); }
    if hero.mode == 0 {
        hero.rail_probe(env);
        hero.pole_probe(env);
    }
    // L18 `0x2c41f0`: the Hypnomatic's body's time (crate::hero::hypno), before its transitions.
    hero.hypno_tick(env, anim);
    hero.transitions(env, anim);
    hero.posture_tick(env, anim);
    HeroTick::Ran
}

/// `0x25daa0 + 100·n`: the eased blend curves of a negative SetAnim blend (`0x2d2508`: `curves[−blend − 1]`, stepped by
/// `0x2d2888`): R&C1's three and a fourth, −4, five ticks (the use stance's return, crate::hero::items).
pub const CURVES: [&[u32]; 4] = [
    crate::hero::anim::CURVES[0],
    crate::hero::anim::CURVES[1],
    crate::hero::anim::CURVES[2],
    &[0x3eb3_3333, 0x3f11_eb85, 0x3f4c_cccd, 0x3f6b_851f, 0x3f80_0000],
];

/// The animation fields the states read.
pub fn view(anim: &dyn AnimCtl) -> AnimView { anim.view() }
