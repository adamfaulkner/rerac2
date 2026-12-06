//! Tie LOD as the game does it: `TieProc` (boot 0x235be8, level01 0x2a9a90) replayed on the CPU every
//! frame for every tie instance, and the per-instance VU1 quadword 4 it uploads (the fat-vertex morph
//! factor and the colour weights of programs 13507 / 224979). Spec: docs/formats/tie_rac1.md §3.5; the
//! shader side is in `assets/shaders/tie.wgsl`, the meshes and material in `tie_render.rs`.
//!
//! Per instance and frame (`update_tie_lods`) two `vec4<u32>` go into a storage buffer every tie
//! material binds (index = instance index = `MeshTag`). The occlusion test (tie +0x18/+0x19 against the
//! frame mask, crate::occlusion) comes first; an occluded instance gets the culled record:
//! x = LOD (0..2, [`LOD_CULLED`] = not drawn) | F << 8 (the GS fog value `TieProc` puts in qw 5.w),
//! y = k (f32 bits), z = qw4.w = 256·k, w = qw4.z = 256 − 256·k (the VU colour weights, f32 bits); the
//! second word is the wind shear (x, y = sx, sy, f32 bits; 0 without sway). The vertex shader drops the
//! vertices of the other LODs and draws fat vertices at `position + k·delta` (Going Commando's light pass gives every
//! vertex one colour, so the qw4 colour weights blend nothing); a swaying instance also shears the morphed position
//! by its `(sx, sy)` exactly like `ShrubProc` does for shrubs (`rc_formats::tie::wind_sway`).
//!
//! **CPU culling.** An instance `TieProc` does not draw (occluded or culled) also gets `Visibility::Hidden` on
//! its part entities, written only when its state changes, so Bevy does not queue it and the GPU does not
//! run its vertices (all three LODs) just to drop them. The vertex shader's `LOD_CULLED` test stays as the
//! backstop; the per-instance rules are unchanged. The written state takes effect the same frame (the system
//! runs before `VisibilitySystems::VisibilityPropagate`).
//!
//! Environment: `RC_TIE_LOD=0` forces every drawn instance to LOD 0 with k = 0 (culling unchanged);
//! `RC_TIE_LOD_TINT=1` tints LOD 1 red and LOD 2 blue; `RC_TIE_CPU_CULL=0` leaves culled instances visible
//! to Bevy (the vertex shader alone drops them, as before).

use crate::game_camera::{self, LevelFog, NEAR, UNITS};
use bevy::prelude::*;
use crate::vertex_data::ShaderBuffer;
use rc_formats::occlusion::OcclBits;
use rc_formats::tfrag_light::ps2;

/// LOD code of an instance `TieProc` does not draw this frame.
pub const LOD_CULLED: u32 = 3;
/// 256.0: the colour-weight scale (`lui at, 0x4380`).
const F256: u32 = 0x4380_0000;

/// What `TieProc` decides for one drawn instance: the packet list (`lod`) and VU1 qw4 = (k, −, z, w).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TieLodPick {
    pub lod: u32,
    /// Morph factor (qw4.x): fat vertices are drawn at `position + k·delta`.
    pub k: f32,
    /// qw4.w = 256·k: weight of the fat vertex's averaged second/third colour.
    pub w: f32,
    /// qw4.z = 256 − 256·k (VU adder: w + z lies in [256, 256 + 2^-16)): weight of its first colour.
    pub z: f32,
}

impl TieLodPick {
    /// The static paths store qw4 = (0, 0, 256.0, 0) (`por at, zero, zero; lui at, 0x4380; prot3w at, at`).
    fn fixed(lod: u32) -> Self { TieLodPick { lod, k: 0.0, w: 0.0, z: 256.0 } }
    /// The morph paths: `vdiv Q`, qw4 = (Q, 0, 256 − 256·Q, 256·Q) (`vmulq.w`, `vaddq.x`, `vsubw.z`, VU0 FMAC).
    fn morph(lod: u32, num: u32, den: u32) -> Self {
        let q = ps2::div(num, den);
        let w = ps2::mul(F256, q);
        let z = ps2::sub(F256, w);
        TieLodPick { lod, k: f32::from_bits(q), w: f32::from_bits(w), z: f32::from_bits(z) }
    }
}

/// `TieProc` pass 2 (boot 0x236288..0x2364c8) for an instance at view depth `depth` (= max(0, z) of its
/// bounding-sphere centre, world units) and the class `near/mid/far_dist` (header 0x10, `lqc2 vf16`):
/// `vf2 = dists − depth`, then by sign bit
/// * near − depth ≥ 0: LOD 0, k = 0;
/// * far − depth < 0: LOD 2, k = 0;
/// * mid − depth ≥ 0: LOD 0, k = (depth − near) / (mid − near);
/// * otherwise: LOD 1, k = (depth − mid) / (far − mid).
pub fn tie_lod(depth: f32, dists: [f32; 3]) -> TieLodPick {
    let [near, mid, far] = dists.map(f32::to_bits);
    let d = depth.to_bits();
    let (dn, dm, df) = (ps2::sub(near, d), ps2::sub(mid, d), ps2::sub(far, d));
    let neg = |x: u32| x & ps2::SIGN != 0;
    if !neg(dn) { return TieLodPick::fixed(0); }
    if neg(df) { return TieLodPick::fixed(2); }
    if !neg(dm) { return TieLodPick::morph(0, ps2::sub(0, dn), ps2::sub(mid, near)); }
    TieLodPick::morph(1, ps2::sub(0, dm), ps2::sub(far, mid))
}

/// `TieProc` pass 1 (boot 0x235f1c..0x236040) on the camera-space bounding sphere `p` (x = right,
/// y = down, z = forward, world units) with radius `r` and draw distance `dist` (instance distance,
/// already `pminw`ed with the 720.0 cap): `None` when culled, else the depth pass 2 uses, max(0, z)
/// (`vmax.z vf1, vf0, vf2` then `vmr32.xy`).
/// * `dist` = 0 (`beq v0, zero`), `(dist − r) − (z − r) < 0` (beyond the draw distance) or
///   `n/1024 − (z + r) ≥ 0` (wholly in front of the near plane): culled;
/// * wholly outside a side plane, `tan·z − (|x| − r·kf) < 0` (x and y; vf20 = 0x18cdb0, vf22 = 0x18cee0,
///   as for tfrags): culled.
///
/// The occlusion bits (+0x18/+0x19 against the mask copy at 0x70003000, level01 0x2a9dd8..0x2a9e2c) are
/// tested before this, in `update_tie_lods`. Not modelled: the guard-band box test that sends an instance
/// to the clipping program 224979 (same LOD and qw4, the GPU clips instead).
#[cfg(test)]
fn tie_cull(p: Vec3, r: f32, dist: f32, tans: (f32, f32)) -> Option<f32> {
    cull(p, &[Vec3::X, Vec3::Y, Vec3::Z], r, dist, tans, plane_scale(tans))
}

fn plane_scale((tx, ty): (f32, f32)) -> (f32, f32) {
    ((1.0 + tx * tx).sqrt(), (1.0 + ty * ty).sqrt())
}

fn cull(delta: Vec3, rows: &[Vec3; 3], r: f32, dist: f32, (tx, ty): (f32, f32), (kx, ky): (f32, f32)) -> Option<f32> {
    if dist.to_bits() == 0 { return None; }
    let depth = rows[2].dot(delta);
    if (dist - r) - (depth - r) < 0.0 || NEAR / UNITS - (depth + r) >= 0.0 { return None; }
    if tx * depth - (rows[0].dot(delta).abs() - r * kx) < 0.0
        || ty * depth - (rows[1].dot(delta).abs() - r * ky) < 0.0 { return None; }
    Some(depth.max(0.0))
}

/// The per-instance GS fog value: `vadda.y ACC, vf18, vf0; vmaddx.y vf4, vf1, vf18` =
/// `cf24 + depth·cf20`, `vminibcz` with In, `vmaxy.w` with If (vf18 = view context 0x18cf20 =
/// (cf20, cf24, In, If), `UpdateViewContext`), then `ftoi4` into XYZF2 (truncated).
#[cfg(test)]
fn fog_value(depth: f32, fog: &LevelFog) -> u32 { fog_at(depth, fog_coefficients(fog)) }

fn fog_coefficients(fog: &LevelFog) -> [u32; 4] {
    let [dn, df, i_n, i_f] = [fog.near_dist, fog.far_dist, fog.near_intensity, fog.far_intensity].map(f32::to_bits);
    let range = ps2::sub(df, dn);
    let cf20 = ps2::div(ps2::sub(i_f, i_n), ps2::mul(range, 0x3a80_0000));
    let cf24 = ps2::sub(i_n, ps2::mul(ps2::mul(dn, 0x3a80_0000), cf20));
    [cf20, cf24, i_n, i_f]
}

fn fog_at(depth: f32, [cf20, cf24, i_n, i_f]: [u32; 4]) -> u32 {
    let f = ps2::max(ps2::min(ps2::add(cf24, ps2::mul(depth.to_bits(), cf20)), i_n), i_f);
    f32::from_bits(f).clamp(0.0, 255.0) as u32
}

/// Per-instance inputs of the replay.
#[derive(Clone, Copy, Debug)]
pub struct TieLodInput {
    /// World bounding-sphere centre (game coordinates) and radius (`tie_light::instance_centre`).
    pub sphere: [f32; 4],
    /// Draw distance after the 720.0 cap; 0 = never drawn (also used for instances without a class).
    pub dist: f32,
    /// Class `near/mid/far_dist`.
    pub dists: [f32; 3],
    /// A retail mesh LOD chosen for the constrained handheld renderer.
    pub fixed_lod: Option<u32>,
    /// One bit per LOD with renderable triangles.
    pub mesh_lods: u8,
    /// Wind sway: `(mode, origin)` with `mode = (flags_24 & 6) >> 1` and the origin in game coordinates, for
    /// instances of a class `TieProc` sways (`flags_24 & 9 == 0`, mode ≠ 0).
    pub sway: Option<(u16, [f32; 3])>,
}

/// The buffer `update_tie_lods` writes and what it needs.
#[derive(Resource)]
pub struct TieLodState {
    pub buffer: Handle<ShaderBuffer>,
    inputs: Vec<TieLodInput>,
    /// Per instance (gameplay order): the load-time occlusion word, runtime tie +0x18.
    occl: Vec<OcclBits>,
    /// The fog `fog_value` uses; the game tick keeps it equal to the frame's `GameFog`.
    pub(crate) fog: LevelFog,
    force_lod0: bool,
    last_hist: [usize; 6],
    /// Per instance: its part entities (none for instances that are never drawn).
    entities: Vec<Vec<Entity>>,
    /// Per instance: whether its entities are currently shown (`Visibility::Inherited`).
    shown: Vec<bool>,
    lods: Vec<u32>,
    /// `RC_TIE_CPU_CULL` (default on).
    cpu_cull: bool,
    /// Wind sway on (`RC_SWAY`, the shrub switch; default on).
    sway: bool,
    /// The handheld with wind disabled stores one vector per instance.
    compact: bool,
    words: Vec<u32>,
    /// The point-light lists and bank following the full layout's instance words.
    tail: Vec<u8>,
    /// Per instance: hidden by the level's objects (the runtime tie's `+0x1e` bit 2; Going Commando's
    /// `MobyWorld::hidden_ties`): drawn as culled. R&C1 never hides one.
    hidden: Vec<bool>,
    /// The static instance records (crate::tie_render's storage buffer, [`RECORD_BYTES`] each) and their bytes, for
    /// the instances the game moves (Going Commando's carriers: `MobyWorld::moved_ties`); rewritten when dirty.
    records: Option<(Handle<ShaderBuffer>, Vec<u8>)>,
    records_dirty: bool,
}

/// One static instance record of crate::tie_render (`TieInst`: model, centre + distance, misc).
pub const RECORD_BYTES: usize = 96;

pub fn compact_records() -> bool {
    static COMPACT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COMPACT.get_or_init(|| cfg!(feature = "rg40xxh") && std::env::var("RC_SWAY").as_deref() == Ok("0"))
}

impl TieLodState {
    pub fn new(inputs: Vec<TieLodInput>, occl: Vec<OcclBits>, fog: LevelFog, buffers: &mut Assets<ShaderBuffer>) -> Self {
        assert_eq!(inputs.len(), occl.len(), "one occlusion word per tie instance");
        let compact = compact_records();
        let stride = if compact { 4 } else { 8 };
        let init: Vec<u32> = inputs.iter().flat_map(|_| [LOD_CULLED, 0, 0, 0, 0, 0, 0, 0].into_iter().take(stride)).collect();
        // After the instance words: every nibble list empty (0xffff), an empty bank (crate::world_lights).
        let mut tail = Vec::new();
        if !compact {
            tail.resize(inputs.len() * 16 + crate::world_lights::BANK_BYTES, 0);
            for record in tail[..inputs.len() * 16].chunks_exact_mut(16) {
                record[..4].copy_from_slice(&0xffffu32.to_le_bytes());
            }
        }
        let mut data = u32_bytes(&init);
        data.extend_from_slice(&tail);
        // MAIN_WORLD too: rewritten every frame at the same size (see tfrag_lod).
        let buffer = buffers.add(ShaderBuffer::dynamic(&data));
        let force_lod0 = std::env::var("RC_TIE_LOD").is_ok_and(|v| v.trim() == "0");
        let cpu_cull = !std::env::var("RC_TIE_CPU_CULL").is_ok_and(|v| v.trim() == "0");
        let n = inputs.len();
        TieLodState {
            buffer, inputs, occl, fog, force_lod0, last_hist: [usize::MAX; 6], entities: vec![Vec::new(); n], shown: vec![true; n], lods: vec![LOD_CULLED; n], cpu_cull, sway: sway_enabled(), compact, words: init, tail,
            hidden: vec![false; n], records: None, records_dirty: false,
        }
    }

    pub fn cpu_lods(&self) -> &[u32] { &self.lods }

    /// crate::world_lights: the ties' nibble lists and the bank bytes, into the buffer after the instance words.
    pub fn set_point_lights(&mut self, lists: &[u16], bank: &[u8], buffers: &mut Assets<ShaderBuffer>) {
        if self.compact { return; }
        let n = self.inputs.len();
        for (i, &l) in lists.iter().take(n).enumerate() { self.tail[i * 16..i * 16 + 4].copy_from_slice(&(l as u32).to_le_bytes()); }
        self.tail[n * 16..n * 16 + bank.len()].copy_from_slice(bank);
        // Only a changed tail marks the buffer (crate::asset_write: every get_mut is an upload).
        let same = buffers.get(&self.buffer).and_then(|b| b.data.as_deref()).is_some_and(|d| d.len() >= self.tail.len() && d[d.len() - self.tail.len()..] == self.tail[..]);
        if same { return; }
        if let Some(mut buf) = buffers.get_mut(&self.buffer) {
            if let Some(d) = buf.data.as_mut() {
                let at = d.len() - self.tail.len();
                d[at..].copy_from_slice(&self.tail);
            }
        }
    }

    /// The static instance records and their bytes (crate::tie_render), for [`TieLodState::move_instance`].
    pub fn set_records(&mut self, buffer: Handle<ShaderBuffer>, bytes: Vec<u8>) { self.records = Some((buffer, bytes)); }

    /// Instance `ii` hidden (or shown again) by the level's objects.
    pub fn set_hidden(&mut self, ii: usize, hidden: bool) {
        if let Some(h) = self.hidden.get_mut(ii) { *h = hidden; }
    }

    /// Instance `ii` recoloured by the level's objects (Going Commando's `0x3701d0`): its self-lit colour (the vertices
    /// of the class's self-lit lists) becomes `rgb` with its two low bits dropped (the game keeps `rgb >> 2` in the
    /// low bits of the record's sphere words and the light pass shifts it back), the class's alpha kept. An instance
    /// whose class has no self-lit colour does not change.
    pub fn set_colour(&mut self, ii: usize, rgb: [u8; 3]) {
        let Some((_, bytes)) = &mut self.records else { return };
        let at = ii * RECORD_BYTES;
        let Some(record) = bytes.get_mut(at..at + RECORD_BYTES) else { return };
        if record[88..92] == [0xff; 4] { return; }
        let want = rgb.map(|byte| byte & !3);
        if record[92..95] != want {
            record[92..95].copy_from_slice(&want);
            self.records_dirty = true;
        }
    }

    /// Instance `ii` moved to the game matrix `m` (columns: the rows and the position, `[3][3]` = 1): its record's
    /// model, its bounding sphere (the class sphere `bsphere` through `m`, `tie_light::instance_centre`'s rule) for
    /// the culls and the record, its sway origin. Returns the new model (the entities' transform) and its entities.
    pub fn move_instance(&mut self, ii: usize, m: [[f32; 4]; 4], bsphere: [f32; 4]) -> Option<(Mat4, &[Entity])> {
        let inp = self.inputs.get_mut(ii)?;
        let mut m = m;
        m[3][3] = 1.0;
        let model = crate::tie_render::axes() * Mat4::from_cols_array_2d(&m);
        let c: [f32; 3] = std::array::from_fn(|k| m[0][k] * bsphere[0] + m[1][k] * bsphere[1] + m[2][k] * bsphere[2] + m[3][k]);
        let len = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let r = bsphere[3] * len(m[0]).max(len(m[1])).max(len(m[2]));
        inp.sphere = [c[0], c[1], c[2], r];
        if let Some((_, o)) = inp.sway.as_mut() { *o = [m[3][0], m[3][1], m[3][2]]; }
        if let Some((_, bytes)) = self.records.as_mut() {
            let at = ii * RECORD_BYTES;
            if let Some(rec) = bytes.get_mut(at..at + RECORD_BYTES) {
                for (k, v) in model.to_cols_array().iter().enumerate() { rec[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes()); }
                let centre = crate::tfrag_render::game_to_bevy(c);
                for (k, v) in [centre.x, centre.y, centre.z].iter().enumerate() { rec[64 + 4 * k..68 + 4 * k].copy_from_slice(&v.to_le_bytes()); }
                rec[80..84].copy_from_slice(&r.to_le_bytes());
                self.records_dirty = true;
            }
        }
        Some((model, self.entities.get(ii).map_or(&[][..], |e| &e[..])))
    }

    /// Instance `ii`'s part entities (spawned visible).
    pub fn set_entities(&mut self, ii: usize, entities: Vec<Entity>) {
        if let Some(e) = self.entities.get_mut(ii) { *e = entities; }
    }
}

/// `RC_TIE_LOD_TINT=1`.
pub fn tint_enabled() -> bool { std::env::var("RC_TIE_LOD_TINT").is_ok_and(|v| v.trim() == "1") }

/// One instance's record: (LOD | F << 8, k, w, z). `scale`: the Detail distance option on the class LOD distances
/// (crate::graphics; 1 = the game's, the draw distance is never scaled).
fn record(inp: &TieLodInput, eye: Vec3, rows: &[Vec3; 3], fog: [u32; 4], force_lod0: bool, planes: ((f32, f32), (f32, f32)), scale: f32) -> ([u32; 4], usize) {
    let [x, y, z, r] = inp.sphere;
    let d = Vec3::new(x, y, z) - eye;
    let Some(depth) = cull(d, rows, r, inp.dist, planes.0, planes.1) else { return ([LOD_CULLED, 0, 0, 0], 0) };
    let dists = if scale == 1.0 { inp.dists } else { inp.dists.map(|d| d * scale) };
    let pick = if let Some(lod) = inp.fixed_lod { TieLodPick::fixed(lod) }
        else if force_lod0 { TieLodPick::fixed(0) } else { tie_lod(depth, dists) };
    // Some classes stop at LOD 0 or 1. Keep the closest available mesh if
    // the distance calls for one that has no packets.
    let pick = if inp.mesh_lods & (1 << pick.lod) != 0 { pick }
        else if let Some(lod) = (0..=pick.lod).rev().chain(pick.lod + 1..3)
            .find(|&lod| inp.mesh_lods & (1 << lod) != 0) { TieLodPick::fixed(lod) }
        else { return ([LOD_CULLED, 0, 0, 0], 0) };
    let bin = match (pick.lod, pick.w != 0.0) { (0, false) => 1, (0, true) => 2, (1, _) => 3, _ => 4 };
    ([pick.lod | fog_at(depth, fog) << 8, pick.k.to_bits(), pick.w.to_bits(), pick.z.to_bits()], bin)
}

/// `RC_SWAY` (default on; the shrub renderer reads the same switch).
fn sway_enabled() -> bool { !std::env::var("RC_SWAY").is_ok_and(|v| v.trim() == "0") }

/// Low bits of the EE address of a tie's 0x40-byte matrix block (`TieProc`: `(block >> 9) & 0x1ff`). Only
/// bits 9..17 reach the sway phase; the heap base is run-time state, taken as 0 (as in `shrub_render`).
const SWAY_BLOCK_BASE: u32 = 0;

pub fn update_tie_lods(
    state: Option<ResMut<TieLodState>>,
    occl: Option<ResMut<crate::occlusion::OcclusionFrame>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    cams: Query<(&Transform, Option<&Projection>), With<crate::fly_cam::FlyCam>>,
    (time, fixed, gfx): (Res<Time>, Res<Time<Fixed>>, Res<crate::graphics::GraphicsSettings>),
    mut last_print: Local<f32>,
    mut vis: Query<&mut Visibility>,
) {
    let scale = if cfg!(feature = "rg40xxh") && crate::level_load::level_index() == 1 {
        1.0
    } else {
        gfx.detail.lod_scale()
    };
    let (Some(mut state), Some((cam, proj))) = (state, cams.iter().next()) else { return };
    let _timing = crate::benchmark::scope(crate::benchmark::Phase::TieLod);
    let tans = game_camera::projection_tans(proj);
    let planes = (tans, plane_scale(tans));
    let fog = fog_coefficients(&state.fog);
    let (eye, [fwd, left, up]) = (game_camera::game_eye(cam), game_camera::game_rows(cam));
    let rows = [-left, -up, fwd];
    // The game's frame counter: one per 60 Hz game frame (the same `Time<Fixed>` the shrub sway and moby
    // animation use).
    let tick = (fixed.elapsed().as_nanos() / fixed.timestep().as_nanos().max(1)) as u32;
    // hist: occluded, culled, LOD0, LOD0 morphing, LOD1, LOD2.
    let mut hist = [0usize; 6];
    let stride = if state.compact { 4 } else { 8 };
    let mut words = std::mem::take(&mut state.words);
    let mut changed = false;
    let mask = occl.as_ref().map(|o| o.mask);
    for (ii, ((inp, bits), dst)) in state.inputs.iter().zip(&state.occl).zip(words.chunks_exact_mut(stride)).enumerate() {
        // TieProc: `mask[+0x19] & +0x18 == 0 → next`, before the draw-distance and sphere tests.
        if state.hidden[ii] || mask.as_ref().is_some_and(|m| !bits.visible(m)) {
            hist[0] += 1;
            let hidden = &[LOD_CULLED, 0, 0, 0, 0, 0, 0, 0][..stride];
            changed |= dst != hidden;
            dst.copy_from_slice(hidden);
            continue;
        }
        let (rec, bin) = record(inp, eye, &rows, fog, state.force_lod0, planes, scale);
        hist[bin + 1] += 1;
        changed |= dst[..4] != rec;
        dst[..4].copy_from_slice(&rec);
        if state.compact { continue; }
        // `TieProc`'s sway block: the same shear as `ShrubProc`'s, phased by the matrix block's 512-byte page.
        let sway = match inp.sway {
            Some((mode, origin)) if state.sway => {
                let block = SWAY_BLOCK_BASE.wrapping_add((ii as u32).wrapping_mul(0x40));
                let rel = [origin[0] - eye.x, origin[1] - eye.y, origin[2] - eye.z];
                match rc_formats::tie::wind_sway(mode, block, tick, rel) {
                    Some([sx, sy]) => [sx.to_bits(), sy.to_bits(), 0, 0],
                    None => [0; 4],
                }
            }
            _ => [0; 4],
        };
        dst[4..].copy_from_slice(&sway);
    }
    // Show / hide the instances whose drawn state changed (x & 0xff is the LOD, LOD_CULLED = not drawn).
    {
        let st = &mut *state;
        for (ii, rec) in words.chunks_exact(stride).enumerate() {
            st.lods[ii] = rec[0] & 0xff;
            let drawn = st.lods[ii] != LOD_CULLED;
            if !st.cpu_cull || drawn == st.shown[ii] || st.entities[ii].is_empty() { continue; }
            st.shown[ii] = drawn;
            let want = if drawn { Visibility::Inherited } else { Visibility::Hidden };
            for &e in &st.entities[ii] {
                if let Ok(mut v) = vis.get_mut(e) { *v = want; }
            }
        }
    }
    if let Some(mut o) = occl {
        o.ties = crate::occlusion::CullCounts { occluded: hist[0], culled: hist[1], drawn: hist[2..].iter().sum() };
    }
    if cfg!(target_endian = "little") && state.compact {
        if changed { crate::asset_write::set_buffer(&mut buffers, &state.buffer, bytemuck::cast_slice(&words)); }
    } else {
        let mut data = u32_bytes(&words);
        data.extend_from_slice(&state.tail);
        crate::asset_write::set_buffer(&mut buffers, &state.buffer, &data);
    }
    state.words = words;
    if std::mem::take(&mut state.records_dirty) {
        if let Some((b, bytes)) = &state.records { crate::asset_write::set_buffer(&mut buffers, b, bytes); }
    }
    if hist != state.last_hist && time.elapsed_secs() - *last_print >= 1.0 {
        *last_print = time.elapsed_secs();
        state.last_hist = hist;
        println!(
            "tie LODs: occluded {}, culled {}, LOD0 {} + {} morphing, LOD1 {} (morphing), LOD2 {}",
            hist[0], hist[1], hist[2], hist[3], hist[4], hist[5]
        );
    }
}

fn u32_bytes(v: &[u32]) -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    const D: [f32; 3] = [10.0, 20.0, 30.0];

    fn close(a: f32, b: f32) -> bool { (a - b).abs() < 1e-5 }

    #[test]
    fn lod_boundaries() {
        let p = |d: f32| tie_lod(d, D);
        assert_eq!(p(0.0), TieLodPick::fixed(0));
        assert_eq!(p(10.0), TieLodPick::fixed(0)); // near − depth = +0: not negative
        let a = p(12.5);
        assert!(a.lod == 0 && close(a.k, 0.25) && close(a.w, 64.0) && close(a.z, 192.0), "{a:?}");
        let b = p(20.0); // mid − depth = +0: still LOD 0, fully morphed
        assert!(b.lod == 0 && b.k == 1.0 && b.w == 256.0 && b.z == 0.0, "{b:?}");
        let c = p(20.5);
        assert!(c.lod == 1 && close(c.k, 0.05), "{c:?}");
        let e = p(30.0); // far − depth = +0: LOD 1 at k = 1, not LOD 2
        assert!(e.lod == 1 && e.k == 1.0, "{e:?}");
        assert_eq!(p(30.01), TieLodPick::fixed(2));
        assert_eq!(p(719.0), TieLodPick::fixed(2));
        // k stays in (0, 1] on the morph paths.
        for i in 1..4000 {
            let t = tie_lod(10.0 + i as f32 * 0.005, D);
            assert!(t.k > 0.0 && t.k <= 1.0 && t.w + t.z > 255.99 && t.w + t.z < 256.01, "{t:?}");
        }
        // 10/20/1024 classes (the other common Novalis set) morph LOD 1 over 20..1024.
        let f = tie_lod(522.0, [10.0, 20.0, 1024.0]);
        assert!(f.lod == 1 && close(f.k, 0.5), "{f:?}");
        // The tests run in the game's order: far < depth wins over depth <= mid.
        assert_eq!(tie_lod(15.0, [10.0, 20.0, 12.0]), TieLodPick::fixed(2));
    }

    #[test]
    fn a_missing_far_lod_keeps_the_last_available_mesh() {
        let inp = TieLodInput {
            sphere: [0.0, 0.0, 50.0, 5.0], dist: 720.0, dists: D,
            fixed_lod: None, mesh_lods: 0b011, sway: None,
        };
        let tans = crate::game_camera::default_tans();
        let (rec, _) = record(&inp, Vec3::ZERO, &[Vec3::X, Vec3::Y, Vec3::Z],
            [0; 4], false, (tans, plane_scale(tans)), 1.0);
        assert_eq!(rec[0] & 0xff, 1);
    }

    #[test]
    fn culling() {
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, 50.0), 5.0, 720.0, crate::game_camera::default_tans()), Some(50.0));
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, 50.0), 5.0, 0.0, crate::game_camera::default_tans()), None);
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, 50.0), 5.0, 49.0, crate::game_camera::default_tans()), None); // centre beyond the draw distance
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, 50.0), 5.0, 50.0, crate::game_camera::default_tans()), Some(50.0));
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, -10.0), 5.0, 720.0, crate::game_camera::default_tans()), None); // behind
        assert_eq!(tie_cull(Vec3::new(0.0, 0.0, -2.0), 5.0, 720.0, crate::game_camera::default_tans()), Some(0.0)); // straddles the camera: depth 0
        assert_eq!(tie_cull(Vec3::new(100.0, 0.0, 50.0), 5.0, 720.0, crate::game_camera::default_tans()), None); // right of the frustum
        assert!(tie_cull(Vec3::new(33.0, 0.0, 50.0), 5.0, 720.0, crate::game_camera::default_tans()).is_some()); // overlaps the side plane
    }

    #[test]
    fn fog_matches_the_tfrag_line() {
        // Novalis: F = 255 at depth 0 down to 102 at 240 units, linear in depth.
        let fog = LevelFog { color: [105, 127, 180], near_dist: 0.0, far_dist: 245760.0, near_intensity: 255.0, far_intensity: 102.0 };
        assert_eq!(fog_value(0.0, &fog), 255);
        assert_eq!(fog_value(120.0, &fog), 178); // 255 − 76.5, truncated
        assert_eq!(fog_value(240.0, &fog), 102);
        assert_eq!(fog_value(700.0, &fog), 102);
    }
}
