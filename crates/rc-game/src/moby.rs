//! Going Commando's mobys: the record (L00, 0x100 bytes per moby), `InitMobyInstance` `0x311418`, `CreateMoby`
//! `0x311320`, the level loader's static spawn (in `0x3012a0`), the active-list builder `0x313718`, the per-frame loop
//! `0x32e398` and the matrix rebuild `0x313dc0`. Native `f32` (docs/plan/decisions.md "native-first"); the record
//! fields keep their L00 offsets in the docs. R&C2's moby system is R&C1's (crate::moby::runtime,
//! rerac:rc_game::moby_update::scheduler) with the record reordered and 240 class slots (R&C1 224); each step here is read
//! from R&C2's code (docs/plan/bringup.md §6.6).
//!
//! **Record** (the fields the port keeps):
//!
//! | Off | Field | Off | Field |
//! | --- | --- | --- | --- |
//! | 0x00 | bounding sphere, ×1024 world (the rebuild) | 0x10 | position |
//! | 0x20 | state (≥ 0x80 deleted, 0xfe free, 0xff end) | 0x21 | group (−1 none) |
//! | 0x22 | class slot | 0x23 | alpha (0x80) |
//! | 0x24 | class header | 0x28 | next in the run list |
//! | 0x2c | scale (class 0x24 × instance) | 0x30 / 0x31 | update distance / drawn last frame |
//! | 0x32 | draw distance | 0x34 | mode bits ([`mode`]) |
//! | 0x64 | update function | 0x68 | pvars (0x80 bytes per created moby) |
//! | 0x98 | collision blob (class 0x10) | 0x9c | collision disable word |
//! | 0xa4..0xa7 | grid rectangle `{x0, y0, x1, y1}` (`0x80807f7f` none) | 0xaa | o_class |
//! | 0xac | `index << 16 | rebuild count` (the pose-cache key) | 0xb0 / 0xb1 / 0xb2 | mission, sub-index, uid |
//! | 0xc0..0xe0 | rotation rows | 0xf0 | Euler angles |
//!
//! **Class slots.** `InitMobyInstance` reads the slot of an o_class from `0x1da7e0[o_class]` and, when
//! `0x1da600[slot]` names that class, the update function `0x1da240[slot]` and the class header `0x1d9e80[slot]`.
//! The loader's slot assignment is not mapped yet; the port gives the level's classes slots in core-index order
//! ([`MobyWorld::new`]). The slot only orders the run list.
//!
//! **Not ported yet:** the spawn conditions of the static spawn (missions, the save's bits `0x19b2e8` / `0x19b4a8`,
//! the bolt / XP tallies `0x1c5400` / `0x1c54c0`), the pvar pointer fixups (kept relative), the ground snap of
//! rooted instances, the lights and colours (`0x3132e0`), the
//! animation advance `0x313420` (the engine animates every placed moby itself), the deletion and the created mobys'
//! pvar pool.

pub mod classes;
pub mod afterimage;
pub mod ai;
pub mod aim;
pub mod attach;
pub mod blast;
pub mod bolts;
pub mod claims;
pub mod crawler;
pub mod director;
pub mod floater;
pub mod frames;
pub mod hits;
pub mod joint_aim;
pub mod knock;
pub mod lock_on;
pub mod platform;
pub mod shards;
pub mod slide;
pub mod sparks;
pub mod talk;
pub mod target_search;
pub mod weapon_mods;

use crate::hero::physics::{add, scale, V3};
use crate::hero::Hero;
use rc_formats::collision::Collision;
use rc_formats::moby_anim::AnimState;
use crate::collision::mobys::{CollMoby, MobyGrid, MobyScene, GRID_NONE};
use rc_formats::disc::gameplay::PlacedMoby;

/// Mode bits (`+0x34`).
pub mod mode {
    /// No update function (the moby is left out of the run list).
    pub const NO_UPDATE: u16 = 0x2;
    /// No matrix rebuild after the update.
    pub const NO_MATRIX: u16 = 0x4;
    /// Keep the rows (not rebuilt from the Euler angles).
    pub const KEEP_ROWS: u16 = 0x100;
    /// The glow list (`0x311418` with a class glow word; MobyProc `0x319778`).
    pub const GLOW: u16 = 0x10;
    /// No animation advance before the update.
    pub const NO_ADVANCE: u16 = 0x40;
    /// In the target list (`0x1fac60`).
    pub const TARGET: u16 = 0x1000;
    /// Tested by line queries with flag 0x1 / 0x8.
    pub const LINE: u16 = 0x4000;
    /// Mirror the second row.
    pub const MIRROR: u16 = 0x8000;
}

/// Class slots of the run-list builder (`0x70000000..0x70000780`, 8 bytes each).
pub const CLASS_SLOTS: usize = 0xf0;
/// Moby slots (the level's instances plus the slots the loader leaves for created ones).
pub const MAX_MOBYS: usize = 1024;
/// Bytes of a created moby's pvars (`CreateMoby`: `0x1b1e2c + index·0x80`).
pub const PVAR_BYTES: usize = 0x80;

/// A class update the port has (`+0x64`).
pub type UpdateFn = fn(&mut MobyWorld, usize, &mut Ctx);

/// What a class update reads and writes outside the moby table: the hero block (the updates read Ratchet's state
/// and write his fields), the game state, the level collision and the moby snapshot the queries test, the engine.
pub struct Ctx<'a> {
    pub host: &'a mut dyn MobyHost,
    pub hero: &'a mut Hero,
    pub game: &'a mut crate::game::GameState,
    pub coll: Option<&'a Collision>,
    pub scene: Option<&'a MobyScene<'a>>,
    /// Ratchet's moby (`0x18c0b0`).
    pub hero_moby: Option<usize>,
    /// Ratchet's animation (`0x18aa40..0x18aa60`, his moby's `+0x40..+0x43`) as this tick left it.
    pub hero_view: crate::hero::anim::AnimView,
    /// The level's volumes and paths.
    pub level: &'a crate::level::LevelData,
    /// The particle pool the effects spawn into (crate::particles), when the engine has one.
    pub parts: Option<&'a mut crate::particles::Particles>,
    /// The view the updates' sphere tests (`0x2f0080`) read (the last frame's camera); `None`: everything in view.
    pub view: Option<crate::particles::BSphereView>,
}

impl Ctx<'_> {
    /// Test a moby's sphere against the simulation camera between rendered frames.
    pub fn moby_in_view(&self, m: &Moby) -> bool {
        self.view.map_or(m.drawn != 0, |view| {
            !view.culled(m.draw_dist as f32, m.bsphere.map(|v| v / 1024.0))
        })
    }

    /// `0x3082e0(k, track)` (L02): the chunk switch — its world after the tick (crate::game::GameState::switch_chunk),
    /// its sound part (the bank, the sounds and the music stopped, `track` started) at once ([`MobyHost::switch_chunk_sound`]).
    /// Nothing when chunk `k` is in place.
    pub fn switch_chunk(&mut self, k: i32, track: i32) {
        if self.game.variant == k { return; }
        self.game.switch_chunk(k);
        self.host.switch_chunk_sound(k, track);
    }
}

/// What the level's class table gives a moby at init.
#[derive(Clone, Debug, Default)]
pub struct ClassInfo {
    pub o_class: i16,
    pub slot: u8,
    /// The port of the class's update (`0x1da240[slot]`); `None`: no port (mode 2, as for a class without one).
    pub update: Option<UpdateFn>,
    /// Class header 0x24: the scale.
    pub scale: f32,
    /// Class header 0x10 ≠ 0: a collision blob.
    pub has_collision: bool,
    /// Class header 0x44: mode bits every instance gets.
    pub mode: u16,
    /// Sequence 0 has 2 frames or more (`0x3116e0`'s test): the moby animates, so it stays in the run list.
    pub animated: bool,
    /// Class header +0x40: the glow word (0: none).
    pub glow: u32,
    /// Class header +0x46: the class's type (0x16: a target the aims prefer, 0x14 / 0x12: the wrench's exceptions).
    pub kind: i16,
    /// Class header byte 6 ≠ 0: metal (shine) packets.
    pub metal: bool,
    /// Per sequence, its reaction record (sequence `+0x14`, [`ai::Reaction`]).
    pub reactions: Vec<Option<ai::Reaction>>,
    /// The break pieces' centre and points (1/1024 of the moby's scale; `rc_formats::moby::MobyPiece`), by piece.
    pub pieces: Vec<Option<(V3, Vec<V3>)>>,
    /// The break pieces' segments (the ends, 1/1024 of the moby's scale; shard mode 1, crate::moby::shards), by piece.
    pub segments: Vec<Option<[V3; 2]>>,
    /// The collision blob's vertices (class header 0x10, model units; at most 32, as `0x2e08a8` reads them): the points
    /// of a whole-moby break piece (shard mode 0, crate::moby::shards).
    pub coll_points: Vec<V3>,
    /// Class header byte 0x0f ≠ 0: its shadow proxy (rc_formats::moby_shadow; crate::shadow_volumes).
    pub shadow: Option<std::sync::Arc<rc_formats::moby_shadow::ShadowBlock>>,
}

/// One moby.
#[derive(Clone, Debug)]
pub struct Moby {
    pub index: usize,
    pub bsphere: [f32; 4],
    pub pos: V3,
    pub state: u8,
    pub group: i8,
    pub slot: u8,
    pub alpha: u8,
    pub scale: f32,
    pub update_dist: u8,
    pub drawn: u8,
    pub draw_dist: i16,
    pub mode: u16,
    pub update: Option<UpdateFn>,
    pub pvars: Vec<u8>,
    pub has_collision: bool,
    pub coll_disable: u32,
    /// The type its collision faces are given (their type bits `0x3f << 24` rewritten in its own copy of the class's
    /// collision, `moby+0x98`: crate::water::grid's water 0 / ice 7); None: the class's.
    pub coll_type: Option<u8>,
    pub grid_rect: u32,
    pub o_class: i16,
    pub rebuilds: u16,
    pub mission: u8,
    pub sub_index: u8,
    pub uid: i16,
    pub rows: [V3; 3],
    pub rot: V3,
    rotation_cache: Option<([u32; 3], [V3; 3])>,
    /// The placed instance this moby was spawned from (the engine's instance index), if any.
    pub instance: Option<usize>,
    /// `+0xa8`: its hit record ([`hits::HitLog`]), −1 none.
    pub hit_slot: i8,
    /// `+0xb8`: the moby that owns it (the hand items: Ratchet).
    pub parent: Option<usize>,
    /// The instance record's pvar index (−1: none or a created moby).
    pub pvar_index: i32,
    /// `+0xb4` / `+0xb6`: the bolts and the XP the moby gives (the record's words 5 / 7).
    pub bolts: i16,
    pub xp: i16,
    /// `+0xbc`: the class's timer byte; `+0x7f` the drop count.
    pub timer: u8,
    pub drops: u8,
    /// `+0x94` the state before, `+0x95` the sub-state, `+0x96` the ticks in the state (the classes count them).
    pub prev_state: u8,
    pub sub_state: u8,
    pub state_ticks: i16,
    /// `+0xbe`: bit 0 / 1 the once-flags (`0x32a7c8` / `0x32a7f0`, cleared by a state change), bit 2 hooked
    /// (`0x32a818`).
    pub once: u8,
    /// The port's: another moby moves or hides this one (a carrier, a group shown or hidden), so the engine keeps
    /// its draw following it even without an update of its own.
    pub drive: bool,
    /// Its class manipulators (`0x308238`: a record on joint list `list`, its rotation `quat` (x, y, z, w) composed
    /// over the target joint's key): the engine applies them when it poses the moby.
    pub manips: Vec<(u8, [f32; 4])>,
    /// Joint-modifier nodes of a scale alone (`0x312480(moby, list, node)` with the node's scale): on joint list `list`,
    /// scaled `s` on every axis — a scene actor's big head (crate::scene::Scenes::actor_heads). The engine applies them
    /// with [`Moby::manips`].
    pub joint_scales: Vec<(u8, f32)>,
    /// Manipulators of a translation alone (`0x313898`'s record, its `+0x30..+0x38` written by the owner): on joint
    /// list `list`, the target joint moved by `t` (model units: world · 1024 / scale) over its key — Endako's crane's
    /// telescoping arm (crate::moby::classes::endako_crane). The engine applies them with [`Moby::manips`].
    pub joint_moves: Vec<(u8, V3)>,
    /// Whole joint-modifier nodes (`0x37f060(moby, list)`'s records `0x22fec0`, 64 of 0x50 bytes, linked by
    /// `0x312480`; their mode, weight, rotation, scale and translation written by the owner): on joint list `list`,
    /// the node (its `joint` filled by the engine from the list's target) — the upgraded Spiderbot's turret and
    /// barrels (crate::moby::classes::spiderbot_plus). The engine applies them after [`Moby::joint_moves`].
    pub joint_nodes: Vec<(u8, rc_formats::moby_anim::JointModifier)>,
    /// `+0x38`: the light word (byte 0 the directional light set, byte 1 the second, byte 2 their cross-fade) and
    /// `+0x3c` the ambient (r, g, b; 0x80 = 1), as MobyProc lights the moby.
    pub light: u32,
    pub ambient: [u8; 3],
    /// `+0x78`: the glow word (with mode 0x10, `0x311418`: the class's `+0x40`), the colour MobyProc gives the
    /// packets' glow vertices (rc_formats::moby::MobySubmesh::glow_vertices).
    pub glow: u32,
    /// `+0x7c` as a piece mask (0x8000 | 1 << k): drawn as break piece k only (crate::moby::shards).
    pub piece: Option<u8>,
    /// `+0x7c` without 0x8000: the pieces whose bits are set drawn on top of the whole moby (MobyProc `0x319cb8` →
    /// `0x31a000`, after its packets): the helmet's visor (crate::hero::items::head_pass).
    pub bangles: u16,
    /// `+0x63`: the shine distance MobyProc's metal gate reads (0: no metal pass): `0x311418` gives a class with metal
    /// packets 0x18 (created mobys, the scene actors `0x305428`), the static spawn 8 (`0x3035c8`), Ratchet's items 0x10
    /// (`0x2afc68`) and Ratchet 0x10 every tick (`0x2a94d8`).
    pub shine: u8,
    /// `+0x6f`: the shadow's range in units (crate::shadow_volumes; 0x18 for a caster), `+0x70` / `+0x74`: its slab
    /// (the offset along the up row, the half thickness; 0 none), `+0xbd`: its direction (−1 the up row reversed).
    pub shadow_range: u8,
    pub shadow_slab: [f32; 2],
    pub shadow_dir: i8,
    /// The port's: which creation this slot holds (MobyWorld's count at `CreateMoby`; 0 for the placed ones), so the
    /// engine's state of a deleted moby is not carried over to the next one created in its slot.
    pub serial: u32,
    /// `+0xa0`: the frame from which a deleted created moby's slot may be taken again (two after the delete).
    pub freed_at: i32,
}

/// The spawn rules of the static spawn (`0x3012a0`), over the save's uid bits and the missions.
pub struct SpawnRules<'a> {
    pub game: &'a mut crate::game::GameState,
    /// The level's first load (`0x3012a0`'s argument 0); a respawn clears the count of flag-8 records instead.
    pub fresh: bool,
    /// The ground height below a point (`0x31ce20`), for the rooted records.
    pub ground: &'a dyn Fn(V3) -> Option<f32>,
}

impl SpawnRules<'_> {
    /// Whether the record stays out, and whether it takes the alternative bolts / XP (words 6 / 8). The rank test
    /// (word 9 against the sub-mission's progress bits, else the mission's rank `0x2e4450`,
    /// crate::game::GameState::mission_rank) leaves the higher ranks' mobys out, banking their rewards for the
    /// mission (`0x1c5400` / `0x1c54c0`); the flags (word 3): 0 always; dead since the checkpoint (`0x21e1c4`):
    /// never; bits 0 / 1 by the mission's table `0x1b1c60` (bit 1: the uid's bit 3 set, its count cleared, the
    /// alternative rewards); bit 2 (with 3 clear) once — not while the uid's count is set; bit 3 the count cleared on
    /// a respawn, not spawned on a first load with a count.
    pub fn test(&mut self, r: &PlacedMoby) -> (bool, bool) {
        let b = &r.base;
        let g = &mut *self.game;
        let (mission, sub, flags, uid, rank) = (b.unknown_4, b.spawn_flags, b.spawn_id, r.extra[0] as i16, b.unknown_14);
        if 0 <= mission && 0 < rank {
            // The sub-mission's progress bits, else (none yet) the mission's rank.
            let mut have = g.mission(mission as u8, sub as u8) as i32;
            if have == 0 { have = g.mission_rank(mission as u8) as i32; }
            if b.o_class == 0x1f5 || b.o_class == 0x200 {
                if rank < have { return (true, false); }
            } else if have < rank {
                let k = (mission as usize & 0xf) * 3 + (sub as usize & 3);
                if let Some(x) = g.mission_xp.get_mut(k) { *x += r.extra[3]; }
                if let Some(x) = g.mission_bolts.get_mut(k) { *x += r.extra[1]; }
                return (true, false);
            }
        }
        if flags == 0 { return (false, false); }
        if g.uid_dead.get(uid.max(0) as usize).copied().unwrap_or(0) != 0 { return (true, false); }
        if flags & 3 == 0 {
            if flags & 8 == 0 {
                return (flags & 0xc == 4 && g.uid_count(uid) != 0, false);
            }
            if self.fresh { return (g.uid_count(uid) != 0, false); }
            g.clear_uid(uid);
            return (false, false);
        }
        let active = g.mission_table.get(mission.max(0) as usize).copied().unwrap_or(0) & 0x80 != 0;
        if !active { return (flags & 1 == 0, false); }
        if flags & 2 == 0 { return (true, false); }
        if !g.uid_flag(uid) { g.set_uid_flag(uid); }
        (false, true)
    }
}

/// A mover's step for Ratchet: grounded on moby `id`, or climbing (0x1b) or in the ledge group 3 with the ledge on it
/// (`0x18a3a8`), he is carried by its move from `old` (and turned by its yaw's change about its new place); the ledge's
/// hang point, edge and yaw follow too. It stands in for his own read of the mover's platform block (`0x2d44e0`
/// through `0x322028`, crate::moby::platform), which turns him about every axis. `flags`: its platform block's `+0x3c`
/// (0 without one): kept with its step for the air after it ([`crate::hero::physics::Plat`]); a flag-2 mover carries
/// him in the air too ([`carry_hero_with`]; this is flags 0).
pub fn carry_hero(ctx: &mut Ctx, id: usize, old: V3, old_yaw: f32, new: V3, yaw: f32) { carry_hero_with(ctx, id, 0, old, old_yaw, new, yaw) }

/// [`carry_hero`] by a mover with its platform block's flags.
pub fn carry_hero_with(ctx: &mut Ctx, id: usize, flags: u32, old: V3, old_yaw: f32, new: V3, yaw: f32) {
    let dy = crate::hero::physics::sub_rot(yaw, old_yaw);
    carry_hero_step(ctx, id, flags, dy, false, |p| {
        let (s, c) = dy.sin_cos();
        let r = [p[0] - old[0], p[1] - old[1]];
        [new[0] + r[0] * c - r[1] * s, new[1] + r[0] * s + r[1] * c, p[2] + new[2] - old[2]]
    });
}

/// Carries Ratchet through a platform's full change of orientation, including the boots' frame.
fn carry_hero_rotating(ctx: &mut Ctx, id: usize, old: V3, old_rows: &[V3; 3], new: V3, rows: &[V3; 3]) {
    use crate::gravity::{to_local, to_world};
    use crate::hero::physics::{add, euler_rows, sub};
    if old_rows == rows {
        carry_hero(ctx, id, old, 0.0, new, 0.0);
        return;
    }
    let h = &ctx.hero;
    // A tilted surface can be a fraction below the grounded threshold while it is moving.
    let magnetic = h.ground_moby == Some(id) && h.surf.boots != 0
        && matches!(h.group, 0..=2) && h.height < 0.15;
    let rotate = |v| to_world(to_local(v, old_rows), rows);
    let follow = |p| add(new, rotate(sub(p, old)));
    carry_hero_step(ctx, id, 0, 0.0, magnetic, follow);
    if magnetic {
        let h = &mut *ctx.hero;
        h.rot = attach::angles_of(&euler_rows(h.rot).map(rotate));
        h.rows = euler_rows(h.rot);
        h.ground_normal = rotate(h.ground_normal);
        h.ground_point = follow(h.ground_point);
        h.gravity.down = rotate(h.gravity.down);
    }
}

fn carry_hero_step(ctx: &mut Ctx, id: usize, flags: u32, dy: f32, magnetic: bool, follow: impl Fn(V3) -> V3) {
    let h = &mut *ctx.hero;
    let ground = h.ground_moby == Some(id) && h.air_ticks == 0;
    let ledge = h.air_ticks != 0 && (h.state == 0x1b || h.group == 3) && h.ledge.moby == Some(id);
    let air = h.air_ticks != 0 && !ledge && flags & 2 != 0 && h.plat.is_some_and(|p| p.moby == id);
    if !ground && !ledge && !air && !magnetic { return; }
    let was = h.pos;
    h.pos = follow(h.pos);
    if ledge {
        h.ledge.hang = follow(h.ledge.hang);
        h.ledge.edge = follow(h.ledge.edge);
        h.ledge.yaw = crate::hero::physics::add_rot(h.ledge.yaw, dy);
    }
    h.rot[2] = crate::hero::physics::add_rot(h.rot[2], dy);
    let step = crate::hero::physics::sub(h.pos, was);
    h.plat = Some(crate::hero::physics::Plat { moby: id, step, flags });
    h.carry = crate::hero::physics::add(h.carry, step);
    h.carry_yaw = crate::hero::physics::add_rot(h.carry_yaw, dy);
}

/// `0x31ce20(0.5, p, 0)`: the ground under `p` (a line from 0.5 above it straight down to 0.01, flags 2).
pub fn ground_under(ctx: &Ctx, p: V3) -> Option<f32> {
    let c = ctx.coll?;
    crate::collision::coll_line(c, [p[0], p[1], p[2] + 0.5], [p[0], p[1], 0.01], crate::collision::QueryFlags(2)).map(|o| o.point[2])
}

/// `0x2eeab0` / `0x2eeae0`: a countdown — 1 down (not below 0); true when it was 0 already or just reached it.
pub fn countdown(x: &mut i32) -> bool {
    if *x == 0 { return true; }
    *x = (*x).max(1) - 1;
    *x < 1
}

/// `0x2eeae0` on an s16 outside the pvars ([`countdown`]; the game's 1 / 2 / 0 results as true / true / false).
pub fn countdown_s(x: &mut i16) -> bool {
    let mut t = *x as i32;
    let out = countdown(&mut t);
    *x = t as i16;
    out
}

/// `0x2eeb40`: a countdown in seconds, a frame (1/60) at a time; true when out (it was, or it is now: then 0).
pub fn count_secs(x: &mut f32) -> bool {
    if *x <= 1.0 / 60.0 {
        *x = 0.0;
        return true;
    }
    *x -= 1.0 / 60.0;
    false
}

/// The looped sound whose handle is in the pvar at `off` stopped while it still plays (`0x3602a8`, `0x3602f0`); the
/// handle −1.
pub fn stop_loop(w: &mut MobyWorld, id: usize, ctx: &mut Ctx, off: usize) {
    let h = w.mobys[id].pv_i(off);
    if h != -1 && ctx.host.sound_playing(h) { ctx.host.stop_sound(h); }
    w.mobys[id].set_pv_i(off, -1);
}

/// The moby's class sound `k` looped (`0x3605f0(k, 4)`) into the pvar at `off` unless the handle there still plays
/// (`0x3602a8`).
pub fn keep_loop(w: &mut MobyWorld, id: usize, ctx: &mut Ctx, off: usize, k: i32) {
    let h = w.mobys[id].pv_i(off);
    if h != -1 && ctx.host.sound_playing(h) { return; }
    let h = ctx.host.play_sound(&w.mobys[id], k, 4);
    w.mobys[id].set_pv_i(off, h);
}

impl Moby {
    /// `0x31b8d0(moby, state, sub)`: a new state (the last kept, its ticks from 0; `sub` ≥ 0 sets the sub-state).
    pub fn set_state(&mut self, state: u8, sub: i32) {
        self.prev_state = self.state;
        self.state = state;
        self.state_ticks = 0;
        self.once &= !1;
        if 0 <= sub {
            self.sub_state = sub as u8;
            self.once &= !2;
        }
    }

    /// Advance the original halfword state timer, which holds at `0xffff` (−1).
    pub(crate) fn advance_state_timer(&mut self) {
        if self.state_ticks != -1 {
            self.state_ticks = self.state_ticks.wrapping_add(1);
        }
    }

    /// Drawn through the engine's per-moby slots rather than its placed instance: created at run time, or showing a
    /// break piece (the placed instances draw the whole model only).
    pub fn slot_drawn(&self) -> bool { self.instance.is_none() || self.piece.is_some() }

    /// `0x32a7c8`: true the first time since the last state change.
    pub fn first(&mut self) -> bool {
        if self.once & 1 != 0 { return false; }
        self.once |= 1;
        true
    }

    /// `0x32a7f0`: true the first time since the last sub-state change.
    pub fn first_sub(&mut self) -> bool {
        if self.once & 2 != 0 { return false; }
        self.once |= 2;
        true
    }

    /// `InitMobyInstance(moby, o_class)` `0x311418`: the record cleared, alpha 0x80, group −1, the grid rectangle
    /// none, the key `index << 16`; with the class: its update (none: mode 2), scale, mode bits and collision blob;
    /// an animated class stays updatable. A class the level does not have gets mode 5 (7 with no update).
    pub fn init(index: usize, o_class: i16, class: Option<&ClassInfo>) -> Moby {
        let mut m = Moby {
            index, bsphere: [0.0; 4], pos: [0.0; 3], state: 0, group: -1, slot: 0, alpha: 0x80, scale: 0.0, update_dist: 0,
            drawn: 0, draw_dist: 0, mode: 0, update: None, pvars: Vec::new(), has_collision: false, coll_disable: 0, coll_type: None,
            grid_rect: GRID_NONE, o_class, rebuilds: 0, mission: 0, sub_index: 0, uid: 0, rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            rot: [0.0; 3], rotation_cache: None, instance: None, hit_slot: -1, parent: None, pvar_index: -1, bolts: 0, xp: 0, timer: 0, drops: 0, prev_state: 0, sub_state: 0, state_ticks: 0, once: 0, drive: false, manips: Vec::new(), joint_scales: Vec::new(), joint_moves: Vec::new(), joint_nodes: Vec::new(), serial: 0, freed_at: 0,
            // `0x311418`: `+0x38` = 0x40404000000000.
            light: 0, ambient: [0x40; 3], glow: 0, piece: None, bangles: 0, shine: 0, shadow_range: 0, shadow_slab: [0.0; 2], shadow_dir: 0,
        };
        match class {
            Some(c) => {
                m.slot = c.slot;
                m.update = c.update;
                if m.update.is_none() { m.mode |= mode::NO_UPDATE; }
                m.mode |= c.mode;
                m.has_collision = c.has_collision;
                m.scale = c.scale;
                if c.animated { m.mode &= !mode::NO_UPDATE; }
                if c.glow != 0 {
                    m.mode |= mode::GLOW;
                    m.glow = c.glow;
                }
                if c.metal { m.shine = 0x18; }
                // A class with a shadow block (byte 0x0f): a caster, its slab empty.
                if c.shadow.is_some() {
                    m.shadow_range = crate::shadow_volumes::RANGE;
                    m.mode |= crate::shadow_volumes::MODE_CASTER;
                    m.shadow_dir = 0;
                }
            }
            None => m.mode |= mode::NO_UPDATE | 5,
        }
        m
    }

    /// The pvar word at `off` (zero past the block).
    pub fn pv_i(&self, off: usize) -> i32 { self.pvars.get(off..off + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn pv_f(&self, off: usize) -> f32 { f32::from_bits(self.pv_i(off) as u32) }
    pub fn pv_s(&self, off: usize) -> i16 { self.pvars.get(off..off + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]])) }
    pub fn pv_b(&self, off: usize) -> u8 { self.pvars.get(off).copied().unwrap_or(0) }
    pub fn pv_v(&self, off: usize) -> V3 { [self.pv_f(off), self.pv_f(off + 4), self.pv_f(off + 8)] }
    fn grow(&mut self, n: usize) { if self.pvars.len() < n { self.pvars.resize(n, 0); } }
    pub fn set_pv_i(&mut self, off: usize, v: i32) {
        self.grow(off + 4);
        self.pvars[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    pub fn set_pv_f(&mut self, off: usize, v: f32) { self.set_pv_i(off, v.to_bits() as i32); }
    pub fn set_pv_s(&mut self, off: usize, v: i16) {
        self.grow(off + 2);
        self.pvars[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    pub fn set_pv_b(&mut self, off: usize, v: u8) {
        self.grow(off + 1);
        self.pvars[off] = v;
    }
    pub fn set_pv_v(&mut self, off: usize, v: V3) { for (k, x) in v.iter().enumerate() { self.set_pv_f(off + 4 * k, *x); } }
    /// `0x2eeae0` on the s16 pvar at `off` ([`countdown`]): true when it was 0 or just reached it.
    pub fn count_s(&mut self, off: usize) -> bool {
        let mut t = self.pv_s(off) as i32;
        let out = countdown(&mut t);
        self.set_pv_s(off, t as i16);
        out
    }
    /// `0x2eeab0` on the pvar word at `off` ([`countdown`]).
    pub fn count_i(&mut self, off: usize) -> bool {
        let mut t = self.pv_i(off);
        let out = countdown(&mut t);
        self.set_pv_i(off, t);
        out
    }
    /// `0x2eeb40` on the float pvar at `off` ([`count_secs`]): seconds, a frame off.
    pub fn count_f(&mut self, off: usize) -> bool {
        let mut t = self.pv_f(off);
        let out = count_secs(&mut t);
        self.set_pv_f(off, t);
        out
    }
    /// `0x2eeb10` (boot `func_002829A8`) on the byte pvar at `off` ([`countdown`] on an unsigned byte).
    pub fn count_b(&mut self, off: usize) -> bool {
        let mut t = self.pv_b(off) as i32;
        let out = countdown(&mut t);
        self.set_pv_b(off, t as u8);
        out
    }
    /// `0x3241d8(m, rgb)`: the ambient from a colour word (r in the low byte; `0x313300`).
    pub fn set_ambient_word(&mut self, c: u32) { self.ambient = [c as u8, (c >> 8) as u8, (c >> 16) as u8]; }
    /// A quaternion in the pvars (crate::quat).
    pub fn pv_q(&self, off: usize) -> crate::quat::Q { [self.pv_f(off), self.pv_f(off + 4), self.pv_f(off + 8), self.pv_f(off + 12)] }
    pub fn set_pv_q(&mut self, off: usize, q: crate::quat::Q) { for (k, x) in q.iter().enumerate() { self.set_pv_f(off + 4 * k, *x); } }
    /// A moby link in the pvars (a runtime moby index; 0 / negative: none, as the game's null pointer).
    pub fn pv_link(&self, off: usize) -> Option<usize> { usize::try_from(self.pv_i(off)).ok().filter(|&i| i != 0) }

    /// `+0xac`: `index << 16 | rebuild count`.
    pub fn key(&self) -> u32 { (self.index as u32) << 16 | self.rebuilds as u32 }

    /// What the collision kernels read of this moby (`crate::collision::mobys`, whose moby pass is R&C2's:
    /// `0x2de878`'s reads the same blob, scale, rows and position × 1024).
    pub fn coll(&self) -> CollMoby {
        let b = |v: V3| v.map(f32::to_bits);
        CollMoby {
            bsphere: self.bsphere.map(f32::to_bits),
            position: b(self.pos),
            rows: self.rows.map(b),
            scale: self.scale.to_bits(),
            mode: self.mode,
            disable: self.coll_disable,
            face_type: self.coll_type,
            key: self.key(),
            o_class: self.o_class,
            collision: self.has_collision,
        }
    }
}

/// What the moby loop needs from outside (the engine): the animation, and the sequence bounding sphere the matrix
/// rebuild places.
pub trait MobyHost {
    /// `0x313420`: advance moby `m`'s animation one tick (the engine's animation player).
    fn advance(&mut self, _m: &Moby) {}
    /// Moby `m`'s animation state (`+0x40..+0x4c`: frames, sequences, blend, speed); `None`: not animated here.
    fn anim(&self, _m: &Moby) -> Option<AnimState> { None }
    /// `0x31b5f0(moby, seq, frame, blend)`: start sequence `seq` at `frame`, blended over `blend` ticks.
    fn set_anim(&mut self, _m: &Moby, _seq: u8, _frame: u8, _blend: u8) {}
    /// The frame count of the moby's class's sequence `seq` (its header's `+0x10`: `*(class + 0x48 + 4·seq) + 0x10`).
    fn seq_frames(&self, _m: &Moby, _seq: u8) -> Option<u8> { None }
    /// The camera's position (`0x1b8d40`).
    fn camera_pos(&self) -> V3 { [0.0; 3] }
    /// The camera's matrix (`0x1b8f70`): rows forward, left, up.
    fn camera_rows(&self) -> [V3; 3] { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
    /// The console's clock (`0x1256d8`, `sceCdReadClock` then `0x131a98` to local time): BCD — status, seconds,
    /// minutes, hours, 0, day, month, year. All 0 without one.
    fn clock(&self) -> [u8; 8] { [0; 8] }
    /// `+0x48`: the playback speed.
    fn set_anim_speed(&mut self, _m: &Moby, _speed: f32) {}
    /// `0x311880`: the moby's place in its sequence in the frames' time units (`+0x44` the blend between two keys of one
    /// sequence; else key A's time plus `t`).
    fn frame_time(&self, _m: &Moby) -> f32 { 0.0 }
    /// `0x312728(m, j)`: joint `j`'s frame in the world (rows, translation).
    fn joint_matrix(&self, _m: &Moby, _j: usize) -> Option<([V3; 3], V3)> { None }
    /// Joint `j` itself (not a joint list) posed (its keys blended, as `0x362640` reads the root's from `+0x58` /
    /// `+0x5c`), turned into the world as [`Self::joint_matrix`].
    fn bone_matrix(&self, _m: &Moby, _j: u8) -> Option<([V3; 3], V3)> { None }
    /// The position of joint `j` of moby `m` in the world (`0x3127c8`: the posed joint's translation · scale / 1024,
    /// turned by the rows, plus the position).
    fn joint(&self, _m: &Moby, _j: usize) -> Option<V3> { None }
    /// Ratchet's attachment matrix `k` (`0x18aa70 + 0x40·k`, `0x2aa1f0`: the attach points 0..6, 29, 30 of his class
    /// as `0x3175f8` evaluates them, in the world): rows and position.
    fn hero_attach(&self, _k: usize) -> Option<([V3; 3], V3)> { None }
    /// The current sequence's bounding sphere of moby `m` (class 0x48's sequence header 0x00, blended between the
    /// two sequences of a blend: the rebuild's `+0x42` / `+0x43` / `+0x44`), packed model units (×1024); `None`: the
    /// class has none (the sphere stays at the position).
    fn sequence_sphere(&self, _m: &Moby) -> Option<[f32; 4]> { None }
    /// `0x3605f0(index, mode, moby)`: play the moby's class sound `index` (mode 0 once, 4 looped); returns its
    /// handle (−1: none).
    fn play_sound(&mut self, _m: &Moby, _index: i32, _mode: i32) -> i32 { -1 }
    /// `0x360698(index, mode, moby, class)`: the same with sound `index` of another class's table.
    fn play_sound_of(&mut self, _m: &Moby, _class: i16, _index: i32, _mode: i32) -> i32 { -1 }
    /// `0x3602f0(handle)`: stop a sound; `0x3602a8(moby, handle)`: it still plays.
    fn stop_sound(&mut self, _handle: i32) {}
    fn sound_playing(&self, _handle: i32) -> bool { false }
    /// `0x384410(handle, v)` (L01 `0x356d98`): the playing sound's volume scale (`+0x10`, 0x400 = 1).
    fn set_sound_volume(&mut self, _handle: i32, _vol: i32) {}
    /// `0x384430(handle, pb)` (L00 `0x360a10`): the playing sound's pitch bend (`+0x14`).
    fn set_sound_bend(&mut self, _handle: i32, _pb: i32) {}
    /// The chunk switch's sound part (`0x3082e0(k, track)`: chunk `k`'s sound bank, the sounds and the music stopped,
    /// `track` started; crate::audio::chunk), through [`Ctx::switch_chunk`].
    fn switch_chunk_sound(&mut self, _k: i32, _track: i32) {}
    /// `0x335928(track, stinger)`: the music request (crate::audio::AudioSystem::music_request).
    fn music_request(&mut self, _track: i32, _stinger: i32) {}
    /// The low bytes of the current and the pending music track (`0x1a63f0`, `0x1a63e4`; 0xff none); None without
    /// the audio.
    fn music_tracks(&self) -> Option<(u8, u8)> { None }
    /// `0x367f58(index, flags, moby)`: the level sound table's def `index` below its split (crate::audio::level_sounds),
    /// on moby `m` (None: at the listener, 2-D); the slot or −1.
    fn play_level_sound(&mut self, _m: Option<&Moby>, _index: i32, _flags: u8) -> i32 { -1 }
    /// `0x367ff0(index, flags, moby)`: def split + `index` of the table.
    fn play_level_sound_after(&mut self, _m: Option<&Moby>, _index: i32, _flags: u8) -> i32 { -1 }
    /// The dialogue is free (`0x1a6410` = 0, `0x1a63cc` = −1; crate::audio::speech); without the audio always.
    fn speech_free(&self) -> bool { true }
    /// `0x1a63cc = id` when the dialogue is free (crate::audio::speech); whether it was taken (without the audio
    /// always, as if said).
    fn request_speech(&mut self, _id: i32) -> bool { true }
    /// The line asked for started and waits for its owner's go (`0x1a641a` = 3, its id `0x1a6414` below 6000;
    /// crate::audio::speech); without the audio always.
    fn speech_held(&self) -> bool { true }
    /// `0x2b6d28`: the held line let go (`0x1a641a` = 4).
    fn speech_go(&mut self) {}
    /// `0x1a641a = 5`: the line playing stopped.
    fn speech_stop(&mut self) {}
}

/// The level's mobys (`0x1b1e1c`, 0x100 bytes each) with the class table and the collision grid.
#[derive(Clone, Default)]
pub struct MobyWorld {
    /// The level load's pass ([`MobyWorld::load_pass`]) has run.
    pub loaded: bool,
    pub mobys: Vec<Moby>,
    classes: Vec<ClassInfo>,
    class_slots: std::collections::HashMap<i16, usize>,
    pub grid: MobyGrid,
    /// A rebuild moved a moby's sphere since the flag was last cleared (the engine's collision snapshot and poses
    /// follow then).
    pub changed: bool,
    /// The mobys created so far ([`Moby::serial`]).
    pub created: u32,
    /// The hit log (`0x1c3400`).
    pub hits: hits::HitLog,
    /// `0x2e7920`'s list: the mobys whose update registered their class's draw callback this tick, in that order
    /// (crate::fx runs them after the tick). A moby drawn as another's piece runs the piece's update and has none.
    pub draws: Vec<usize>,
    /// `0x2e7718`'s list, the frame's first (run by `0x2e7768` before the particles): the mobys that registered there
    /// this tick (crate::fx runs them before the second list).
    pub draws_first: Vec<usize>,
    /// `0x1b1e20`: the first created moby's slot. The placed mobys come before it, and a placed moby's slot is never
    /// taken again: deleted, it stays there (state 0xfd) with its pvars, as the group lists and links name it.
    pub first_created: usize,
    /// The moby instances' second word: the slots after the placed mobys for the created ones (`0x3012a0` lays them
    /// out; `0x1b1e24` is the last). 0: a world built without a level ([`MAX_MOBYS`] in all).
    pub spawnable: usize,
    /// `0x1b1948` as the last moby loop saw it (deletes stamp their slot with it).
    pub frame: i32,
    /// `RC_DEATH_LOG` (crate::moby::ai::death_log): the ticks since each enemy's death hit, by moby and its serial.
    pub death_watch: std::collections::HashMap<usize, (u32, u32)>,
    /// The moby groups (`0x1fa8a0`): runtime moby indices per group.
    pub groups: Vec<Vec<usize>>,
    /// The ties' and shrubs' world matrices (`0x1b249c` / `0x1b2380`, 0x40 each: rows, position) and their groups
    /// (`0x1a9014` / `0x1a901c`), for the carriers ([`attach`]).
    pub ties: Vec<[[f32; 4]; 4]>,
    pub shrubs: Vec<[[f32; 4]; 4]>,
    pub tie_groups: Vec<Vec<u16>>,
    pub shrub_groups: Vec<Vec<u16>>,
    /// The ties' o_class (the runtime tie's class byte `+0x1d` through `0x226880`).
    pub tie_classes: Vec<i32>,
    /// The ties' world bounding spheres (`$gp+0x34a4`, 0x20 each: centre, radius).
    pub tie_spheres: Vec<[f32; 4]>,
    /// The ties the level's objects recoloured since the engine last took them (`0x3701d0(tie, r, g, b)`: every
    /// colour the tie's vertices use becomes the one flat colour, each channel's low 2 bits dropped).
    pub tie_colours: Vec<(usize, [u8; 3])>,
    /// The carriers' members by carrier ([`attach`]), and the ties / shrubs a carrier moved since the engine last
    /// took them.
    pub attached: std::collections::HashMap<usize, attach::Carrier>,
    pub moved_ties: Vec<usize>,
    pub moved_shrubs: Vec<usize>,
    /// The ties hidden by the level's objects (the runtime tie's `+0x1e` bit 2), for the engine.
    pub hidden_ties: std::collections::HashSet<usize>,
    /// The mobys' shared words (gameplay section 21, live after the pvar data): the pvar words listed in its pairs
    /// hold an offset here ([`MobyWorld::shared_i`]).
    pub shared: Vec<u8>,
    /// The nanotech clusters' globals (classes::nanotech).
    pub nanotech: classes::nanotech::Globals,
    /// The Gravity Bomb's blast effect (classes::gravity_bomb).
    pub gravity_bomb: classes::gravity_bomb::Effect,
    /// The Spiderbot's blast sphere: its mesh and wobbles (classes::spiderbot::draw_blast).
    pub spiderbot: classes::spiderbot::Blast,
    /// The Chopper's trail slots (classes::chopper).
    pub chopper: classes::chopper::Pool,
    /// The Pulse Rifle's records in the trail slots' memory and its beams' next (classes::pulse_rifle).
    pub pulse: classes::pulse_rifle::Mem,
    /// The liquid grid's unit: its records, buffers and clock (crate::water::grid).
    pub liquid: crate::water::grid::Grid,
    /// Todano's mesh water's meshes as they wave (crate::water::mesh).
    pub water_mesh: crate::water::mesh::Meshes,
    /// Barlow's ripple water's tables (crate::water::ripple), read by the engine at the level's start.
    pub water_ripple: Option<std::sync::Arc<crate::water::ripple::Tables>>,
    /// The quad fountains' tables, clock and pool (crate::fx::fountain; the engine sets the tables at the level's start).
    pub fountain: crate::fx::fountain::Fountains,
    /// The Minirocket Tube's rockets' trail slots (classes::minirocket).
    pub rockets: classes::minirocket::Trails,
    /// The RYNO II's missiles' trail slots (classes::ryno).
    pub ryno: classes::ryno::Trails,
    /// The Vaporizer's records in the trail slots' memory, its beams' next and its trails' scroll (classes::vaporizer).
    pub vapor: classes::vaporizer::Mem,
    /// The Mini-Turret Glove's turrets' table and shots (classes::turret).
    pub turret: classes::turret::Mem,
    /// The Lava Gun's stream and burning pools (classes::lava_gun).
    pub lava: classes::lava_gun::Mem,
    /// The Plasma Coil's balls, rays and arcs and its hand's arcs (classes::plasma_coil).
    pub coil: classes::plasma_coil::Mem,
    /// The Hoverbomb Gun's empty latch (classes::hoverbomb).
    pub hoverbomb: classes::hoverbomb::Mem,
    /// The Shield Charger's shield, its orbs, arcs and comets (classes::shield).
    pub shield: classes::shield::Mem,
    /// The Clank Zapper's on flag, target, wait, charges and strands (classes::zapper).
    pub zapper: classes::zapper::Mem,
    /// The Mini-Nuke's cloud: its group, smoke records, cap slots, scrolls and meshes (classes::mini_nuke).
    pub nuke: classes::mini_nuke::Mem,
    /// The Bouncer's cooldown (classes::bouncer).
    pub bouncer: classes::bouncer::Mem,
    /// The Zodiac's arcs (`0x25a8a0`, classes::zodiac).
    pub zodiac: classes::zodiac::Arcs,
    /// The Sheepinator's globals: its light, loop sound, beam and the flock (classes::sheepinator).
    pub sheep: classes::sheepinator::Mem,
    /// The Thermanator's hot shots' flames and puffs (classes::thermanator).
    pub therm: classes::thermanator::Mem,
    /// The talking NPCs' level globals (talk).
    pub talk: talk::Mem,
    /// The camera's rows (`0x1b8f70`: forward, left, up) as the last moby loop saw them, for the particles that read
    /// the view matrix `0x1b8c00` ([`MobyWorld::view_x`]).
    pub cam_rows: [V3; 3],
    /// The targets' claims (`0x2312c0`, claims): the Seeker Gun's missiles' picks.
    pub claims: claims::Claims,
    /// The hand item's glows of this tick (`0x2a7e60`'s queue `0x18bea0`, drawn by Ratchet's first-list callback
    /// `0x2a7ac8`; crate::hero::items::hand_glow fills it, crate::fx::callbacks draws it).
    pub hero_glows: Vec<crate::fx::HeroGlow>,
    /// The frame's additive full-screen fills (`0x2e8810` under ALPHA 0x48, GS RGBA) the draw callbacks asked for
    /// (crate::fx::callbacks clears them; the engine draws them under the HUD): the Blitz Gun's screen flash.
    pub screen_fills: Vec<u32>,
    /// The frame's blended full-screen fills (`0x303d60` = L00 `0x2fc158` under ALPHA 0x44, GS RGBA: the colour over the
    /// frame by its alpha) the draw callbacks asked for, cleared and drawn as [`Self::screen_fills`]: the prison's
    /// dark (crate::moby::classes::level14::guard).
    pub screen_tints: Vec<u32>,
    /// The quads the updates send straight to the GS (`0x2eb998` called from an update, not a draw callback: the
    /// Meteor Gun's scorches, crate::moby::classes::meteor), drawn with the frame's callbacks (crate::fx::callbacks
    /// takes them).
    pub update_quads: Vec<crate::fx::FxQuad>,
    /// The frame's blob shadows (`0x1be840`, crate::shadows), asked for by the updates and drawn with crate::fx's quads.
    pub shadows: crate::shadows::Shadows,
    /// The dying mobys' fades and their manager (crate::moby::classes::death_fade).
    pub fades: Vec<classes::death_fade::Fade>,
    pub fade_manager: Option<usize>,
    /// The weather's globals (classes::weather).
    pub weather: classes::weather::Weather,
    /// Maktar's globals (classes::maktar::Globals).
    pub maktar: classes::maktar::Globals,
    /// Endako's globals (classes::endako_c::Globals).
    pub endako: classes::endako_c::Globals,
    /// Level 6's globals (classes::level06::Globals).
    pub level06: classes::level06::Globals,
    /// Level 7's globals (classes::level07::boss::Globals).
    pub level07: classes::level07::boss::Globals,
    /// Level 7's convoy's globals (classes::level07::train::Globals).
    pub convoy: classes::level07::train::Globals,
    /// The gravity frames' trackers (`0x2319e0`, crate::gravity::track).
    pub trackers: crate::gravity::Trackers,
    /// Level 11's globals (classes::level11::Globals).
    pub level11: classes::level11::Globals,
    /// Level 12's globals (classes::level12::Globals).
    pub level12: classes::level12::Globals,
    /// The hoverbike races' words (classes::race::Globals; levels 4 and 11).
    pub race: classes::race::Globals,
    /// Level 18's director's globals (classes::level18::director::Globals).
    pub level18: classes::level18::director::Globals,
    /// The camera's look target records `0x1b3490` (Tabora's hovership levels; classes::look_targets).
    pub look_targets: classes::look_targets::Targets,
    /// Level 19's globals (classes::level19::Globals).
    pub level19: classes::level19::Globals,
    /// Level 20's boss's globals (classes::level20::boss::Globals).
    pub level20: classes::level20::boss::Globals,
    /// Level 22's fight's globals (classes::level22::Globals).
    pub level22: classes::level22::Globals,
    /// Level 23's fight's words (classes::level23::Globals).
    pub level23: classes::level23::Globals,
    /// Level 16's swinging bridges' swing (classes::level16::drawbridge::Globals).
    pub drawbridge: classes::level16::drawbridge::Globals,
    /// Level 16's boss's words (classes::level16::boss::Globals).
    pub snivelak: classes::level16::boss::Globals,
    /// `0x1a9048`: the flock members shot on this level (classes::flock; read by 0x12ca, classes::flock::update_12ca).
    pub flock_kills: i32,
    /// Hrugis's cloud glints' points (L10 `0x26ce20`, 1056 of them; classes::level10::glints).
    pub glints10: Vec<V3>,
    /// Level 14's electric strands (classes::level14::fence::Globals).
    pub fence14: classes::level14::fence::Globals,
    /// The sinking pits' samples and grids (classes::sinking_pit::Globals).
    pub pit: classes::sinking_pit::Globals,
    /// The electric fences' state (L11 `$gp+0x3600..`; classes::electric_fence).
    pub fence: classes::electric_fence::Fence,
    /// The orbit pickups' class words (classes::orbit_pickups).
    pub orbit_pickups: classes::orbit_pickups::Words,
    /// Level 14's energy field's rays (classes::level14::energy::Globals).
    pub energy14: classes::level14::energy::Globals,
    /// Level 26's veil's quads (classes::level26::veil::Mesh), read by the engine at the level's start.
    pub veil26: Option<std::sync::Arc<classes::level26::veil::Mesh>>,
    /// The 64 tie texture matrices' ST offsets (`$gp−0x1ba0`, L09 `0x1ad450`: each 0x40 bytes, `+0x30` / `+0x34`; the
    /// identity at the level's start, `0x3692c8`; empty: all 0), scrolled by classes::tex_scroll. The engine's tie
    /// renderer moves the STs of the packets that use one (rc_formats::tie::TiePacket::tex_matrix).
    pub tex_matrices: Vec<[f32; 2]>,
    /// The classes' texture scrolls (`0x310838(class, ds, dt)`, L20 `0x326a20`: every ST of the class's packets moved
    /// by (ds, dt) in 1/4096, wrapping as u16), by class: `s | t << 16`. The engine adds them to the class's STs.
    pub class_scroll: std::collections::HashMap<i16, u32>,
    /// The point lights (`0x1c6ec0`), owned by the explosion lights (classes::light); the engine lights the world and
    /// the mobys with them.
    pub point_lights: crate::point_lights::PointLights,
    /// The arc beams' slot table (crate::fx::beams: Tabora's `0x1b39a0..`, Dobbo's `0x1b35e0..`).
    pub beams: crate::fx::beams::Beams,
    /// What `0x3228f8` reads of Ratchet's hand (crate::upgrades::hitter_item), kept by the item pass.
    pub hitters: crate::upgrades::Hitters,
    /// The weapon mods' tables and arcs (weapon_mods: Acid `0x253330`, Shock `0x2565a0`, the arcs `0x256b40`).
    pub mods: weapon_mods::Mods,
    /// The Heavy Lancer's shots' trail bank and ribbon phase (`$gp+0x2440` / `$gp+0x2444`, classes::heavy_shot).
    pub heavy_shot: classes::heavy_shot::Globals,
}

/// The instance data the static spawn reads besides the records (gameplay sections 20, 22..25).
#[derive(Clone, Debug, Default)]
pub struct SpawnData {
    pub pvars: Vec<Vec<u8>>,
    /// `(pvar index, offset)`: a moby record index there becomes the runtime moby's (−1: did not spawn).
    pub links: Vec<(usize, usize)>,
    /// `(pvar index, offset)`: a pointer relative to its own block (kept relative here: the classes read offsets).
    pub fixups: Vec<(usize, usize)>,
    /// The shared words and `(pvar index, pvar offset, offset in them)` (section 21: the pointer there is kept as
    /// the offset).
    pub shared: Vec<u8>,
    pub shared_ptrs: Vec<(usize, usize, usize)>,
    pub groups: Vec<Vec<u16>>,
    /// The ties' and shrubs' matrices and groups ([`MobyWorld::ties`]).
    pub ties: Vec<[[f32; 4]; 4]>,
    pub shrubs: Vec<[[f32; 4]; 4]>,
    pub tie_groups: Vec<Vec<u16>>,
    pub shrub_groups: Vec<Vec<u16>>,
    pub tie_classes: Vec<i32>,
    pub tie_spheres: Vec<[f32; 4]>,
    /// The created mobys' slots ([`MobyWorld::spawnable`]).
    pub spawnable: usize,
}

impl MobyWorld {
    /// The class table from the level's classes in core-index order (slot = that order).
    pub fn new(mut classes: Vec<ClassInfo>) -> MobyWorld {
        let mut class_slots = std::collections::HashMap::with_capacity(classes.len());
        for (i, c) in classes.iter_mut().enumerate() {
            c.slot = i.min(CLASS_SLOTS - 1) as u8;
            class_slots.entry(c.o_class).or_insert(i);
        }
        MobyWorld { mobys: Vec::new(), classes, class_slots, grid: MobyGrid::new(), changed: true, hits: Default::default(), groups: Vec::new(), ..Default::default() }
    }

    pub fn class(&self, o_class: i16) -> Option<&ClassInfo> { self.class_slots.get(&o_class).map(|&i| &self.classes[i]) }

    fn class_mut(&mut self, o_class: i16) -> Option<&mut ClassInfo> {
        let &slot = self.class_slots.get(&o_class)?;
        Some(&mut self.classes[slot])
    }

    pub(crate) fn set_class_kind(&mut self, o_class: i16, kind: i16) {
        if let Some(c) = self.class_mut(o_class) { c.kind = kind; }
    }

    /// The loader's static spawn (`0x3012a0`, the moby instance loop): per record, `InitMobyInstance` with its
    /// class, then uid `+0xb2` (word 4), mission `+0xb0` (word 1), sub-index `+0xb1` (word 2's low nibble, | 0x80
    /// without spawn flags), the scale (class × instance), draw and update distances, position, Euler angles, group,
    /// the mode bits of the record (also OR'd into the class's), and the matrix rebuild when the class is loaded.
    /// `instance(i)` is the engine's placed-instance index of record `i`.
    pub fn spawn_static(&mut self, records: &[PlacedMoby], data: &SpawnData, host: &dyn MobyHost, rules: &mut SpawnRules) {
        // Which records spawn (the rules of `0x3012a0`), and the record index → runtime moby (`0x1fb5e0`).
        let mut map = vec![-1i32; records.len()];
        let mut alt = vec![false; records.len()];
        let mut n = self.mobys.len() as i32;
        for (i, r) in records.iter().enumerate() {
            let (skip, use_alt) = rules.test(r);
            alt[i] = use_alt;
            if skip { continue; }
            map[i] = n;
            n += 1;
        }
        for (i, r) in records.iter().enumerate() {
            if map[i] < 0 { continue; }
            let b = &r.base;
            let class = self.class(b.o_class as i16).cloned();
            let mut m = Moby::init(self.mobys.len(), b.o_class as i16, class.as_ref());
            // `0x3035c8`: a placed moby's shine distance 8.
            if m.shine != 0 { m.shine = 8; }
            m.uid = r.extra[0] as i16;
            (m.bolts, m.xp) = if alt[i] { (r.extra[2] as i16, b.unknown_10 as i16) } else { (r.extra[1] as i16, r.extra[3] as i16) };
            m.mission = b.unknown_4 as u8;
            m.sub_index = (b.spawn_flags & 0xf) as u8 | if b.spawn_id == 0 { 0x80 } else { 0 };
            if let Some(c) = &class { m.scale = c.scale * b.scale; }
            m.draw_dist = b.draw_distance as i16;
            m.update_dist = b.update_distance as u8;
            m.pos = b.position;
            // Rooted (word 0x17): on the ground below (`0x31ce20(0.5, pos)`) + the word 0x18.
            if b.is_rooted != 0 {
                if let Some(z) = (rules.ground)(m.pos) { if 0.0 < z { m.pos[2] = z + b.rooted_distance; } }
            }
            m.rot = b.rotation;
            m.group = b.group as i8;
            // `0x30d810` (L08; the loop's `*(u16 *)(class + 0x44) |= record[0x1c]`): the record's mode bits go into
            // its class's header too, so the class's later mobys (`InitMobyInstance` reads `+0x44`: the created and
            // the thrown, as crate::moby::classes::mortar's) carry them — the framework's 0x20 among them.
            if let Some(c) = self.class_mut(b.o_class as i16) { c.mode |= b.mode_bits as u16; }
            m.mode |= b.mode_bits as u16;
            (m.light, m.ambient) = (b.light_word(), b.ambient_rgb());
            m.instance = Some(i);
            // `+0x68`: the record's pvar block (word 0x1a), its moby links made runtime indices.
            if b.o_class != 0 {
                if let Some(block) = usize::try_from(b.pvar_index).ok().and_then(|k| data.pvars.get(k)) {
                    let mut pv = block.clone();
                    for &(k, off) in &data.links {
                        if k as i32 != b.pvar_index || off + 4 > pv.len() { continue; }
                        let rec = i32::from_le_bytes([pv[off], pv[off + 1], pv[off + 2], pv[off + 3]]);
                        if rec >= 0 {
                            let to = map.get(rec as usize).copied().unwrap_or(-1);
                            pv[off..off + 4].copy_from_slice(&to.to_le_bytes());
                        }
                    }
                    // The shared words' pointers (section 21): their offset into `self.shared`.
                    for &(k, off, to) in &data.shared_ptrs {
                        if k as i32 == b.pvar_index && off + 4 <= pv.len() { pv[off..off + 4].copy_from_slice(&(to as i32).to_le_bytes()); }
                    }
                    m.pvars = pv;
                    m.pvar_index = b.pvar_index;
                }
            }
            self.mobys.push(m);
            let id = self.mobys.len() - 1;
            if class.is_some() { self.rebuild(id, host); }
        }
        self.first_created = self.mobys.len();
        self.spawnable = data.spawnable;
        // `0x302abc`: on a level (`0x1a79f8` ≥ 0) each record's talk slot (word 0x74) lists its moby (talk::register).
        if 0 <= rules.game.level {
            for (i, r) in records.iter().enumerate() {
                let k = r.base.talk_slot();
                if let (true, Ok(id)) = (k != -1, usize::try_from(map[i])) { talk::register(self, rules.game, id, k); }
            }
        }
        // A respawn's checkpoint restore (`0x359d58` after `0x3012a0`): the state log back into the mobys.
        if !rules.fresh { crate::save::replay_log(&rules.game.state_log, self); }
        self.groups = data.groups.iter().map(|g| g.iter().filter_map(|&r| map.get(r as usize).and_then(|&x| usize::try_from(x).ok())).collect()).collect();
        self.ties = data.ties.clone();
        self.shrubs = data.shrubs.clone();
        self.tie_groups = data.tie_groups.clone();
        self.shrub_groups = data.shrub_groups.clone();
        self.tie_classes = data.tie_classes.clone();
        self.tie_spheres = data.tie_spheres.clone();
        self.shared = data.shared.clone();
    }

    /// The shared word a pvar pointer of section 21 names (its offset, [`SpawnData::shared_ptrs`]); 0 out of range.
    pub fn shared_i(&self, off: i32) -> i32 {
        usize::try_from(off).ok().and_then(|o| self.shared.get(o..o + 4)).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn set_shared_i(&mut self, off: i32, v: i32) {
        if let Some(b) = usize::try_from(off).ok().and_then(|o| self.shared.get_mut(o..o + 4)) { b.copy_from_slice(&v.to_le_bytes()); }
    }

    /// `CreateMoby(o_class)` `0x311320`: past the placed mobys, the first slot free (state 0xfe) for two frames, else
    /// a new one at the end; initialised, with zeroed pvars.
    pub fn create(&mut self, o_class: i16) -> usize {
        let class = self.class(o_class).cloned();
        let start = self.first_created.min(self.mobys.len());
        let frame = self.frame;
        let id = self.mobys[start..].iter().position(|m| m.state == 0xfe && m.freed_at <= frame).map_or(self.mobys.len(), |k| start + k);
        let mut m = Moby::init(id, o_class, class.as_ref());
        m.pvars = vec![0; PVAR_BYTES];
        self.created += 1;
        m.serial = self.created;
        if id == self.mobys.len() { self.mobys.push(m) } else { self.mobys[id] = m }
        id
    }

    /// The target list (`0x1fac60`): the run list's mobys with mode 0x1000, in run order.
    pub fn targets(&self, cam: V3) -> Vec<crate::hero::melee::Target> {
        self.run_list_with_mode(cam, mode::TARGET)
            .into_iter()
            .map(|i| {
                let m = &self.mobys[i];
                let kind = self.class(m.o_class).map_or(0, |c| c.kind);
                let look = (m.mode & ai::AI != 0).then(|| { let h = ai::health(m); [m.pv_b(h + 0x28), m.pv_b(h + 0x29), m.pv_b(h + 0x2a)] });
                crate::hero::melee::Target { id: i, pos: m.pos, up: m.rows[2], crate_like: (500..=540).contains(&m.o_class), kind, look }
            })
            .collect()
    }

    /// `0x313718`: the run list for the camera at `cam`. Walk the mobys to the end; skip deleted ones and mode 2. A
    /// moby is active when it was drawn last frame, its update distance is 0xff, or the camera is within it
    /// (`d² − dx² − dy² − dz² ≥ 0`). An active moby of a group flags the group instead (every member is added after
    /// the walk; the port has no groups yet). The additions go to per-slot lists, chained in slot order.
    pub fn run_list(&self, cam: V3) -> Vec<usize> {
        self.run_list_with_mode(cam, 0)
    }

    fn run_list_with_mode(&self, cam: V3, required: u16) -> Vec<usize> {
        thread_local! {
            static SLOTS: std::cell::RefCell<Vec<Vec<usize>>> =
                std::cell::RefCell::new(vec![Vec::new(); CLASS_SLOTS]);
        }
        SLOTS.with_borrow_mut(|slots| {
            for slot in slots.iter_mut() { slot.clear(); }
            self.fill_run_slots(cam, required, slots);
            slots.concat()
        })
    }

    fn fill_run_slots(&self, cam: V3, required: u16, slots: &mut [Vec<usize>]) {
        let mut flagged = vec![false; self.groups.len()];
        for m in &self.mobys {
            if m.state == 0xff { break; }
            if m.state >= 0x80 || m.mode & mode::NO_UPDATE != 0 { continue; }
            // A member can activate a group even when it does not itself match the filter.
            if m.group < 0 && m.mode & required != required { continue; }
            if m.drawn == 0 && m.update_dist != 0xff {
                let d = m.update_dist as f32;
                let [dx, dy, dz] = [m.pos[0] - cam[0], m.pos[1] - cam[1], m.pos[2] - cam[2]];
                let near = ((d * d - dx * dx) - dy * dy) - dz * dz >= 0.0;
                if !near { continue; }
            }
            match usize::try_from(m.group) {
                Ok(g) => if let Some(f) = flagged.get_mut(g) { *f = true },
                Err(_) => slots[m.slot as usize].push(m.index),
            }
        }
        // The flagged groups' members (state < 0x80, not mode 2), in group order.
        for (g, members) in self.groups.iter().enumerate() {
            if !flagged[g] { continue; }
            for &i in members {
                let m = &self.mobys[i];
                if m.state < 0x80 && m.mode & mode::NO_UPDATE == 0 && m.mode & required == required {
                    slots[m.slot as usize].push(i);
                }
            }
        }
    }

    /// `0x32e398`: one tick of the moby loop over the run list for the camera at `cam`. Each moby still alive when
    /// reached: the animation advance (unless mode 0x40), its update (if it has one), the matrix rebuild (unless
    /// mode 4). Mobys created during the loop wait a tick.
    pub fn tick(&mut self, cam: V3, ctx: &mut Ctx) {
        self.frame = ctx.game.frame;
        self.cam_rows = ctx.host.camera_rows();
        if !self.loaded {
            self.loaded = true;
            self.load_pass(ctx);
        }
        self.draws.clear();
        self.draws_first.clear();
        self.shadows.clear();
        for id in self.run_list(cam) {
            if self.mobys[id].state >= 0x80 { continue; }
            if self.mobys[id].mode & mode::NO_ADVANCE == 0 { ctx.host.advance(&self.mobys[id]); }
            if let Some(f) = self.mobys[id].update { f(self, id, ctx); }
            if self.mobys[id].mode & mode::NO_MATRIX == 0 { self.rebuild(id, &*ctx.host); }
        }
        // The weapon mods' managers 0x0d04 / 0x1136 (weapon_mods: no mobys of their own here).
        weapon_mods::tick(self, ctx);
        if ai::death_log() { self.watch_deaths(ctx); }
    }

    /// `RC_DEATH_LOG`: an enemy still about 300 ticks after its death hit (crate::moby::ai::take_damage adds it) is
    /// dumped once — a death that never ends; one that went is forgotten.
    fn watch_deaths(&mut self, ctx: &Ctx) {
        let mobys = &self.mobys;
        self.death_watch.retain(|i, (serial, _)| mobys.get(*i).is_some_and(|m| m.state < 0x80 && m.serial == *serial));
        let ids: Vec<usize> = self.death_watch.keys().copied().collect();
        for i in ids {
            let n = { let e = self.death_watch.get_mut(&i).unwrap(); e.1 += 1; e.1 };
            if n == 300 { println!("death stuck tick {}: 300 ticks after its death hit: {}", ctx.game.frame, ai::death_line(self, i, ctx)); }
        }
    }

    /// `0x32e290` (the level load, `0x30534c`): every moby to the end of the table, alive and not mode 2, once in table
    /// order — its animation advance (unless mode 0x40), its update, its matrix rebuild (unless mode 4) — whatever its
    /// distance: the first updates of the mobys the run list would never reach (Aranos's mountains 0x0c4c, a group
    /// out of sight, wake here and stay awake). Run before the first tick's loop.
    pub fn load_pass(&mut self, ctx: &mut Ctx) {
        let list: Vec<usize> = self.mobys.iter().take_while(|m| m.state != 0xff).filter(|m| m.state < 0x80 && m.mode & mode::NO_UPDATE == 0).map(|m| m.index).collect();
        for id in list {
            if self.mobys[id].state >= 0x80 { continue; }
            if self.mobys[id].mode & mode::NO_ADVANCE == 0 { ctx.host.advance(&self.mobys[id]); }
            if let Some(f) = self.mobys[id].update { f(self, id, ctx); }
            if self.mobys[id].mode & mode::NO_MATRIX == 0 { self.rebuild(id, &*ctx.host); }
        }
    }

    /// `0x2e7920(callback, moby)`: the moby's draw callback runs after this tick (crate::fx).
    pub fn register_draw(&mut self, id: usize) { self.draws.push(id); }

    /// `0x310838(class, ds, dt)`: class `o_class`'s texture scroll moved ([`MobyWorld::class_scroll`]).
    pub fn scroll_class(&mut self, o_class: i16, ds: i32, dt: i32) {
        let w = self.class_scroll.entry(o_class).or_insert(0);
        let (s, t) = ((*w as u16).wrapping_add(ds as u16), ((*w >> 16) as u16).wrapping_add(dt as u16));
        *w = s as u32 | (t as u32) << 16;
    }

    /// The view matrix's first row (`0x1b8c00`, built by `0x2e4818` from the camera's rows: −left.x, −up.x, forward.x).
    pub fn view_x(&self) -> V3 { [-self.cam_rows[1][0], -self.cam_rows[2][0], self.cam_rows[0][0]] }
    /// `0x2e7718(callback, moby)`: the moby's callback on the frame's first list (before the particles; crate::fx).
    pub fn register_draw_first(&mut self, id: usize) { self.draws_first.push(id); }

    /// `0x1b1d40` (counted by `0x311290` each frame): the free slots of the created mobys' pool, from the first one
    /// to the one before the last (`0x1b1e24`): those never used and those deleted (state 0xfe) at least two frames
    /// ago.
    pub fn free_slots(&self) -> usize {
        let frame = self.frame;
        let used = self.mobys.iter().skip(self.first_created).filter(|m| m.state != 0xfe || frame < m.freed_at).count();
        if self.spawnable == 0 { return MAX_MOBYS.saturating_sub(self.first_created + used); }
        (self.spawnable - 1).saturating_sub(used)
    }

    /// Adds a class the level's table does not have (the gadget classes `0x306018` loads), with the next slot.
    pub fn add_class(&mut self, mut c: ClassInfo) {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.class_slots.entry(c.o_class) {
            let slot = self.classes.len();
            entry.insert(slot);
            c.slot = slot.min(CLASS_SLOTS - 1) as u8;
            self.classes.push(c);
        }
    }

    /// `DeleteMoby` `0x311688`: state 0xfd for a placed moby (gone for good), 0xfe for a created one (free from two
    /// frames on), out of the grid.
    pub fn delete(&mut self, id: usize) {
        let placed = id < self.first_created;
        let frame = self.frame;
        let Some(m) = self.mobys.get_mut(id) else { return };
        m.state = if placed { 0xfd } else { 0xfe };
        m.freed_at = frame + 2;
        let old = m.grid_rect;
        m.grid_rect = GRID_NONE;
        self.grid.update(id as u16, old, GRID_NONE);
        self.changed = true;
    }

    /// `0x32a748(m, owner)`: moby `id` updated and drawn from any distance (0xff), drawn; with an owner, its owner
    /// (`+0xb8`), the owner's place, angles and light words (`+0x38`: the light and the ambient), its matrix rebuilt
    /// (`0x313dc0`); its mode's low three bits cleared.
    pub fn adopt(&mut self, id: usize, owner: Option<usize>, host: &dyn MobyHost) {
        let m = &mut self.mobys[id];
        (m.update_dist, m.draw_dist, m.drawn) = (0xff, 0xff, 1);
        if let Some(o) = owner {
            let (pos, rot, light, ambient) = { let o = &self.mobys[o]; (o.pos, o.rot, o.light, o.ambient) };
            let m = &mut self.mobys[id];
            (m.parent, m.pos, m.rot, m.light, m.ambient) = (Some(o), pos, rot, light, ambient);
            self.rebuild(id, host);
        }
        self.mobys[id].mode &= 0xfff8;
    }

    /// `0x2de878(a, b, flags, 0, ignore)` from the moby loop: the line against the world and the mobys as they are now
    /// (crate::collision::coll_line_live).
    pub fn coll_line(&self, ctx: &Ctx, a: V3, b: V3, flags: u32, ignore: Option<usize>) -> Option<crate::collision::CollOutput> {
        let live = |i: usize| self.mobys.get(i).is_some_and(|m| m.state < 0x80 && m.has_collision);
        crate::collision::coll_line_live(ctx.coll?, ctx.scene, a, b, crate::collision::QueryFlags(flags), ignore, &live)
    }

    /// `0x31c970(group, v)` (L01 `0x3127b8`): every member of the group (the list `0x1fa8a0[group]`) gets its timer byte
    /// `+0xbc` = `v`; no group (−1 or unknown) does nothing.
    pub fn poke_group(&mut self, group: i32, v: u8) {
        let Some(members) = usize::try_from(group).ok().and_then(|g| self.groups.get(g)) else { return };
        for &i in members {
            if let Some(m) = self.mobys.get_mut(i) { m.timer = v; }
        }
    }

    /// `0x31cac0(&out, m, any, dead)`: the next member after `id` in its group's list (`0x1fa8a0[+0x21]`): with `any`
    /// clear the next live one (a dead one, state ≥ 0x80, skipped); with `any` the next one, or with `dead` too the next
    /// dead one; `None` at the list's end (or with `dead` but not `any`, which takes none). The game caches the last
    /// member and the list cursor (`0x1b2000` / `0x1b1ff8`) so a loop walks the list once; this walks it from `id`.
    pub fn next_in_group(&self, id: usize, any: bool, dead: bool) -> Option<usize> {
        let g = usize::try_from(self.mobys.get(id)?.group).ok()?;
        let list = self.groups.get(g)?;
        let at = list.iter().position(|&i| i == id)?;
        list[at + 1..].iter().copied().find(|&i| {
            let gone = self.mobys.get(i).is_none_or(|m| 0x80 <= m.state);
            match (any, dead) {
                (false, false) => !gone,
                (true, false) => true,
                (true, true) => gone,
                (false, true) => false,
            }
        })
    }

    /// `0x313dc0`: rows from the Euler angles (unless mode 0x100; mode 0x8000 mirrors the second row), the bounding
    /// sphere = position · 1024 + rows · (the sequence's sphere · scale), radius · scale; the rebuild count; and,
    /// with a collision blob, the grid rectangle from the sphere (`0x313ae0` when it changed and is on the grid).
    pub fn rebuild(&mut self, id: usize, host: &dyn MobyHost) {
        let sphere = host.sequence_sphere(&self.mobys[id]);
        let m = &mut self.mobys[id];
        if m.state >= 0x80 { return; }
        if m.mode & mode::KEEP_ROWS == 0 {
            let key = m.rot.map(f32::to_bits);
            let rows = match m.rotation_cache {
                Some((prior, rows)) if prior == key => rows,
                _ => {
                    let rows = rc_formats::moby_light::rotation_rows(m.rot).map(|row|
                        [f32::from_bits(row[0]), f32::from_bits(row[1]), f32::from_bits(row[2])]);
                    m.rotation_cache = Some((key, rows));
                    rows
                }
            };
            m.rows = rows;
            if m.mode & mode::MIRROR != 0 { m.rows[1] = scale(m.rows[1], -1.0); }
        }
        let s = sphere.unwrap_or([0.0; 4]);
        let local = [s[0] * m.scale, s[1] * m.scale, s[2] * m.scale];
        let c = add(add(add(scale(m.rows[0], local[0]), scale(m.rows[1], local[1])), scale(m.rows[2], local[2])), scale(m.pos, 1024.0));
        let b = [c[0], c[1], c[2], s[3] * m.scale];
        let moved = b != m.bsphere;
        m.bsphere = b;
        m.rebuilds = m.rebuilds.wrapping_add(1);
        if m.has_collision {
            let new = MobyGrid::rect_for(m.bsphere.map(f32::to_bits));
            if new != m.grid_rect && new & 0xc0c0 == 0 {
                self.grid.update(m.index as u16, m.grid_rect, new);
                m.grid_rect = new;
            }
        }
        self.changed |= moved;
    }
}
