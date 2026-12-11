//! Going Commando's mobys in the engine (rc_game::moby): the moby world made from the loaded level (classes, the
//! static spawn), the host the moby loop and the class updates call (the animation states: crate::moby_anim's for
//! the placed instances, a store of their own for the mobys the game creates; joint positions; Ratchet's attachment
//! points), the moby scene the collision queries test (the moby pass of rc_game's kernels, which is R&C2's), and the
//! draw of the created mobys (crate::moby_render's extra instances). Built and ticked by crate::play
//! (docs/plan/bringup.md §6.6).

use crate::moby_anim::MobyAnim;
use crate::moby_render::{self, ExtraMobys, LevelMobys, MobyMaterial, MobyOcclusion};
use bevy::prelude::*;
use crate::vertex_data::ShaderBuffer;
use rc_formats::moby_anim::{self, AnimState, MobyAnimClass, MobyFrame};
use rc_formats::moby_collision::MobyCollision;
use rc_game::collision::mobys::{pose_joints, CollMoby, MobyGrid, MobyScene, MobySource, PoseCache};
use rc_game::hero::physics::V3;
use rc_game::moby::{ClassInfo, Moby, MobyHost, MobyWorld};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Ratchet's joint lists `0x2aa1f0` evaluates (the nine words at `0x1a7f68`); attachment `k` is list `HERO_LISTS[k]`.
pub const HERO_LISTS: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 29, 30];
/// Palette slots per created moby (joints; the largest gadget class has fewer).
const SLOT_JOINTS: u32 = 96;
/// Created mobys drawn at once.
const DRAW_SLOTS: usize = 128;

/// A created moby's animation (the placed instances' are crate::moby_anim's).
pub struct Created {
    pub class: usize,
    pub state: AnimState,
    pub snapshot: Option<MobyFrame>,
    /// The moby's `serial` it belongs to: a record of a deleted moby is not the next one's in that slot (`CreateMoby`
    /// starts its animation afresh, `0x311418`).
    pub serial: u32,
}

/// The moby world of the level and what its collision and draw need.
pub struct Mobys {
    pub world: MobyWorld,
    /// The mobys MobyProc deferred as shadow casters this tick (crate::shadow_render): their draws after the shadow
    /// pass.
    pub shadow_casters: std::collections::HashSet<usize>,
    /// Their volumes (crate::shadow_render, Bevy axes), copied into its resource each frame.
    pub shadow_tris: Arc<Vec<[f32; 3]>>,
    pub coll: Arc<HashMap<i16, MobyCollision>>,
    pub cache: Arc<Mutex<PoseCache>>,
    /// Ratchet's moby (the class-0 instance): the queries ignore it.
    pub hero_moby: Option<usize>,
    /// The collision snapshot of the last rebuild (when a moby moved) and the grid it was taken with.
    pub snap: Option<Snapshot>,
    /// Static Museum exhibit geometry for follow-camera clearance only.
    pub follow_obstacles: Vec<rc_game::camera::FollowObstacle>,
    /// Created mobys by moby index.
    pub created: HashMap<usize, Created>,
    /// Created mobys posed from another's joints (Ratchet's worn items: [`Mobys::skin_worn`]): their palettes.
    pub skinned: HashMap<usize, Vec<moby_anim::Rows>>,
    /// The ship's canopy (`rc_game::canopy`, from the level overlay) and this tick's for the draw.
    pub canopy: Option<rc_game::canopy::Canopy>,
    pub canopy_frame: Option<rc_game::canopy::CanopyFrame>,
    /// The mobys' loop-sound voice slots (`+0x6d`, [`HostSound::loops`]).
    pub loop_slots: HashMap<usize, u8>,
    /// Ratchet's joint lists (chains) for his attachment points, and the joint each list's modifiers act on
    /// (`rc_formats::moby_anim::list_target`; 0xff none).
    pub hero_chains: Vec<Vec<u8>>,
    pub hero_targets: Vec<u8>,
    /// The second byte lists of his joint lists (a pose layer's joints, `0x311e10(moby, list)`).
    pub hero_seconds: Vec<Vec<u8>>,
    /// The holding classes 1 / 2 (rc_game::hero::layers: his first 0x17 sequences with the arm holding the item).
    pub hold: [Option<Arc<rc_game::hero::anim::HoldClass>>; 2],
    /// Every class's joint lists (class header `+0x1c`, [`rc_formats::moby::joint_list`]'s chains): what the
    /// joint queries take as their joint (`0x3175f8(m, 1, [list], out)`: the last joint of list `list`), and the
    /// joints their modifiers act on ([`Chains::targets`]).
    pub chains: Chains,
    /// The level's grind paths (the gameplay's section 31).
    pub rails: Vec<rc_game::paths::GrindPath>,
    /// The level's volumes and paths.
    pub level: rc_game::level::LevelData,
    /// The level defs' footstep base (`$gp − 0x60e4`, `0x3012a0`): the level settings' word after their variant
    /// blocks (`[0x17 + 8·n]`, n = `[0x1a]`; `[0x1f]` without blocks).
    pub footstep_base: usize,
    /// The placed instances whose record the spawn rules left out (`0x3012a0`: no moby, so nothing draws them).
    pub left_out: Vec<usize>,
}

/// Joint lists per class.
#[derive(Clone, Debug, Default)]
pub struct Chains {
    /// Each list's root-to-joint chain, whose last joint the queries return.
    pub lists: HashMap<i16, Vec<Vec<u8>>>,
    /// Each list's target joint (the second byte list's first, `0x308238`, rc_formats::moby_anim::list_target; 0xff
    /// none): the joint a modifier on list `l` acts on (rc_game::moby::Moby::manips, `joint_scales`, `joint_moves`).
    pub targets: HashMap<i16, Vec<u8>>,
}

/// The socket poses shared by the item calls during one tick.
pub type HeroAttachments = std::cell::OnceCell<[Option<([V3; 3], V3)>; HERO_LISTS.len()]>;

/// Ratchet's animation as the hero update left it, for his attachment points.
#[derive(Clone, Copy)]
pub struct HeroPose<'a> {
    pub class: usize,
    pub state: &'a AnimState,
    pub snapshot: Option<&'a MobyFrame>,
    pub pos: V3,
    pub rows: [V3; 3],
    pub scale: f32,
    /// His posture's joint modifiers (rc_game::hero::posture), as his drawn pose has them.
    pub mods: &'a [rc_formats::moby_anim::JointModifier],
    /// His pose layers (rc_game::hero::layers, [`Mobys::hero_layers`]), as his drawn pose has them.
    pub layers: &'a [crate::moby_anim::InstanceLayer],
    pub attachments: Option<&'a HeroAttachments>,
}

/// MobyProc's light block for a moby with rows `rows`, light word `light` (`+0x38`) and ambient (`+0x3c`), on the
/// level's bank (crate::moby_light); None unlit.
pub fn moby_lights(lv: &LevelMobys, rows: [V3; 3], light: u32, ambient: [u8; 3]) -> Option<rc_formats::moby_light::MobyLights> {
    let l = lv.lighting.as_ref()?;
    let bits = rows.map(|r| [r[0].to_bits(), r[1].to_bits(), r[2].to_bits(), 0]);
    Some(rc_formats::moby_light::moby_lights(&bits, &l.bank, light, ambient, 0x80))
}

/// The loop's view of the engine.
pub struct Host<'a> {
    pub lv: &'a LevelMobys,
    pub occl: Option<&'a MobyOcclusion>,
    pub anim: Option<&'a mut MobyAnim>,
    pub created: &'a mut HashMap<usize, Created>,
    pub hero: Option<HeroPose<'a>>,
    pub hero_chains: &'a [Vec<u8>],
    /// The classes' joint lists ([`Mobys::chains`]; None: the queries find no joints).
    pub chains: Option<&'a Chains>,
    /// The camera's position (`0x1b8d40`) and its rows forward, left, up (`0x1b8f70`).
    pub camera: V3,
    pub camera_rows: [V3; 3],
    /// The sound system the class sounds play into (crate::audio_out); None: no sound.
    pub sound: Option<HostSound<'a>>,
}

/// The moby loop's sound side: the audio system, the listener (the camera as the last tick left it) and the tick.
pub struct HostSound<'a> {
    pub system: &'a mut rc_game::audio::AudioSystem,
    pub listener: rc_game::audio::voices::Listener,
    pub tick: u64,
    /// `+0x6d` per moby: the voice slot of its sequence's loop sound ([`Mobys::loop_slots`]).
    pub loops: &'a mut HashMap<usize, u8>,
}

impl Host<'_> {
    fn placed_index(&self, m: &Moby) -> Option<usize> { self.occl?.anim_index(m.instance?) }

    /// A record left by a deleted moby in `m`'s slot goes: `m` starts from the spawn pose.
    fn drop_stale(&mut self, m: &Moby) {
        if self.created.get(&m.index).is_some_and(|c| c.serial != m.serial) { self.created.remove(&m.index); }
    }

    /// The class index (into `LevelMobys`) and the animation state of moby `m`.
    fn state_of(&self, m: &Moby) -> Option<(usize, AnimState, Option<&MobyFrame>)> {
        if let Some(c) = self.created.get(&m.index).filter(|c| c.serial == m.serial) { return Some((c.class, c.state, c.snapshot.as_ref())); }
        match self.placed_index(m) {
            Some(k) => {
                let a = self.anim.as_deref()?;
                let i = a.instances.get(k)?;
                Some((i.class, i.state, a.snapshots.get(k).and_then(Option::as_ref)))
            }
            // A created moby nothing has animated yet plays its class's first sequence (`InitMobyInstance`): its
            // sphere and joints are that sequence's.
            None if m.instance.is_none() => {
                let ci = self.class_of(m.o_class)?;
                Some((ci, AnimState::spawn(self.lv.anim.get(ci)?), None))
            }
            None => None,
        }
    }

    /// A created moby's animation, at its class's first sequence (`InitMobyInstance`), unless it has one.
    fn spawn_created(&mut self, m: &Moby) {
        if self.created.contains_key(&m.index) || self.placed_index(m).is_some() { return; }
        let Some(ci) = self.class_of(m.o_class) else { return };
        let Some(ac) = self.lv.anim.get(ci) else { return };
        self.created.insert(m.index, Created { class: ci, state: AnimState::spawn(ac), snapshot: None, serial: m.serial });
    }

    fn class_of(&self, o_class: i16) -> Option<usize> { self.lv.classes.iter().position(|c| c.o_class == o_class as i32) }

    /// `0x3117a0`: the loop sound `lp` (`+0x6c`, 0xff none) on its voice slot (`+0x6d`): without a slot it plays (flags
    /// 4) on the moby's phase tick (`(moby >> 8 & 3) == (frame & 3)`: the index here); with one, the slot is dropped
    /// when another owner took it and released when it plays another sound of this moby.
    fn refresh_loop(&mut self, m: &Moby, lp: u8) {
        let Some(s) = self.sound.as_mut() else { return };
        let slot = s.loops.get(&m.index).copied().unwrap_or(0xff);
        if slot == 0xff {
            if lp == 0xff || (m.index as u64 & 3) != (s.tick & 3) || m.mode & 0x40 != 0 { return; }
            let k = self.play_sound(m, lp as i8 as i32, 4);
            if let Some(s) = self.sound.as_mut() { if 0 <= k { s.loops.insert(m.index, k as u8); } }
            return;
        }
        let owned = s.system.slots.slots.get(slot as usize).map(|x| (x.owner.map(|o| o.id as usize), x.class_index));
        match owned {
            Some((Some(o), index)) if o == m.index => {
                if index != lp as u16 || m.mode & 0x40 != 0 {
                    s.system.slots.release(slot as i32);
                    s.loops.remove(&m.index);
                }
            }
            _ => { s.loops.remove(&m.index); }
        }
    }

    /// Joint list `list` of class `o_class` (a non-empty chain).
    /// Joints `0..top`'s poses in model space (each the chain 0..=j: `P_j`, crate::shadow_render's posing as the
    /// shadow list's `0x3167f8`), Ratchet with his posture's modifiers and layers as he is drawn.
    pub fn pose_joints(&self, m: &Moby, top: usize) -> Option<Vec<moby_anim::Rows>> {
        let (class, state, snap) = match (self.hero, m.o_class) {
            (Some(h), 0) => (h.class, *h.state, h.snapshot),
            _ => self.state_of(m)?,
        };
        let ac = self.lv.anim.get(class)?;
        let top = top.min(ac.joint_count).max(1);
        let chains: Vec<Vec<u8>> = (0..top).map(|j| (0..=j as u8).collect()).collect();
        let refs: Vec<&[u8]> = chains.iter().map(Vec::as_slice).collect();
        Some(match (self.hero, m.o_class) {
            (Some(h), 0) => {
                let pl: Vec<moby_anim::PoseLayer> = h.layers.iter().map(crate::moby_anim::InstanceLayer::pose).collect();
                moby_anim::evaluate_chains_posed(ac, &state, snap, &refs, &pl, h.mods)
            }
            _ => moby_anim::evaluate_chains(ac, &state, snap, &refs),
        })
    }

    fn has_mods(&self, m: &Moby) -> bool { !(m.manips.is_empty() && m.joint_scales.is_empty() && m.joint_moves.is_empty() && m.joint_nodes.is_empty()) }

    /// The moby's modifiers on its lists' targets ([`moby_mods`]).
    fn mods_of(&self, m: &Moby) -> Vec<moby_anim::JointModifier> { self.chains.map(|c| moby_mods(&c.targets, m)).unwrap_or_default() }

    fn chain(&self, o_class: i16, list: usize) -> Option<&[u8]> {
        self.chains?.lists.get(&o_class)?.get(list).map(Vec::as_slice).filter(|c| !c.is_empty())
    }
}

fn rows_f(r: [[f32; 4]; 4]) -> ([V3; 3], V3) {
    let f = |v: [f32; 4]| [v[0], v[1], v[2]];
    ([f(r[0]), f(r[1]), f(r[2])], f(r[3]))
}

impl MobyHost for Host<'_> {
    fn camera_pos(&self) -> V3 { self.camera }
    fn camera_rows(&self) -> [V3; 3] { self.camera_rows }
    fn clock(&self) -> [u8; 8] { if crate::determinism::deterministic() { [0; 8] } else { crate::clock::clock_now() } }

    /// `0x313420` for a created moby (the placed ones advance in crate::moby_anim).
    /// `0x313420` (`MobyAnimAdvance`): the keys step; a tick that did not land a blend then plays the first trigger
    /// word whose time it passed (`0x3605f0(sound, 0, moby)`), else refreshes the sequence's loop sound (`0x3117a0`).
    fn advance(&mut self, m: &Moby) {
        let lv = self.lv;
        self.drop_stale(m);
        // A created moby nothing set a sequence on plays its class's first from its creation (the Lancer's equip).
        if m.instance.is_none() { self.spawn_created(m); }
        let (class, before, after) = if let Some(c) = self.created.get_mut(&m.index) {
            let Some(ac) = lv.anim.get(c.class) else { return };
            let before = c.state;
            moby_anim::advance(&mut c.state, ac);
            (c.class, before, c.state)
        } else {
            let Some(k) = self.placed_index(m) else { return };
            let Some(a) = self.anim.as_deref_mut() else { return };
            let Some(i) = a.instances.get_mut(k) else { return };
            // The moby loop steps it from now on, not the draw's tick (crate::moby_anim).
            if let Some(d) = a.game_advanced.get_mut(k) { *d = true; }
            let Some(ac) = lv.anim.get(i.class) else { return };
            let before = i.state;
            if !i.state.skip_advance { moby_anim::advance(&mut i.state, ac); }
            (i.class, before, i.state)
        };
        let Some(ac) = lv.anim.get(class) else { return };
        if moby_anim::advance_landed(&before, &after) { return; }
        if let Some(sound) = moby_anim::advance_trigger(&before, &after, ac) {
            self.play_sound(m, sound as i16 as i32, 0);
            return;
        }
        self.refresh_loop(m, moby_anim::loop_sound_of(ac, after.seq_b));
    }

    fn anim(&self, m: &Moby) -> Option<AnimState> { self.state_of(m).map(|s| s.1) }

    /// `0x31f6b8(m, seq, frame, blend)` (L02): a blend of `blend` ticks to the frame; under one tick the hard cut
    /// (`0x31f5e0`, rc_formats::moby_anim::hard_cut: on the frame at once, t and speed kept), so a moby stopped right
    /// after shows the frame (the arena's scene props open a spawner so).
    fn set_anim(&mut self, m: &Moby, seq: u8, frame: u8, blend: u8) {
        let lv = self.lv;
        self.drop_stale(m);
        self.spawn_created(m);
        if let Some(c) = self.created.get_mut(&m.index) {
            if let Some(ac) = lv.anim.get(c.class) {
                if blend < 1 { moby_anim::hard_cut(&mut c.state, ac, seq, frame as i32); } else { moby_anim::set_sequence(&mut c.state, ac, seq, frame as i32, blend as i32, &mut c.snapshot); }
            }
            return;
        }
        let Some(k) = self.placed_index(m) else { return };
        let Some(a) = self.anim.as_deref_mut() else { return };
        let Some(i) = a.instances.get_mut(k) else { return };
        let Some(ac) = lv.anim.get(i.class) else { return };
        if blend < 1 {
            moby_anim::hard_cut(&mut i.state, ac, seq, frame as i32);
            return;
        }
        let mut snap = a.snapshots.get_mut(k).and_then(Option::take);
        moby_anim::set_sequence(&mut i.state, ac, seq, frame as i32, blend as i32, &mut snap);
        if let Some(s) = a.snapshots.get_mut(k) { *s = snap; }
    }

    fn set_anim_speed(&mut self, m: &Moby, speed: f32) {
        self.drop_stale(m);
        if let Some(c) = self.created.get_mut(&m.index) {
            c.state.speed = speed;
            return;
        }
        let Some(k) = self.placed_index(m) else { return };
        if let Some(i) = self.anim.as_deref_mut().and_then(|a| a.instances.get_mut(k)) { i.state.speed = speed; }
    }

    /// `0x311880`: key A's time (key B's without a sequence A) over 16; between two keys of one sequence the lerp of
    /// theirs by `t`; else key A's plus `t`.
    fn frame_time(&self, m: &Moby) -> f32 {
        let Some((class, s, _)) = self.state_of(m) else { return 0.0 };
        let Some(ac) = self.lv.anim.get(class) else { return 0.0 };
        let time = |q: u8, f: u8| ac.sequences.get(q as usize).and_then(Option::as_ref).and_then(|q| q.frames.get(f as usize)).map_or(0.0, |f| f.header.time as f32 / 16.0);
        let a = if s.seq_a == 0xff { time(s.seq_b, s.frame_b) } else { time(s.seq_a, s.frame_a) };
        if s.t == 0.0 { return a; }
        if s.seq_a == s.seq_b && s.frame_a <= s.frame_b { return a * (1.0 - s.t) + time(s.seq_b, s.frame_b) * s.t; }
        a + s.t
    }

    /// `0x3127c8`: joint `j`'s posed translation · scale / 1024 through the rows, plus the position.
    /// `0x3127c8(m, list, out)`: the last joint of the class's joint list `list` (`0x3175f8`) in the world.
    fn joint(&self, m: &Moby, j: usize) -> Option<V3> {
        let (class, state, snap) = match (self.hero, m.o_class) {
            (Some(h), 0) => (h.class, *h.state, h.snapshot),
            _ => self.state_of(m)?,
        };
        let ac = self.lv.anim.get(class)?;
        let chain = self.chain(m.o_class, j)?;
        let p = match (self.hero, m.o_class) {
            // Ratchet with his posture's modifiers, as he is drawn.
            (Some(h), 0) => {
                let pl: Vec<moby_anim::PoseLayer> = h.layers.iter().map(crate::moby_anim::InstanceLayer::pose).collect();
                let r = moby_anim::evaluate_chains_posed(ac, &state, snap, &[chain], &pl, h.mods);
                let r = r.first()?;
                [r[3][0], r[3][1], r[3][2]]
            }
            // A moby with modifiers (its manipulators: `0x3175f8` poses the joints with the moby's `+0x54` list).
            _ if self.has_mods(m) => {
                let mods = self.mods_of(m);
                let r = moby_anim::evaluate_chains_posed(ac, &state, snap, &[chain], &[], &mods);
                let r = r.first()?;
                [r[3][0], r[3][1], r[3][2]]
            }
            _ => {
                let t = moby_anim::joint_translations(ac, &state, snap, &[chain]);
                let t = t.first()?;
                [f32::from_bits(t[0]), f32::from_bits(t[1]), f32::from_bits(t[2])]
            }
        };
        let s = m.scale / 1024.0;
        let r = m.rows;
        let position = std::array::from_fn(|k| m.pos[k] + (r[0][k] * p[0] + r[1][k] * p[1] + r[2][k] * p[2]) * s);
        // A newly equipped moby can be queried before its first usable pose.
        // Callers that can work from the moby's origin already handle a missing joint.
        position.iter().all(|coordinate| coordinate.is_finite()).then_some(position)
    }

    /// `0x312728`: joint `j`'s pose (the chain 0..=j, with the moby's modifiers: `0x3175f8`) turned into the world by
    /// the moby's rows, scale and place.
    fn joint_matrix(&self, m: &Moby, j: usize) -> Option<([V3; 3], V3)> {
        let (class, state, snap) = self.state_of(m)?;
        let ac: &MobyAnimClass = self.lv.anim.get(class)?;
        let chain = self.chain(m.o_class, j)?;
        let p = if self.has_mods(m) {
            moby_anim::evaluate_chains_posed(ac, &state, snap, &[chain], &[], &self.mods_of(m))
        } else {
            moby_anim::evaluate_chains(ac, &state, snap, &[chain])
        };
        let p = p.first()?;
        let rows = m.rows.map(|r| [r[0].to_bits(), r[1].to_bits(), r[2].to_bits(), 0]);
        Some(rows_f(moby_anim::attach_matrix(p, &rows, m.pos, m.scale)))
    }

    fn bone_matrix(&self, m: &Moby, j: u8) -> Option<([V3; 3], V3)> {
        let (class, state, snap) = self.state_of(m)?;
        let ac: &MobyAnimClass = self.lv.anim.get(class)?;
        let p = moby_anim::evaluate_chains(ac, &state, snap, &[&[j]]);
        let p = p.first()?;
        let rows = m.rows.map(|r| [r[0].to_bits(), r[1].to_bits(), r[2].to_bits(), 0]);
        Some(rows_f(moby_anim::attach_matrix(p, &rows, m.pos, m.scale)))
    }

    /// `0x2aa1f0` / `0x3128f0`: the pose of Ratchet's joint list `HERO_LISTS[k]` turned into the world.
    fn hero_attach(&self, k: usize) -> Option<([V3; 3], V3)> {
        let h = self.hero?;
        let chain = self.hero_chains.get(*HERO_LISTS.get(k)?)?;
        let ac: &MobyAnimClass = self.lv.anim.get(h.class)?;
        let evaluate = |chains: &[&[u8]]| {
            let pl: Vec<moby_anim::PoseLayer> = h.layers.iter().map(crate::moby_anim::InstanceLayer::pose).collect();
            moby_anim::evaluate_chains_posed(ac, h.state, h.snapshot, chains, &pl, h.mods)
        };
        let attach = |p: &moby_anim::Rows| {
            let rows = h.rows.map(|r| [r[0].to_bits(), r[1].to_bits(), r[2].to_bits(), 0]);
            rows_f(moby_anim::attach_matrix(p, &rows, h.pos, h.scale))
        };
        if let Some(attachments) = h.attachments {
            let batch = attachments.get_or_init(|| {
                let mut result = [None; HERO_LISTS.len()];
                let (slots, chains): (Vec<_>, Vec<_>) = HERO_LISTS.iter().enumerate()
                    .filter_map(|(slot, list)| {
                        let chain = self.hero_chains.get(*list)?.as_slice();
                        moby_anim::can_group_chains(ac, &[chain]).then_some((slot, chain))
                    }).unzip();
                if !chains.is_empty() {
                    for (slot, matrix) in slots.into_iter().zip(evaluate(&chains).iter()) {
                        result[slot] = Some(attach(matrix));
                    }
                }
                result
            });
            if let Some(result) = batch[k] { return Some(result); }
        }
        evaluate(&[chain.as_slice()]).first().map(attach)
    }

    /// The sphere of sequence B, blended from A by t when they differ (`0x313dc0`: `B·t + A·(1 − t)`; A = the
    /// snapshot slot: B's).
    /// `0x3605f0`: R&C1's `PlayClassSound` (the class's defs at `+0x28`, count `+0x0d`; the slot remembers the index),
    /// on the audio system's stream.
    fn play_sound(&mut self, m: &Moby, index: i32, mode: i32) -> i32 {
        let Some(s) = self.sound.as_mut() else { return -1 };
        let ev = rc_game::audio::SoundEvent { index, flags: mode as u32, moby: m.index, o_class: m.o_class, sound_class: m.o_class, pos: m.pos, tick: s.tick };
        let mut rng = s.system.rng;
        let k = s.system.play_class_sound(&ev, None, &s.listener, &mut rng);
        s.system.rng = rng;
        k
    }

    fn play_sound_of(&mut self, m: &Moby, class: i16, index: i32, mode: i32) -> i32 {
        let Some(s) = self.sound.as_mut() else { return -1 };
        let ev = rc_game::audio::SoundEvent { index, flags: mode as u32, moby: m.index, o_class: m.o_class, sound_class: class, pos: m.pos, tick: s.tick };
        let mut rng = s.system.rng;
        let k = s.system.play_class_sound(&ev, None, &s.listener, &mut rng);
        s.system.rng = rng;
        k
    }

    /// `0x3602f0(handle)`: the slot released.
    fn stop_sound(&mut self, handle: i32) {
        if let Some(s) = self.sound.as_mut() { if 0 <= handle { s.system.slots.release(handle); } }
    }

    fn sound_playing(&self, handle: i32) -> bool {
        let Some(s) = self.sound.as_ref() else { return false };
        usize::try_from(handle).ok().and_then(|i| s.system.slots.slots.get(i)).is_some_and(|x| x.state != rc_game::audio::voices::state::FREE)
    }

    fn set_sound_volume(&mut self, handle: i32, vol: i32) {
        if let Some(s) = self.sound.as_mut() { s.system.slots.set_volume(handle, vol); }
    }

    fn set_sound_bend(&mut self, handle: i32, pb: i32) {
        if let Some(s) = self.sound.as_mut() { s.system.slots.set_bend(handle, pb); }
    }

    /// `0x3082e0`'s sound part (rc_game::audio::chunk).
    fn switch_chunk_sound(&mut self, k: i32, track: i32) {
        let Some(s) = self.sound.as_mut() else { return };
        s.system.chunk_switch(k, track);
        let d = &s.system.data;
        let b = &d.chunk_banks;
        let classes: Vec<String> = b.loaded_classes(&d.sounds).iter().map(|(o, n)| format!("{o:#06x}×{n}")).collect();
        println!(
            "chunk switch: sound bank {} {}, its class sounds {}; music track {track}",
            k + 1,
            b.loaded.and_then(|l| b.base[l]).map_or("not loaded".to_string(), |base| format!("loaded (sounds from {base})")),
            classes.join(" ")
        );
    }

    /// `0x335928`: the music request.
    fn music_request(&mut self, track: i32, stinger: i32) {
        if let Some(s) = self.sound.as_mut() { s.system.music_request(track, stinger); }
    }

    fn music_tracks(&self) -> Option<(u8, u8)> { self.sound.as_ref().map(|s| s.system.music_tracks()) }

    /// `0x367f58`: the level sound table below its split (rc_game::audio::level_sounds).
    fn play_level_sound(&mut self, m: Option<&Moby>, index: i32, flags: u8) -> i32 {
        let Some(s) = self.sound.as_mut() else { return -1 };
        let owner = m.map(|m| (rc_game::audio::voices::Owner { id: m.index as u32, privileged: false }, m.pos));
        let mut rng = s.system.rng;
        let k = s.system.play_level_sound(index, flags, owner, &s.listener, &mut rng, s.tick);
        s.system.rng = rng;
        k
    }

    /// `0x367ff0`: from the split.
    fn play_level_sound_after(&mut self, m: Option<&Moby>, index: i32, flags: u8) -> i32 {
        let Some(s) = self.sound.as_mut() else { return -1 };
        let owner = m.map(|m| (rc_game::audio::voices::Owner { id: m.index as u32, privileged: false }, m.pos));
        let mut rng = s.system.rng;
        let k = s.system.play_level_sound_after(index, flags, owner, &s.listener, &mut rng, s.tick);
        s.system.rng = rng;
        k
    }

    fn speech_free(&self) -> bool { self.sound.as_ref().is_none_or(|s| s.system.speech_free()) }

    fn request_speech(&mut self, id: i32) -> bool {
        let Some(s) = self.sound.as_mut() else { return true };
        let taken = s.system.request_speech(id);
        if taken { println!("speech: line {id} asked for (stream {})", id - 2000); }
        taken
    }

    fn speech_held(&self) -> bool { self.sound.as_ref().is_none_or(|s| s.system.speech_held()) }

    fn speech_go(&mut self) {
        if let Some(s) = self.sound.as_mut() { s.system.speech_go(); }
    }

    fn speech_stop(&mut self) {
        if let Some(s) = self.sound.as_mut() { s.system.speech_stop(); }
    }

    fn seq_frames(&self, m: &Moby, seq: u8) -> Option<u8> {
        let (class, _, _) = self.state_of(m)?;
        self.lv.anim.get(class)?.sequences.get(seq as usize)?.as_ref().map(|q| q.header.frame_count)
    }

    fn sequence_sphere(&self, m: &Moby) -> Option<[f32; 4]> {
        let (class, s, _) = self.state_of(m)?;
        let seqs = &self.lv.anim.get(class)?.sequences;
        let sphere = |q: u8| seqs.get(q as usize).and_then(Option::as_ref).map(|q| q.header.sphere);
        let b = sphere(s.seq_b)?;
        if s.seq_a == s.seq_b { return Some(b); }
        let Some(a) = sphere(s.seq_a) else { return Some(b) };
        Some(std::array::from_fn(|i| b[i] * s.t + a[i] * (1.0 - s.t)))
    }
}

/// `$gp − 0x60e4` (`0x3012a0`): the level settings' word after their variant blocks (`[0x17 + 8·n]`, n = `[0x1a]`;
/// `[0x1f]` without blocks) — the level sound table's split (rc_game::audio::level_sounds), the footsteps' base.
pub(crate) fn footstep_base(gameplay: &[u8]) -> usize {
    let Ok(Some(s)) = rc_formats::disc::gameplay::level_settings(gameplay) else { return 0 };
    let w = |i: usize| s.get(4 * i..4 * i + 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()));
    let n = w(0x1a);
    let at = if n == 0 { 0x1f } else if n < 1 { 0x17 } else { 0x17 + 8 * n as usize };
    usize::try_from(w(at)).unwrap_or(0)
}

impl Mobys {
    /// Ratchet's pose layers for the evaluator (rc_game::hero::layers), in his `+0x60` list's order (the newest node
    /// first): each over its joint list's second byte list; a holding layer's keys below 0x17 from its class.
    pub fn hero_layers(&self, l: &rc_game::hero::layers::Layers) -> Vec<crate::moby_anim::InstanceLayer> {
        let mut v: Vec<(u32, crate::moby_anim::InstanceLayer)> = l
            .hold
            .iter()
            .chain(l.fire.iter())
            .chain(std::iter::once(&l.face))
            .filter_map(|n| {
                let n = n.as_ref()?;
                let joints = self.hero_seconds.get(n.list as usize).filter(|j| !j.is_empty())?.clone();
                let alt = match n.alt {
                    0 => None,
                    k => {
                        let c = self.hold.get(k as usize - 1)?.clone()?;
                        let s = rc_game::hero::layers::HOLD_SEQS;
                        Some((c, n.seq_a < s, n.seq_b < s))
                    }
                };
                Some((n.born, crate::moby_anim::InstanceLayer { joints, seq_a: n.seq_a, frame_a: n.frame_a, seq_b: n.seq_b, frame_b: n.frame_b, t: n.t, weight: n.weight, alt }))
            })
            .collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        v.into_iter().map(|x| x.1).collect()
    }

    /// `0x2aa278` for the worn items — the head item (`rc_game::hero::items::head_pass`) and the feet
    /// (`feet_pass`): for each a keyframe of its own built from Ratchet's current pose (`0x3181c0`: his blended key
    /// as a frame, [`moby_anim::snapshot`]) — joint 0 at rest, joints 1.. his `joints`' rotations (with his pose layers
    /// and his joint modifiers' rotations: the feet's tilt reaches the boots), their scale where it is not 1
    /// (inherited; with his joint modifiers' scale unless `own_scale`: `0x2b09e0` puts his feet records' 0.01 back to
    /// 1 while it poses the feet) and their translation where it differs from the item's rest — evaluated with the
    /// item's class as key A. It is drawn in his frame, so it follows him.
    pub fn skin_worn(&mut self, lv: &crate::level_load::LoadedLevel, worn: &[(Option<usize>, &[u8], bool)], pose: Option<&HeroPose>) {
        self.skinned.clear();
        if worn.iter().all(|(item, _, _)| item.is_none()) { return; }
        let Some(h) = pose else { return };
        let Some(ac) = lv.mobys.anim.get(h.class) else { return };
        let Some(f) = moby_anim::snapshot(ac, h.state, h.snapshot) else { return };
        let pl: Vec<moby_anim::PoseLayer> = h.layers.iter().map(crate::moby_anim::InstanceLayer::pose).collect();
        for &(item, joints, own_scale) in worn {
            let Some(id) = item else { continue };
            let Some(m) = self.world.mobys.get(id) else { continue };
            let Some(hc) = lv.mobys.classes.iter().position(|c| c.o_class == m.o_class as i32).and_then(|ci| lv.mobys.anim.get(ci)) else { continue };
            let mut quats = vec![[0, 0, 0, 0x7fff]];
            let (mut scales, mut trans) = (Vec::new(), Vec::new());
            for (k, &j) in joints.iter().enumerate() {
                let (j, i) = (j as usize, k + 1);
                // His local rotation as his drawn pose has it: the key's, his pose layers (the face layer covers his
                // head's joints 8..51), then his joint modifiers.
                let q = moby_anim::layered_quat(ac, &pl, j, f.quat_at(j)).map(|c| c as f32 / 32768.0);
                let q = moby_anim::modified_quat(h.mods, j as u8, q);
                quats.push(q.map(|c| (c * 32768.0).round().clamp(-32768.0, 32767.0) as i16));
                // The scale his joint has as the draw poses it: its key's, times his joint modifiers' (his head's 0.875,
                // which shrinks his head into the helmet, reaches the helmet too: the game's joint data carries it).
                let key = f.scales.iter().find(|r| r.joint as usize == j).map_or([1.0; 3], |r| r.value());
                let s: [f32; 3] = if own_scale { key } else { h.mods.iter().filter(|m| m.joint as usize == j).fold(key, |a, m| std::array::from_fn(|c| a[c] * m.scale[c])) };
                let s = s.map(|c| (c * 4096.0).round().clamp(0.0, 65535.0) as u16);
                if s != [0x1000; 3] { scales.push(moby_anim::ScaleRec { scale: s, joint: i as u8, flags: 0x80 }); }
                let t = f.trans.iter().find(|r| r.joint as usize == j).map(|r| r.trans).or_else(|| ac.rest.get(j).map(|v| v.map(|c| c as i16)));
                let rest = hc.rest.get(i).map(|v| v.map(|c| c as i16));
                if let Some(t) = t.filter(|&t| Some(t) != rest) { trans.push(moby_anim::TransRec { trans: t, joint: i as u8, pad: 0 }); }
            }
            let quat_bytes = 8 * quats.len();
            let trans_offset = quat_bytes + 8 * scales.len();
            let mut payload: Vec<u8> = quats.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
            payload.extend(scales.iter().flat_map(|r| r.scale.iter().flat_map(|c| c.to_le_bytes()).chain([r.joint, r.flags])));
            payload.extend(trans.iter().flat_map(|r| r.trans.iter().flat_map(|c| c.to_le_bytes()).chain([r.joint, r.pad])));
            payload.resize(payload.len().next_multiple_of(16), 0);
            let header = moby_anim::MobyFrameHeader { rate: 0.0, time: 0, qwc: (payload.len() / 16) as u16, quat_bytes: quat_bytes as u16, scale_count: scales.len() as u16, trans_offset: trans_offset as u16, trans_count: trans.len() as u16 };
            let frame = moby_anim::MobyFrame { header, quats, scales, trans, payload };
            let state = AnimState { seq_a: moby_anim::SNAPSHOT_SEQ, frame_a: 0, seq_b: moby_anim::SNAPSHOT_SEQ, frame_b: 0, t: 0.0, speed: 0.0, rate: 0.0, flags: 0, trigger_count: 0, skip_advance: true };
            self.skinned.insert(id, moby_anim::evaluate_with_snapshot(hc, &state, Some(&frame)));
        }
    }

    /// Ratchet's worn items for [`Mobys::skin_worn`]: the head item, then the feet.
    pub fn worn(items: &rc_game::hero::items::ItemBlock) -> [(Option<usize>, &'static [u8], bool); 3] {
        use rc_game::hero::items::{FEET_JOINTS, HEAD_JOINTS};
        [(items.head, &HEAD_JOINTS, false), (items.feet[0], &FEET_JOINTS[0], true), (items.feet[1], &FEET_JOINTS[1], true)]
    }

    /// The class table (core order) and the static spawn of the level's moby instances.
    pub fn load(lv: &crate::level_load::LoadedLevel, blobs: crate::level_wad::ClassBlobs, host: &Host, game: &mut rc_game::game::GameState, fresh: bool) -> Mobys {
        let m = &lv.mobys;
        let classes = m
            .classes
            .iter()
            .enumerate()
            .map(|(ci, c)| ClassInfo {
                o_class: c.o_class as i16,
                slot: 0,
                update: rc_game::moby::classes::update_for(c.o_class as i16),
                scale: c.class.header.scale,
                has_collision: c.class.header.collision != 0,
                metal: c.class.header.metal_count != 0,
                mode: c.class.header.mode_bits as u16,
                glow: c.class.header.glow_rgba as u32,
                animated: m.anim.get(ci).and_then(|a| a.sequences.first()).and_then(Option::as_ref).is_some_and(|q| q.header.frame_count >= 2),
                kind: (c.class.header.ty as u16 | (c.class.header.mode_bits2 as u16) << 8) as i16,
                pieces: c.class.pieces.iter().map(|p| p.as_ref().map(|p| (p.centre, p.points.clone()))).collect(),
                segments: c.class.pieces.iter().map(|p| p.as_ref().and_then(|p| p.segment).map(|s| [s[0].0, s[1].0])).collect(),
                coll_points: blobs.collision.iter().find(|(o, _)| *o == c.o_class as i32).map_or(Vec::new(), |(_, b)| b.vertices.iter().take(0x20).map(|v| [v[0] as f32, v[1] as f32, v[2] as f32]).collect()),
                // Class byte 0x0f: its shadow proxy (rc_game::shadow_volumes).
                shadow: blobs.blobs.get(&c.o_class).and_then(|b| rc_formats::moby_shadow::ShadowBlock::of_class(b).ok().flatten()).map(std::sync::Arc::new),
                reactions: m
                    .anim
                    .get(ci)
                    .map(|a| {
                        let blob = blobs.blobs.get(&c.o_class);
                        // A sequence's `+0x14` is relative to the sequence (the class's pointer list at `+0x48`).
                        a.sequences
                            .iter()
                            .enumerate()
                            .map(|(i, q)| {
                                let td = q.as_ref()?.header.trigger_data as usize;
                                if td == 0 { return None; }
                                let blob = blob?;
                                let at = 0x48 + 4 * i;
                                let seq = u32::from_le_bytes(blob.get(at..at + 4)?.try_into().ok()?) as usize;
                                rc_game::moby::ai::Reaction::parse(blob.get(seq + td..seq + td + 0x20)?)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        use rc_formats::disc::gameplay as g2;
        let records = g2::moby_instances(&lv.gameplay).unwrap_or_default();
        // The classes without a model (the level's logic objects: the arrival, the scene triggers, …) are in the
        // game's class table too, with their updates (`0x32e1f8` fills the slots by o_class, model or not).
        let mut classes: Vec<ClassInfo> = classes;
        for r in &records {
            let o = r.base.o_class as i16;
            if classes.iter().any(|c| c.o_class == o) { continue; }
            classes.push(ClassInfo { o_class: o, update: rc_game::moby::classes::update_for(o), scale: 1.0, ..Default::default() });
        }
        // The model-less classes only created at run time (the overlay's class table has them all).
        for &o in rc_game::moby::classes::CREATED_LOGIC {
            if classes.iter().any(|c| c.o_class == o) { continue; }
            classes.push(ClassInfo { o_class: o, update: rc_game::moby::classes::update_for(o), scale: 1.0, ..Default::default() });
        }
        let mut world = MobyWorld::new(classes);
        let (shared, shared_ptrs) = g2::shared_data(&lv.gameplay).map_err(|e| eprintln!("mobys: shared data: {e}")).unwrap_or_default();
        let data = rc_game::moby::SpawnData {
            pvars: g2::pvar_blocks(&lv.gameplay).map_err(|e| eprintln!("mobys: pvars: {e}")).unwrap_or_default(),
            links: g2::pvar_fixups(&lv.gameplay, "pvar_moby_links").unwrap_or_default(),
            fixups: g2::pvar_fixups(&lv.gameplay, "pvar_pointer_fixups").unwrap_or_default(),
            shared,
            shared_ptrs,
            groups: g2::moby_groups(&lv.gameplay).map_err(|e| eprintln!("mobys: moby groups: {e}")).unwrap_or_default(),
            ties: g2::tie_instances(&lv.gameplay).unwrap_or_default().iter().map(|t| t.world_matrix()).collect(),
            tie_classes: g2::tie_instances(&lv.gameplay).unwrap_or_default().iter().map(|t| t.o_class).collect(),
            tie_spheres: tie_spheres(lv),
            shrubs: g2::shrub_instances(&lv.gameplay).unwrap_or_default().iter().map(|t| t.world_matrix()).collect(),
            tie_groups: g2::instance_groups(&lv.gameplay, "tie_groups").map_err(|e| eprintln!("mobys: tie groups: {e}")).unwrap_or_default(),
            shrub_groups: g2::instance_groups(&lv.gameplay, "shrub_groups").map_err(|e| eprintln!("mobys: shrub groups: {e}")).unwrap_or_default(),
            spawnable: g2::moby_spawnable(&lv.gameplay).map_err(|e| eprintln!("mobys: spawnable count: {e}")).unwrap_or_default(),
        };
        let ground = |p: [f32; 3]| -> Option<f32> {
            let coll = lv.collision.as_ref()?;
            rc_game::collision::coll_line(coll, [p[0], p[1], p[2] + 0.5], [p[0], p[1], 0.01], rc_game::collision::QueryFlags(2)).map(|o| o.point[2])
        };
        let mut rules = rc_game::moby::SpawnRules { game, fresh, ground: &ground };
        world.spawn_static(&records, &data, host, &mut rules);
        let spawned: std::collections::HashSet<usize> = world.mobys.iter().filter_map(|m| m.instance).collect();
        let left_out = (0..records.len()).filter(|i| !spawned.contains(i)).collect();
        let hero_moby = world.mobys.iter().position(|m| m.o_class == 0);
        let lists: Vec<(Vec<u8>, Vec<u8>)> = m
            .classes
            .iter()
            .find(|c| c.o_class == 0)
            .and_then(|c| blobs.blobs.get(&0).map(|b| (c, b)))
            .map(|(c, b)| (0..31).map(|l| rc_formats::moby::joint_list(b, &c.class.header, l).unwrap_or_default()).collect())
            .unwrap_or_default();
        let hero_targets = lists.iter().map(|(_, second)| rc_formats::moby_anim::list_target(second).unwrap_or(0xff)).collect();
        let hero_seconds = lists.iter().map(|(_, second)| second.clone()).collect();
        let hero_chains = lists.into_iter().map(|(chain, _)| chain).collect();
        let hold = [1i32, 2].map(|o| {
            let b = blobs.blobs.get(&o)?;
            let c = rc_formats::moby::parse_moby_class(b).ok()?;
            let map = moby_anim::retarget_map(b, &c.header)?;
            let seqs = moby_anim::parse_sequences(b, &c).ok()?;
            Some(Arc::new(rc_game::hero::anim::HoldClass { anim: MobyAnimClass::new(&c, seqs), map }))
        });
        let lists: HashMap<i16, Vec<(Vec<u8>, Vec<u8>)>> = m
            .classes
            .iter()
            .filter_map(|c| {
                let b = blobs.blobs.get(&c.o_class)?;
                let h = &c.class.header;
                if h.joints <= 0 { return None; }
                let n = i32::from_le_bytes(b.get(h.joints as usize..h.joints as usize + 4)?.try_into().ok()?).clamp(0, 0x100) as usize;
                Some((c.o_class as i16, (0..n).map(|l| rc_formats::moby::joint_list(b, h, l).unwrap_or_default()).collect()))
            })
            .collect();
        let targets = lists.iter().map(|(&c, l)| (c, l.iter().map(|(_, b)| rc_formats::moby_anim::list_target(b).unwrap_or(0xff)).collect())).collect();
        let chains = Chains { lists: lists.into_iter().map(|(c, l)| (c, l.into_iter().map(|(a, _)| a).collect())).collect(), targets };
        let coll = Arc::new(blobs.collision.into_iter().map(|(c, b)| (c as i16, b)).collect());
        let mut snap = None;
        take_snapshot(&mut snap, &world, &coll, host);
        let follow_obstacles = if game.level == 21 { museum_follow_obstacles(&world, &m.classes) } else { Vec::new() };
        let rails = g2::grind_paths(&lv.gameplay).map_err(|e| eprintln!("mobys: grind paths: {e}")).unwrap_or_default();
        Mobys { world, shadow_casters: Default::default(), shadow_tris: Default::default(), coll, cache: Arc::new(Mutex::new(PoseCache::default())), hero_moby, snap, follow_obstacles, created: HashMap::new(), skinned: HashMap::new(), canopy: None, canopy_frame: None, loop_slots: HashMap::new(), hero_chains, hero_targets, hero_seconds, hold, chains, rails, level: {
            let mut l = rc_game::level::LevelData::load(&lv.gameplay);
            l.height_map = lv.height_map.clone();
            l.items = lv.menu_tables.items.clone();
            l.arena = arena_challenges();
            l.joba = joba_challenges();
            l.liquid = liquid_tables(&lv.gameplay);
            l.mesh = mesh_tables();
            l
        }, footstep_base: footstep_base(&lv.gameplay), left_out }
    }

}

/// The oversized static weapon exhibit lacks collision. The follow camera can test its visible model after a bound
/// check, including the gaps around it that a bounding sphere alone would hide.
fn museum_follow_obstacles(world: &MobyWorld, classes: &[rc_formats::moby::LevelMobyClass]) -> Vec<rc_game::camera::FollowObstacle> {
    use rc_game::hero::physics::{add, scale, through};
    const EXHIBIT: i16 = 0x12d1;
    let Some(display) = classes.iter().find(|c| c.o_class == i32::from(EXHIBIT) && c.class.header.collision == 0) else {
        return Vec::new();
    };
    let mut obstacles = Vec::new();
    for m in world.mobys.iter().filter(|m| m.o_class == EXHIBIT && m.state < 0x80 && m.mode & 0x81 == 0 && m.instance.is_some()) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut triangles = Vec::new();
        for mesh in &display.class.high_lod {
            let positions: Vec<_> = mesh.vertices.iter().map(|v| {
                let local = scale(v.packed_position().map(f32::from), m.scale / 1024.0);
                add(m.pos, through(&m.rows, local))
            }).collect();
            for face in &mesh.triangles {
                let triangle = [face.a, face.b, face.c].map(|i| positions[i as usize]);
                for pos in triangle {
                    for (axis, x) in pos.into_iter().enumerate() {
                        min[axis] = min[axis].min(x);
                        max[axis] = max[axis].max(x);
                    }
                }
                triangles.push(triangle);
            }
        }
        if min.iter().zip(max).all(|(&lo, hi)| lo.is_finite() && hi.is_finite() && lo < hi) {
            obstacles.push(rc_game::camera::FollowObstacle { bounds: [min, max], triangles });
        }
    }
    obstacles
}

/// Maktar's arena challenges, read from the level's overlay (rc_game::moby::classes::arena::read_challenges) when its
/// class table holds the arena master; empty otherwise.
fn arena_challenges() -> Vec<rc_game::moby::classes::arena::Challenge> {
    use rc_game::moby::classes::{arena, fighters};
    let Ok(bytes) = crate::level_wad::overlay(&crate::level_load::extracted_root(), crate::level_load::level_index()) else { return Vec::new() };
    let Ok(o) = rc_formats::level_overlay::LevelOverlay::parse(&bytes) else { return Vec::new() };
    if !o.vtbl().iter().any(|e| e.o_class == fighters::MASTER as i32) { return Vec::new(); }
    let read = |a: u32, n: usize| o.read(a, n).map(<[u8]>::to_vec);
    let revision = crate::disc_source::boot_revision();
    arena::read_challenges(&read, revision).unwrap_or_else(|| {
        eprintln!("arena: the challenge table at {:#x} was not read", arena::challenge_table(revision));
        Vec::new()
    })
}

/// The liquid grid's tables (rc_game::water::grid::read_tables) on a level with its unit; None otherwise.
fn liquid_tables(gameplay: &[u8]) -> Option<rc_game::water::grid::Tables> {
    let level = crate::level_load::level_index() as i32;
    if !rc_game::water::grid::SITES.iter().any(|s| s.level == level) { return None; }
    let bytes = crate::level_wad::overlay(&crate::level_load::extracted_root(), crate::level_load::level_index()).ok()?;
    let o = rc_formats::level_overlay::LevelOverlay::parse(&bytes).ok()?;
    let read = |a: u32, n: usize| o.read(a, n).map(<[u8]>::to_vec);
    // The level's first light set's A direction (`0x1c7440 + 0x10`, the bank's set 0).
    let light = rc_formats::tfrag_light::parse_light_bank(gameplay).ok().and_then(|b| b.key_lights().first().copied()).map_or([0.0, 0.0], |d| [d[0], d[1]]);
    let t = rc_game::water::grid::read_tables(level, crate::disc_source::boot_revision(), &read, light);
    if t.is_none() { eprintln!("liquid grid: level {level}'s tables were not read"); }
    t
}

#[cfg(test)]
mod liquid_tests {
    use rc_formats::disc::boot::BootElf;
    use rc_formats::level_overlay::LevelOverlay;
    use rc_game::water::grid;

    #[test]
    fn water_grids_load_records_groups_and_masks_for_the_disc_revision() {
        let root = rc_formats::test_data::root();
        let Ok(elf) = std::fs::read(root.join("SCUS_972.68")) else { return };
        let revision = BootElf::parse(&elf).unwrap().revision;
        let expected: [(u32, usize, u32, &[i32], [u16; 2]); 5] = [
            (4, 10, 0x4353_0000, &[1, 1, 1, 1, 1, 3], [0xffff, 0]),
            (6, 48, 0x43f4_0000, &[7, 6, 8, 8, 4, 10, 4, 1], [0x88cf, 0xffff]),
            (8, 7, 0x43f7_8000, &[4, 2, 1], [0xffff, 0xffff]),
            (18, 18, 0x43d1_08b4, &[2, 1, 8, 7], [0xffff, 0xfc00]),
            (20, 6, 0x445d_92f2, &[6], [0xffff, 0xffff]),
        ];
        for (level, count, first_x, groups, masks) in expected {
            let overlay = LevelOverlay::parse(&crate::level_wad::overlay(&root, level).unwrap()).unwrap();
            let read = |addr, len| overlay.read(addr, len).map(<[u8]>::to_vec);
            let tables = grid::read_tables(level as i32, revision, &read, [0.0; 2]).unwrap();
            assert_eq!(tables.records.len(), count, "level {level}");
            assert_eq!(tables.records[0].centre[0].to_bits(), first_x, "level {level}");
            assert_eq!(tables.records[0].tex, [0x3f, 0x40], "level {level}");
            assert_eq!(tables.groups, groups, "level {level}");
            assert_eq!(tables.masks.len(), count, "level {level}");
            assert_eq!([tables.masks[0], tables.masks[count - 1]], masks, "level {level}");
            let mut grid = grid::Grid::default();
            grid.init(&tables);
            let [x, y, z] = tables.records[0].centre;
            assert_eq!(grid.surface([x - 6.0, y - 6.0, z]), Some(z), "level {level}");
        }
    }
}

/// Todano's mesh water's meshes (rc_game::water::mesh::read_tables) on its level; None otherwise.
fn mesh_tables() -> Option<rc_game::water::mesh::Tables> {
    let level = crate::level_load::level_index() as i32;
    if level != rc_game::water::mesh::LEVEL { return None; }
    let bytes = crate::level_wad::overlay(&crate::level_load::extracted_root(), crate::level_load::level_index()).ok()?;
    let o = rc_formats::level_overlay::LevelOverlay::parse(&bytes).ok()?;
    let read = |a: u32, n: usize| o.read(a, n).map(<[u8]>::to_vec);
    let t = rc_game::water::mesh::read_tables(level, &read);
    if t.is_none() { eprintln!("mesh water: level {level}'s meshes were not read"); }
    t
}

/// Joba's arena challenges (rc_game::moby::classes::level11::arena::read_challenges) when the level's class table holds
/// its master; empty otherwise.
fn joba_challenges() -> Vec<rc_game::moby::classes::level11::arena::Challenge> {
    use rc_game::moby::classes::level11::arena;
    let Ok(bytes) = crate::level_wad::overlay(&crate::level_load::extracted_root(), crate::level_load::level_index()) else { return Vec::new() };
    let Ok(o) = rc_formats::level_overlay::LevelOverlay::parse(&bytes) else { return Vec::new() };
    if !o.vtbl().iter().any(|e| e.o_class == arena::MASTER as i32) { return Vec::new(); }
    let read = |a: u32, n: usize| o.read(a, n).map(<[u8]>::to_vec);
    let revision = crate::disc_source::boot_revision();
    arena::read_challenges(&read, revision).unwrap_or_else(|| {
        eprintln!("arena: Joba's challenge table at {:#x} was not read", arena::challenge_table(revision));
        Vec::new()
    })
}

#[cfg(test)]
mod arena_tests {
    use rc_formats::disc::boot::BootElf;
    use rc_formats::level_overlay::LevelOverlay;
    use rc_game::moby::classes::{arena as maktar, level11::arena as joba};

    #[test]
    fn arena_challenges_load_for_the_disc_revision() {
        let root = rc_formats::test_data::root();
        let Ok(elf) = std::fs::read(root.join("SCUS_972.68")) else { return };
        let revision = BootElf::parse(&elf).unwrap().revision;
        let overlay = |level| LevelOverlay::parse(&crate::level_wad::overlay(&root, level).unwrap()).unwrap();

        let o = overlay(2);
        let challenges = maktar::read_challenges(&|addr, len| o.read(addr, len).map(<[u8]>::to_vec), revision).unwrap();
        assert_eq!(challenges.iter().map(|c| c.waves.len()).collect::<Vec<_>>(), [6, 5, 1, 2, 1, 4, 10, 15, 4, 1, 20, 16, 1, 9]);
        let first = &challenges[0];
        assert_eq!((first.needs, first.bolts, first.xp), (-1, 5000, 1));
        let wave = &first.waves[0];
        assert_eq!(wave.fighters, [5, 0, 0, 0]);
        assert_eq!((wave.plates, wave.b89, wave.crates, wave.bosses, wave.spawners, wave.x13), (0, 0, [0, 3], [0, 0], 1, 0));

        let o = overlay(11);
        let challenges = joba::read_challenges(&|addr, len| o.read(addr, len).map(<[u8]>::to_vec), revision).unwrap();
        assert_eq!(challenges.iter().map(|c| c.waves.len()).collect::<Vec<_>>(), [8, 6, 1, 5, 9, 6, 1, 6, 2, 1, 60, 1, 7]);
        let first = &challenges[0];
        assert_eq!((first.needs, first.bolts, first.xp), (-1, 6000, 0));
        let wave = &first.waves[0];
        assert_eq!(wave.fighters, [0, 0, 0, 0, 1, 0]);
        assert_eq!((wave.plates, wave.columns, wave.crates, wave.d4a, wave.b3a, wave.spawners, wave.ring, wave.drops), (0, 0, [0, 3], false, false, 2, false, false));
    }
}

/// Freeze the collision view, including the exact animation inputs, while
/// the world is at this point in the tick. Only queried actors need joints.
pub fn take_snapshot(out: &mut Option<Snapshot>, world: &MobyWorld, coll: &HashMap<i16, MobyCollision>, host: &Host) {
    let _timing = crate::benchmark::scope(crate::benchmark::Phase::CollisionSnapshot);
    let out = out.get_or_insert_with(|| {
        let size = coll.keys().map(|&class| class as u16 as usize + 1).max().unwrap_or(0);
        let mut joint_counts = vec![0; size];
        for (&class, blob) in coll {
            joint_counts[class as u16 as usize] = blob.joint_counts[0].max(blob.joint_counts[1]);
        }
        Snapshot { joint_counts, ..Snapshot::default() }
    });
    out.slots.clear();
    out.mobys.clear();
    out.poses.clear();
    out.grid.clone_from(&world.grid);
    out.slots.reserve(world.mobys.len());
    static EAGER: OnceLock<bool> = OnceLock::new();
    let eager = *EAGER.get_or_init(|| std::env::var("RC_EAGER_COLLISION_POSES").as_deref() == Ok("1"));
    for m in &world.mobys {
        if !m.has_collision {
            out.slots.push(usize::MAX);
            continue;
        }
        let slot = out.mobys.len();
        out.slots.push(slot);
        out.mobys.push(m.coll());
        let count = out.joint_counts.get(m.o_class as u16 as usize).copied().unwrap_or(0) as usize;
        if count == 0 { continue; }
        let Some((class, state, frame)) = host.state_of(m) else { continue };
        let Some(class) = host.lv.anim.get(class).cloned() else { continue };
        let pose = CollisionPose { class, state, frame: frame.cloned(), count, evaluated: OnceLock::new() };
        if eager { pose.joints(); }
        out.poses.push((slot, pose));
    }
}

/// The ties' world bounding spheres (`$gp+0x34a4`): the class sphere (× the class scale) through the instance matrix,
/// its radius by the longest row (crate::tie_lod::TieLodState::move_instance's rule).
fn tie_spheres(lv: &crate::level_load::LoadedLevel) -> Vec<[f32; 4]> {
    let t = &lv.ties;
    t.instances
        .iter()
        .enumerate()
        .map(|(ii, inst)| {
            let Some(Some(ci)) = t.class_of.get(ii) else { return [0.0; 4] };
            let h = &t.classes[*ci].class.header;
            let b = h.bsphere.map(|x| x * h.scale);
            let m = inst.world_matrix();
            let c: [f32; 3] = std::array::from_fn(|k| m[0][k] * b[0] + m[1][k] * b[1] + m[2][k] * b[2] + m[3][k]);
            let len = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            [c[0], c[1], c[2], b[3] * len(m[0]).max(len(m[1])).max(len(m[2]))]
        })
        .collect()
}

/// A moby's runtime joint modifiers on its lists' target joints (`targets`, [`Mobys::targets`]): its manipulators
/// (rc_game::moby::Moby::manips), scale nodes (`joint_scales`), translations (`joint_moves`) and whole nodes
/// (`joint_nodes`), in that order.
pub fn moby_mods(targets: &HashMap<i16, Vec<u8>>, m: &Moby) -> Vec<moby_anim::JointModifier> {
    let target = |l: u8| targets.get(&m.o_class)?.get(l as usize).filter(|&&j| j != 0xff).copied();
    m.manips
        .iter()
        .filter_map(|&(l, quat)| Some(moby_anim::JointModifier { quat, ..moby_anim::JointModifier::compose(target(l)?) }))
        .chain(m.joint_scales.iter().filter_map(|&(l, s)| Some(moby_anim::JointModifier { scale: [s; 3], ..moby_anim::JointModifier::compose(target(l)?) })))
        .chain(m.joint_moves.iter().filter_map(|&(l, t)| Some(moby_anim::JointModifier { trans: t, ..moby_anim::JointModifier::compose(target(l)?) })))
        .chain(m.joint_nodes.iter().filter_map(|&(l, n)| Some(moby_anim::JointModifier { joint: target(l)?, ..n })))
        .collect()
}

/// The scene from the snapshot's parts (a free function, so the world can be borrowed mutably beside it).
pub fn scene_of<'a>(snap: &'a Option<Snapshot>, coll: &'a Arc<HashMap<i16, MobyCollision>>, cache: &'a Mutex<PoseCache>) -> Option<MobyScene<'a>> {
    snap.as_ref().map(|snapshot| MobyScene { mobys: snapshot, grid: &snapshot.grid, classes: coll, cache })
}

/// The mobys as the collision kernels see them, taken after the moby loop.
#[derive(Default)]
pub struct Snapshot {
    /// Runtime slot to its offset in the packed collision records.
    slots: Vec<usize>,
    mobys: Vec<CollMoby>,
    /// Jointed collision records, in packed slot order.
    poses: Vec<(usize, CollisionPose)>,
    grid: MobyGrid,
    joint_counts: Vec<u16>,
}

struct CollisionPose {
    class: Arc<MobyAnimClass>,
    state: AnimState,
    frame: Option<MobyFrame>,
    count: usize,
    evaluated: OnceLock<Vec<[u32; 4]>>,
}

impl CollisionPose {
    fn joints(&self) -> &[[u32; 4]] {
        self.evaluated.get_or_init(|| pose_joints(Some(&self.class), &self.state, self.frame.as_ref(), self.count))
    }
}

impl MobySource for Snapshot {
    fn moby(&self, id: usize) -> Option<CollMoby> { self.mobys.get(*self.slots.get(id)?).copied() }
    fn joints(&self, id: usize, count: usize) -> Vec<[u32; 4]> {
        let pose = self.slots.get(id).and_then(|slot| self.poses.binary_search_by_key(slot, |(id, _)| *id).ok());
        let mut v = pose.map_or_else(Vec::new, |index| self.poses[index].1.joints().to_vec());
        v.resize(count, [0; 4]);
        v
    }
}

// ---------------------------------------------------------------------------------------------------
// The created mobys' draw

/// The extra-instance set the created mobys draw with (crate::moby_render's dynamic slots, as R&C1's created mobys:
/// `ExtraMobys::show_slot`): a slot per moby.
#[derive(Resource)]
pub struct CreatedDraw {
    extra: ExtraMobys,
    /// Moby index → draw slot.
    slots: HashMap<usize, u32>,
    palette: Vec<u8>,
    palette_joints: [usize; DRAW_SLOTS],
    dense: Option<DenseCreatedPalette>,
    cull: bool,
    low_lod: bool,
}

struct DenseCreatedPalette {
    slots: Vec<usize>,
    bytes: Vec<u8>,
}

impl DenseCreatedPalette {
    fn new(level: &crate::level_load::LoadedLevel) -> Self {
        let slots = level.mobys.classes.iter().zip(&level.mobys.anim).map(|(class, anim)| {
            let packets = class.class.high_lod.iter().chain(&class.class.low_lod).chain(&class.class.metal)
                .chain(class.class.pieces.iter().flatten().flat_map(|piece| &piece.packets));
            let referenced = packets.flat_map(|packet| &packet.vertices)
                .flat_map(|vertex| vertex.skin.joints.into_iter().take(usize::from(vertex.skin.count)))
                .map(|joint| usize::from(joint) + 1)
                .max().unwrap_or(1);
            referenced.max(anim.joint_count.min(SLOT_JOINTS as usize))
        }).collect();
        Self { slots, bytes: Vec::new() }
    }

    fn append(&mut self, class: usize, frame: Option<&[moby_anim::Rows]>) -> u32 {
        let base = (self.bytes.len() / 64) as u32;
        let joints = self.slots.get(class).copied().unwrap_or(SLOT_JOINTS as usize);
        let frame = frame.unwrap_or(&[]);
        let count = frame.len().min(joints).min(SLOT_JOINTS as usize);
        for matrix in &frame[..count] { self.bytes.extend_from_slice(&crate::moby_anim::matrix_bytes(matrix)); }
        let identity = crate::moby_anim::matrix_bytes(&rc_formats::moby_anim::IDENTITY);
        for _ in count..joints { self.bytes.extend_from_slice(&identity); }
        base
    }
}

impl CreatedDraw {
    /// The entities created moby `moby` is drawn with (none before its first draw).
    pub fn entities_of(&self, moby: usize) -> Vec<Entity> { self.slots.get(&moby).map(|&s| self.extra.slot_entities(s)).unwrap_or_default() }

    pub fn new(level: &crate::level_load::LoadedLevel, buffers: &mut Assets<ShaderBuffer>) -> CreatedDraw {
        let records = vec![0u8; DRAW_SLOTS * moby_render::EXTRA_RECORD_SIZE];
        let dense = (cfg!(feature = "rg40xxh") && crate::render_compat::uses_data_textures()
            && std::env::var("RC_DENSE_EXTRA_PALETTE").as_deref() != Ok("0"))
            .then(|| DenseCreatedPalette::new(level));
        let (palette, asset) = if let Some(dense) = &dense {
            let max = dense.slots.iter().copied().max().unwrap_or(0).max(SLOT_JOINTS as usize);
            (Vec::new(), ShaderBuffer::bounded_texture(&[], DRAW_SLOTS * max * 64))
        } else {
            let palette = crate::moby_anim::identity_palette(DRAW_SLOTS as u32 * SLOT_JOINTS);
            let asset = ShaderBuffer::palette(&palette);
            (palette, asset)
        };
        let extra = ExtraMobys::new(level, &records, asset, buffers);
        let cull = cfg!(feature = "rg40xxh") && !std::env::var("RC_CULL_EXTRA_MOBYS").is_ok_and(|v| v.trim() == "0");
        let low_lod = cfg!(feature = "rg40xxh") && crate::moby_lod::lod_enabled()
            && std::env::var("RC_EXTRA_MOBY_LOD").as_deref() != Ok("0");
        CreatedDraw { extra, slots: HashMap::new(), palette, palette_joints: [0; DRAW_SLOTS], dense, cull, low_lod }
    }

    /// Draws every live created moby with a class of the level (state < 0x80, not hidden), and every placed one
    /// showing a break piece (rc_game::moby::Moby::slot_drawn; its instance is hidden then): its slot shown with its
    /// class (`show_slot`: the entities, the slot's look), its record from its rows, scale and position, its pose from
    /// its own animation, lit by its light word and ambient. Slots whose moby went away are hidden.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        mobys: &Mobys,
        level: &crate::level_load::LoadedLevel,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
        materials: &mut Assets<MobyMaterial>,
        buffers: &mut Assets<ShaderBuffer>,
        view: Option<(Vec3, [Vec3; 3], (f32, f32))>,
        regular_view: bool,
    ) {
        let lv = &level.mobys;
        let mut records = vec![0u8; DRAW_SLOTS * moby_render::EXTRA_RECORD_SIZE];
        let live = |m: &Moby| m.slot_drawn() && m.state < 0x80 && m.mode & 0x81 == 0 && m.o_class != 0;
        self.slots.retain(|id, _| mobys.world.mobys.get(*id).is_some_and(live));
        let mut shown = [false; DRAW_SLOTS];
        let mut joints = [0; DRAW_SLOTS];
        let mut palette_changed = false;
        if let Some(dense) = &mut self.dense { dense.bytes.clear(); }
        let metal_view = if crate::moby_lod::metal_enabled() { view } else { None };
        let selection_view = if (self.cull || self.low_lod) && regular_view { view } else { None };
        for m in mobys.world.mobys.iter().filter(|m| live(m)) {
            let id = m.index;
            let fallback;
            let c = match mobys.created.get(&id).filter(|c| c.serial == m.serial) {
                Some(c) => c,
                None => {
                    let Some(ci) = lv.classes.iter().position(|c| c.o_class == m.o_class as i32) else { continue };
                    let Some(ac) = lv.anim.get(ci) else { continue };
                    fallback = Created { class: ci, state: AnimState::spawn(ac), snapshot: None, serial: m.serial };
                    &fallback
                }
            };
            let Some(class) = lv.classes.get(c.class) else { continue };
            let h = &class.class.header;
            let inp = crate::moby_lod::ProcInput {
                position: m.pos, rows: m.rows, scale: m.scale, draw_distance: i32::MAX,
                lod_trans: h.lod_trans, shine_distance: m.shine, alpha: 0x80,
            };
            let anim = lv.anim.get(c.class);
            let mut low_lod = false;
            if let Some((eye, cam, tans)) = selection_view.filter(|_| {
                m.piece.is_none() && m.parent.is_none() && m.bangles == 0 && !m.drive
                    && m.manips.is_empty() && m.joint_scales.is_empty() && m.joint_moves.is_empty() && m.joint_nodes.is_empty()
                    && !mobys.shadow_casters.contains(&id)
            }) {
                let authored = crate::moby_lod::world_sphere(&inp, h.bsphere);
                let pose = anim.map_or(authored, |ac| {
                    crate::moby_lod::world_sphere(&inp, crate::moby_lod::seq_sphere(ac, &c.state, h.bsphere))
                });
                if authored[3] > 0.0 && pose[3] > 0.0 {
                    // Enclose both bounds and leave a margin for motion between simulation ticks.
                    let offset = Vec3::from_array(std::array::from_fn(|i| pose[i] - authored[i])).length();
                    let radius = pose[3].max(authored[3] + offset) + crate::game_camera::UNITS;
                    let centre = crate::moby_lod::view_centre(pose, eye, &cam);
                    if radius.is_finite() && centre.iter().all(|v| v.is_finite()) {
                        if self.cull && crate::moby_lod::camera_cull(centre, radius, tans).is_some() {
                            if let Some(&slot) = self.slots.get(&id) {
                                joints[slot as usize] = self.palette_joints[slot as usize];
                            }
                            continue;
                        }
                        let depth = crate::moby_lod::sphere_depth(centre, radius).clamp(0, crate::moby_lod::LOD_DEPTH_MAX);
                        low_lod = self.low_lod && !class.class.low_lod.is_empty() && depth > (i32::from(h.lod_trans) << 10);
                    }
                }
            }
            // A moby keeps its slot; a new one takes a free one (none free: not drawn this frame, the others still are).
            let slot = match self.slots.get(&id) {
                Some(&s) => s,
                None => {
                    let used: Vec<u32> = self.slots.values().copied().collect();
                    let Some(next) = (0..DRAW_SLOTS as u32).find(|s| !used.contains(s)) else { continue };
                    self.slots.insert(id, next);
                    next
                }
            };
            let model = moby_render::extra_model(m.rows, m.scale, m.pos);
            // MobyProc's shine gate (crate::moby_lod, the moby's `+0x63`): the metal pass (chrome, glass: the ship's
            // canopy) within its distance, with its sphere-map basis.
            let (shine, e) = metal_view.map_or((0, [[0.0; 3]; 3]), |(eye, cam, tans)| {
                let Some(ac) = anim else { return (0, [[0.0; 3]; 3]) };
                let sphere = crate::moby_lod::world_sphere(&inp, crate::moby_lod::seq_sphere(ac, &c.state, h.bsphere));
                let v = crate::moby_lod::view_centre(sphere, eye, &cam);
                match crate::moby_lod::moby_proc_view(v, sphere[3], &inp, tans) {
                    Ok(p) if p.shine > 0 => (p.shine, crate::moby_lod::shine_basis(sphere, eye, &cam, &inp.rows)),
                    _ => (0, [[0.0; 3]; 3]),
                }
            });
            let look = moby_render::SlotLook { model, alpha: m.alpha, fading: false, mode: m.mode, glow: m.glow, shine, e, late: mobys.shadow_casters.contains(&id), piece: m.piece, bangles: m.bangles, low_lod };
            self.extra.show_slot(commands, level, slot, Some((class, look)), meshes, images, materials, buffers);
            shown[slot as usize] = true;
            let rigid = low_lod && h.low_lod_joint_count == 0 && shine == 0;
            let evaluated;
            let frame = if rigid {
                None
            } else if let Some(frame) = mobys.skinned.get(&id) {
                Some(frame)
            } else {
                let mods = moby_mods(&mobys.chains.targets, m);
                let pose = |ac: &MobyAnimClass| if mods.is_empty() { moby_anim::evaluate_with_snapshot(ac, &c.state, c.snapshot.as_ref()) } else { moby_anim::evaluate_posed(ac, &c.state, c.snapshot.as_ref(), &[], &mods) };
                evaluated = anim.map(Arc::as_ref).map(pose);
                evaluated.as_ref()
            };
            let palette_base = if let Some(dense) = &mut self.dense {
                if rigid { 0 } else { dense.append(c.class, frame.map(Vec::as_slice)) }
            } else {
                let base = slot * SLOT_JOINTS;
                if let Some(frame) = frame {
                    let count = frame.len().min(SLOT_JOINTS as usize);
                    joints[slot as usize] = count;
                    let at = base as usize * 64;
                    for (dst, matrix) in self.palette[at..at + count * 64].chunks_exact_mut(64).zip(frame) {
                        let want = crate::moby_anim::matrix_bytes(matrix);
                        if dst != want {
                            dst.copy_from_slice(&want);
                            palette_changed = true;
                        }
                    }
                }
                base
            };
            let lights = moby_lights(lv, m.rows, m.light, m.ambient);
            let rec = moby_render::extra_record(&model, lights.as_ref(), palette_base);
            let at = slot as usize * moby_render::EXTRA_RECORD_SIZE;
            records[at..at + rec.len()].copy_from_slice(&rec);
        }
        for (slot, (&count, old_count)) in joints.iter().zip(&mut self.palette_joints).enumerate() {
            if !shown[slot] { self.extra.show_slot(commands, level, slot as u32, None, meshes, images, materials, buffers); }
            if count < *old_count {
                let at = slot * SLOT_JOINTS as usize * 64;
                let identity = crate::moby_anim::matrix_bytes(&rc_formats::moby_anim::IDENTITY);
                for matrix in self.palette[at + count * 64..at + *old_count * 64].chunks_exact_mut(64) {
                    matrix.copy_from_slice(&identity);
                }
                palette_changed = true;
            }
            *old_count = count;
        }
        if let Some(dense) = &self.dense {
            crate::asset_write::set_buffer(buffers, &self.extra.palette, &dense.bytes);
        } else if palette_changed {
            crate::asset_write::set_buffer(buffers, &self.extra.palette, &self.palette);
        }
        crate::asset_write::set_buffer(buffers, &self.extra.instances, &records);
    }
}
