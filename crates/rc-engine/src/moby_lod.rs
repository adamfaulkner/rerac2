//! MobyProc's per-frame decisions for one moby, replayed on the CPU: the draw-distance / near / frustum
//! sphere culls, the LOD pick, the distance alpha fade and the metal ("shine") pass gate, plus the shine
//! pass's sphere-map basis E. Boot `fun_00211808` (level01 `MobyProc` 0x26a7a0); addresses below are boot
//! addresses. Notes: docs/plan/moby_skinning_lighting.md §9, docs/plan/moby_render_notes.md §7.
//!
//! Per moby (0x211b60..0x211ea0), with v = camera-space bounding-sphere centre and r its radius, both in
//! integer units (game units × 1024), after the occlusion test (crate::moby_render::update_moby_occlusion):
//! * dd = min(moby+0x32 (s16), [`DRAW_DISTANCE_CAP`]) (`pminw` with 0x15ff30); culled when
//!   `(itof(dd << 10) − r) − (v.z − r) < 0` (beyond the draw distance; the radius cancels), when
//!   `n − (v.z + r) ≥ 0` (n = 32, wholly in front of the near plane), or when
//!   `tan·v.z − (|v.x|, |v.y|) − r·k) < 0` (wholly outside a side plane; vf20 = 0x18cdb0, vf22 = 0x18cee0).
//! * fade = min(ftoi0((dd·1024 − r) − (v.z − r)) >> 7, 0x80): the last 16 units of the draw distance fade
//!   linearly. Ambient α lane (job +0xb0, the vertex alpha) = (fade · moby+0x23) >> 7 (0x211cdc..0x211d60).
//!   While fade < 0x80, mode bit 3 is set and the moby's packets are drawn with TEST_1 = 0x5360b + 0x80 −
//!   0x600 = **0x5308b** (AREF 0x08) instead of 0x5360b (0x21242c), restored after the last packet (0x212488).
//! * LOD (0x211e18..0x211e9c): low when `clamp(ftoi0(v.z − r), 0, 0x30000) > lod_trans << 10`, lod_trans =
//!   moby+0x72 = class byte 0xe (`InitMobyInstance`). No hysteresis. The clamp makes lod_trans ≥ 192
//!   (0xff on every class without a low LOD) mean "never". High: packets 0..class[4], job joint count
//!   class[8]; low: packets class[4]..class[4]+class[5], joint count **class[9]**, so `MobyAnimEval` fills
//!   the first class[9] palette slots only (joint count 0: the identity at slot 0), and the low-LOD packets
//!   only reference those slots (checked on the disc by the test below).
//! * Shine (0x212968): when moby+0x73 ≠ 0 (0x18 for a class with metal packets), m = (moby+0x73 << 10) −
//!   ftoi0(v.z − r) (not clamped); m ≤ 0 → no metal pass; else shine alpha = min(m >> 7, 0x80): full within
//!   8 units, fading out at 24 units.
//! * Glow list (level01 0x26b890..0x26b8f8, entered from 0x26b2a0 when moby+0x34 & 0x10): for the drawn LOD's packets
//!   from index class[0xa] (high) / class[0xb] (low) to the end of that list, MobyProc appends a 16-byte record
//!   {moby+0x90 with byte 3 replaced by the vertex alpha (job +0xbc), the packet entries, the job's chain slots, the
//!   packet count} to SPR 0x3400..0x3800, copied to 0x1ac680 (byte length gp−0x6c08) at the end (0x26b4c8).
//!   `DrawMobysCleanUp` (0x264d68) then runs `fun_002116b8` (0x26a650) after the skin/light pass: every transfer
//!   vertex colour of those packets (packet byte 0xf of them) is overwritten with that word. So a glow packet is
//!   drawn unlit, in the moby's glow colour, at the moby's vertex alpha, with the moby's own GS state.
//!   `InitMobyInstance` (0x263488) sets mode 0x10 and +0x90 = class +0x40 when the class's glow word is non-zero;
//!   updates may rewrite +0x90 (the vendor's pulse, the floor switch). Port: [`glow_word`], moby.wgsl.
//!
//! The bounding sphere is moby+0x00 as `fun_0020def8` builds it: the current sequence's sphere (A/B lerped
//! by t while blending), times the scale moby+0x2c on all four lanes, rotated by the rows and added to the
//! position × 1024 (0x20df6c..0x20df90). The camera is the Bevy camera (crate::game_camera: `game_eye`,
//! `game_rows`), so the tests use the port's float camera, not the game's matrix bits: thresholds agree to
//! float noise.

use crate::game_camera::{NEAR, UNITS};
use bevy::prelude::*;
use rc_formats::moby_anim::{AnimState, MobyAnimClass};

/// `0x15ff30` (gp−0x6cd0), `pminw`'d with moby+0x32; the level init `fun_001e9b10` sets it to 500.
pub const DRAW_DISTANCE_CAP: i32 = 500;

/// The cap in effect: R&C1's [`DRAW_DISTANCE_CAP`]; Going Commando's is its view distance − 64 (`0x1b1e34`: 960, 2936
/// with Aranos's mountains), set each frame by its play ([`set_draw_cap`]).
static DRAW_CAP: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(DRAW_DISTANCE_CAP);

/// Sets the mobys' draw-distance cap (crate::play).
pub fn set_draw_cap(cap: i32) { DRAW_CAP.store(cap, std::sync::atomic::Ordering::Relaxed); }
/// The shine distance (moby `+0x63`) of a class with metal packets: `InitMobyInstance` (`0x311418`) gives 0x18 (class
/// byte 6 ≠ 0), the static spawn (`0x3035c8`) turns a placed moby's into 8 (the game's own value per moby, which the
/// loop's mobys carry: rc_game::moby::Moby::shine).
pub const SHINE_DISTANCE: u8 = 0x18;
pub const SHINE_PLACED: u8 = 8;
/// `lui a0, 0x3` (0x211e1c): the LOD depth is clamped to [0, 0x30000] before the compare.
pub const LOD_DEPTH_MAX: i32 = 0x30000;
/// TEST_1 of a fading moby: `0x5360b + (t6 << 4) − 0x600` with t6 = 8 (0x212428..0x212434).
pub const TEST_1_FADE: u64 = 0x5360b + (8 << 4) - 0x600;
/// AREF of that word (0x08).
pub const AREF_FADE: u8 = crate::gs_state::Test1::z_write_aref(TEST_1_FADE);

/// What one moby needs from its runtime struct.
#[derive(Clone, Copy, Debug)]
pub struct ProcInput {
    /// moby+0x10, game units.
    pub position: [f32; 3],
    /// moby+0xc0..0xe0 (row i = image of model axis i).
    pub rows: [[f32; 3]; 3],
    /// moby+0x2c.
    pub scale: f32,
    /// moby+0x32 (the gameplay record's draw distance as s16), before the cap.
    pub draw_distance: i32,
    /// moby+0x72.
    pub lod_trans: u8,
    /// moby+0x73 (0 = no metal pass).
    pub shine_distance: u8,
    /// moby+0x23.
    pub alpha: u8,
}

/// MobyProc's result for a drawn moby.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcPick {
    pub low_lod: bool,
    /// Vertex alpha (the ambient α lane).
    pub alpha: u8,
    /// Distance fade < 0x80: TEST_1 AREF 0x08 for the moby's packets.
    pub fading: bool,
    /// Shine alpha of the metal pass; 0 = no metal pass.
    pub shine: u8,
}

/// Use the opaque pass for a distant actor with no scripted blend or glow.
pub fn coarse_distance_fade(mut pick: ProcPick, alpha: u8, mode: u16) -> ProcPick {
    if pick.fading && pick.alpha != 0 && alpha == 0x80 && mode & 0x2218 == 0 {
        pick.alpha = alpha;
        pick.fading = false;
    }
    pick
}

/// Why a moby is not drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cull {
    DrawDistance,
    Near,
    Frustum,
}

/// `ftoi0`: truncation toward zero, saturating like the VU.
fn ftoi0(x: f32) -> i32 { x.clamp(-2147483648.0, 2147483520.0) as i32 }

/// The sequence sphere `fun_0020def8` starts from (packed model units): key A's sequence, or while
/// blending (seq A ≠ seq B) `(B·t + A) − A·t` (`vmulax / vmaddaw / vmsubx`). A snapshot key A (0xff, the
/// table at 0x1b2c00) is not ported: key B's sphere is used. `fallback` = the class header sphere, for a
/// class whose sequence is missing.
pub fn seq_sphere(class: &MobyAnimClass, st: &AnimState, fallback: [f32; 4]) -> [f32; 4] {
    let s = |q: u8| class.sequence(q).map(|s| s.header.sphere).unwrap_or(fallback);
    if st.seq_a == st.seq_b || st.seq_a == 0xff { return s(st.seq_b); }
    let (a, b, t) = (s(st.seq_a), s(st.seq_b), st.t);
    std::array::from_fn(|k| (b[k] * t + a[k]) - a[k] * t)
}

/// moby+0x00: world bounding sphere in integer units (centre × 1024, radius × 1024).
pub fn world_sphere(inp: &ProcInput, seq: [f32; 4]) -> [f32; 4] {
    let c = seq.map(|v| v * inp.scale);
    let [r0, r1, r2] = inp.rows;
    let p = inp.position.map(|v| v * UNITS);
    let centre: [f32; 3] = std::array::from_fn(|k| ((r0[k] * c[0] + r1[k] * c[1]) + r2[k] * c[2]) + p[k]);
    [centre[0], centre[1], centre[2], c[3]]
}

/// Camera rows as the VU uses them (vf25..vf27 = 0x186f40): camera space x right, y down, z forward.
pub fn camera_rows(fwd: Vec3, left: Vec3, up: Vec3) -> [Vec3; 3] { [-left, -up, fwd] }

/// `vmulax / vmadday / vmaddz` with the camera rows: (right·v, down·v, fwd·v).
fn project(row: Vec3, v: [f32; 3]) -> f32 { (row.x * v[0] + row.y * v[1]) + row.z * v[2] }

fn to_camera(rows: &[Vec3; 3], v: [f32; 3]) -> [f32; 3] { rows.map(|row| project(row, v)) }

/// Camera-space centre of an integer-unit sphere for the eye (game units).
pub fn view_centre(sphere: [f32; 4], eye: Vec3, rows: &[Vec3; 3]) -> [f32; 3] {
    let cam = [eye.x * UNITS, eye.y * UNITS, eye.z * UNITS];
    to_camera(rows, [sphere[0] - cam[0], sphere[1] - cam[1], sphere[2] - cam[2]])
}

/// The per-moby tests of MobyProc after the occlusion test (module doc); `v` = camera-space centre, `r` =
/// radius, both integer units; the game's 4:3 view.
#[cfg(test)]
pub fn moby_proc(v: [f32; 3], r: f32, inp: &ProcInput) -> Result<ProcPick, Cull> { moby_proc_view(v, r, inp, crate::game_camera::default_tans()) }

/// Reject a sphere wholly outside a camera plane.
pub fn camera_cull(v: [f32; 3], r: f32, tans: (f32, f32)) -> Option<Cull> {
    if !(NEAR - (v[2] + r)).is_sign_negative() { return Some(Cull::Near); }
    let (tx, ty) = tans;
    let (kx, ky) = ((1.0 + tx * tx).sqrt(), (1.0 + ty * ty).sqrt());
    if (tx * v[2] - (v[0].abs() - r * kx)).is_sign_negative() || (ty * v[2] - (v[1].abs() - r * ky)).is_sign_negative() {
        return Some(Cull::Frustum);
    }
    None
}

/// MobyProc with the view's half-angle tangents `tans` (x, y; `UpdateViewContext` writes the frustum planes vf20 /
/// vf22 from them: a flown ship's wider view, or the 16:9 frame, culls less at the sides).
pub fn moby_proc_view(v: [f32; 3], r: f32, inp: &ProcInput, tans: (f32, f32)) -> Result<ProcPick, Cull> {
    // The cap (`$gp` moby cap, the view's far − 64: crate::play).
    let cap = DRAW_CAP.load(std::sync::atomic::Ordering::Relaxed);
    let far = far_plane(v[2], r, inp.draw_distance.min(cap))?;
    if let Some(culled) = camera_cull(v, r, tans) { return Err(culled); }
    Ok(pick(v[2], r, far, inp))
}

fn far_plane(z: f32, r: f32, distance: i32) -> Result<f32, Cull> {
    // vf19.y = itof0(dd << 10) − r; vf1.xy = (vz + r, vz − r); vf3 = vf19 − vf1 (vf19.x = n).
    let far = (distance.wrapping_shl(10) as f32 - r) - (z - r);
    if far.is_sign_negative() { Err(Cull::DrawDistance) } else { Ok(far) }
}

fn pick(z: f32, r: f32, far: f32, inp: &ProcInput) -> ProcPick {
    let depth = ftoi0(z - r);
    let low_lod = low_lod(depth, inp.lod_trans);
    let fade = ((ftoi0(far) as u32) >> 7).min(0x80);
    let alpha = ((fade * inp.alpha as u32) >> 7) as u8;
    ProcPick { low_lod, alpha, fading: fade < 0x80, shine: shine_alpha(depth, inp.shine_distance) }
}

/// Shared view inputs for placed mobys. Project the sides only after the near and far tests pass.
pub struct ProcView {
    eye: [f32; 3],
    rows: [Vec3; 3],
    tans: (f32, f32),
    side_scales: (f32, f32),
    draw_cap: i32,
}

impl ProcView {
    pub fn new(eye: Vec3, rows: [Vec3; 3], (tx, ty): (f32, f32)) -> Self {
        Self {
            eye: (eye * UNITS).to_array(), rows, tans: (tx, ty),
            side_scales: ((1.0 + tx * tx).sqrt(), (1.0 + ty * ty).sqrt()),
            draw_cap: DRAW_CAP.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    pub fn select(&self, sphere: [f32; 4], inp: &ProcInput, lod_on: bool) -> Result<ProcPick, Cull> {
        let [x, y, z, r] = sphere;
        let relative = [x - self.eye[0], y - self.eye[1], z - self.eye[2]];
        let depth = project(self.rows[2], relative);
        if !lod_on {
            return Ok(ProcPick { low_lod: false, alpha: inp.alpha, fading: false,
                shine: shine_alpha(ftoi0(depth - r), inp.shine_distance) });
        }
        let far = far_plane(depth, r, inp.draw_distance.min(self.draw_cap))?;
        if !(NEAR - (depth + r)).is_sign_negative() { return Err(Cull::Near); }
        let (tx, ty) = self.tans;
        let (kx, ky) = self.side_scales;
        if (tx * depth - (project(self.rows[0], relative).abs() - r * kx)).is_sign_negative()
            || (ty * depth - (project(self.rows[1], relative).abs() - r * ky)).is_sign_negative()
        {
            return Err(Cull::Frustum);
        }
        Ok(pick(depth, r, far, inp))
    }
}

/// The Detail distance option's factor on the LOD switch depth (crate::graphics; f32 bits, 1.0 = the game's): drawing
/// only — the port evaluates every joint whatever LOD is drawn, and no game code reads the pick.
static LOD_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

pub fn set_lod_scale(s: f32) { LOD_SCALE.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed); }

/// The LOD pick: low past `lod_trans << 10` (× the Detail factor) of the clamped depth.
fn low_lod(depth: i32, lod_trans: u8) -> bool {
    let d = depth.clamp(0, LOD_DEPTH_MAX);
    let s = f32::from_bits(LOD_SCALE.load(std::sync::atomic::Ordering::Relaxed));
    if s == 1.0 { d - ((lod_trans as i32) << 10) > 0 } else { d as f32 > ((lod_trans as i32) << 10) as f32 * s }
}

/// `ftoi0(v.z − r)`: the depth the LOD and shine tests use.
pub fn sphere_depth(v: [f32; 3], r: f32) -> i32 { ftoi0(v[2] - r) }

/// The shine gate (0x212968): 0 = no metal pass, else min(((dist << 10) − depth) >> 7, 0x80).
pub fn shine_alpha(depth: i32, shine_distance: u8) -> u8 {
    if shine_distance == 0 { return 0; }
    let m = ((shine_distance as i32) << 10).wrapping_sub(depth);
    if m <= 0 { 0 } else { ((m as u32) >> 7).min(0x80) as u8 }
}

/// The shine pass's sphere-map basis E (MobyProc 0x212998..0x212ae8, stored at the head of the job's metal
/// record, loaded into VU0 vf22..vf24 by `fun_001ee650` 0x1ef730): with d = camera-space unit vector from
/// the eye to the sphere centre and m_i = camera-space moby row i,
/// `A(m) = (m.x, d.z·m.y − d.y·m.z, d.y·m.y + d.z·m.z)`, `B(u) = (d.z·u.x − d.x·u.z, u.y, d.x·u.x + d.z·u.z)`,
/// E_i = B(A(m_i)). VU0 104691 (0x132..0x147) then takes e = E_0·n'.x + E_1·n'.y + E_2·n'.z for the
/// skinned model-space normal n' and ST = (ftoi12(e.xy + 1)) >> 1 (EE `psraw 1`).
pub fn shine_basis(sphere: [f32; 4], eye: Vec3, cam: &[Vec3; 3], rows: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let c = [eye.x * UNITS, eye.y * UNITS, eye.z * UNITS];
    let d0 = [sphere[0] - c[0], sphere[1] - c[1], sphere[2] - c[2]];
    let len2 = (d0[0] * d0[0] + d0[1] * d0[1]) + d0[2] * d0[2];
    let q = 1.0 / len2.sqrt();
    let d = to_camera(cam, d0.map(|v| v * q));
    rows.map(|r| {
        let m = to_camera(cam, r);
        let a = [m[0], d[2] * m[1] + -d[1] * m[2], d[1] * m[1] + d[2] * m[2]];
        [d[2] * a[0] + -d[0] * a[2], a[1], d[0] * a[0] + d[2] * a[2]]
    })
}

/// `RC_MOBY_LOD=0`: no LOD, draw-distance / near / frustum culls or fade (every drawn moby high LOD, α 0x80).
pub fn lod_enabled() -> bool { !std::env::var("RC_MOBY_LOD").is_ok_and(|v| v.trim() == "0") }
/// `RC_MOBY_LOD_TINT=1`: low-LOD instances drawn red.
pub fn tint_enabled() -> bool { std::env::var("RC_MOBY_LOD_TINT").is_ok_and(|v| v.trim() == "1") }
/// `RC_MOBY_METAL=0`: no metal (shine) pass.
pub fn metal_enabled() -> bool { !std::env::var("RC_MOBY_METAL").is_ok_and(|v| v.trim() == "0") }

/// One `MobyLod` record of moby.wgsl / moby_metal.wgsl: misc (vertex alpha, flags, shine alpha, glow word), E rows.
pub const LOD_RECORD_SIZE: usize = 64;
pub fn lod_record_bytes() -> usize {
    static BYTES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| if cfg!(feature = "rg40xxh") && !metal_enabled() { 16 } else { LOD_RECORD_SIZE })
}
/// `MobyLod.misc.y` bit: tint this instance (low LOD with `RC_MOBY_LOD_TINT=1`).
pub const FLAG_TINT: u32 = 1;
/// `MobyLod.misc.w` bit: the moby is on the glow list (mode 0x10); bits 0..23 are its glow RGB (moby+0x90).
pub const GLOW_ON: u32 = 1 << 24;

/// The `MobyLod` glow word of a moby with mode bits `mode` (+0x34) and glow colour `glow` (+0x90): [`GLOW_ON`] | RGB
/// when mode bit 0x10 is set (MobyProc 0x26b2a0), else 0 (its glow packets keep their lit colours). Byte 3 of +0x90
/// is not used: the glow pass replaces it with the vertex alpha (module doc).
pub fn glow_word(mode: u16, glow: u32) -> u32 { if mode & 0x10 != 0 && glow_enabled() { GLOW_ON | (glow & 0x00ff_ffff) } else { 0 } }

/// `RC_MOBY_GLOW=0`: no glow list (the glow packets keep their lit colours, as before it was ported).
pub fn glow_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("RC_MOBY_GLOW").is_ok_and(|v| v.trim() == "0"))
}

pub fn write_lod_record(out: &mut [u8], alpha: u8, flags: u32, shine: u8, glow: u32, e: &[[f32; 3]; 3]) {
    let compact = out.len() == 16;
    let mut w = |i: usize, v: u32| out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    w(0, alpha as u32);
    w(1, flags);
    w(2, shine as u32);
    w(3, glow);
    if compact { return; }
    for (r, row) in e.iter().enumerate() {
        for (k, v) in row.iter().enumerate() { w(4 + r * 4 + k, v.to_bits()); }
        w(4 + r * 4 + 3, 0);
    }
}

/// The record of a moby drawn as before this module (α 0x80, no metal pass).
pub fn default_lod_records(n: usize) -> Vec<u8> {
    let stride = lod_record_bytes();
    let mut v = vec![0u8; n.max(1) * stride];
    for rec in v.chunks_mut(stride) { write_lod_record(rec, 0x80, 0, 0, 0, &[[0.0; 3]; 3]); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The glow word: on with mode bit 0x10 only; RGB from +0x90, its byte 3 dropped (the vertex alpha replaces it);
    /// black is a colour.
    #[test]
    fn glow_word_of_mode_and_colour() {
        assert_eq!(glow_word(0x10, 0x8084_e643), GLOW_ON | 0x84_e643);
        assert_eq!(glow_word(0x210, 0x0020_8020), GLOW_ON | 0x20_8020);
        assert_eq!(glow_word(0x200, 0x8084_e643), 0);
        // Black is a colour: mode 0x10 with +0x90 = 0 draws the glow packets black.
        assert_eq!(glow_word(0x10, 0), GLOW_ON);
    }

    fn inp(dd: i32, lod: u8, shine: u8) -> ProcInput {
        ProcInput { position: [0.0; 3], rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], scale: 1.0, draw_distance: dd, lod_trans: lod, shine_distance: shine, alpha: 0x80 }
    }

    #[test]
    fn test_1_fade_word() {
        assert_eq!(TEST_1_FADE, 0x5308b);
        assert_eq!(AREF_FADE, 0x08);
    }

    #[test]
    fn draw_distance_fade_and_lod() {
        let k = 1024.0;
        let i = inp(64, 32, 0);
        // Well inside: full alpha, high LOD; the LOD compare uses v.z − r.
        assert_eq!(moby_proc([0.0, 0.0, 10.0 * k], 1.0 * k, &i), Ok(ProcPick { low_lod: false, alpha: 0x80, fading: false, shine: 0 }));
        assert!(!moby_proc([0.0, 0.0, 33.0 * k], 1.0 * k, &i).unwrap().low_lod); // v.z − r = 32 units: not > 32
        assert!(moby_proc([0.0, 0.0, 33.0 * k + 1.0], 1.0 * k, &i).unwrap().low_lod);
        // Fade over the last 16 units: 64 − 48 = 16 units = 16384 >> 7 = 0x80 (not fading), then linear.
        assert_eq!(moby_proc([0.0, 0.0, 48.0 * k], 0.0, &i).unwrap().alpha, 0x80);
        let p = moby_proc([0.0, 0.0, 56.0 * k], 0.0, &i).unwrap();
        assert_eq!((p.alpha, p.fading), (0x40, true));
        assert_eq!(moby_proc([0.0, 0.0, 64.0 * k], 0.0, &i).unwrap().alpha, 0);
        assert_eq!(moby_proc([0.0, 0.0, 64.0 * k + 1.0], 0.0, &i), Err(Cull::DrawDistance));
        // The cap: 300 → 500 units max.
        assert!(moby_proc([0.0, 0.0, 499.0 * k], 0.0, &inp(0x7fff, 0xff, 0)).is_ok());
        assert_eq!(moby_proc([0.0, 0.0, 501.0 * k], 0.0, &inp(0x7fff, 0xff, 0)), Err(Cull::DrawDistance));
        // lod_trans ≥ 192 never switches (depth clamp 0x30000).
        assert!(!moby_proc([0.0, 0.0, 499.0 * k], 0.0, &inp(500, 0xff, 0)).unwrap().low_lod);
        assert!(!moby_proc([0.0, 0.0, 499.0 * k], 0.0, &inp(500, 192, 0)).unwrap().low_lod);
        assert!(moby_proc([0.0, 0.0, 499.0 * k], 0.0, &inp(500, 191, 0)).unwrap().low_lod);
        // Near and side planes.
        assert_eq!(moby_proc([0.0, 0.0, 10.0], 20.0, &i), Err(Cull::Near));
        assert!(moby_proc([0.0, 0.0, -5.0 * k], 6.0 * k, &i).is_ok());
        assert_eq!(moby_proc([40.0 * k, 0.0, 50.0 * k], 1.0 * k, &i), Err(Cull::Frustum));
        assert_eq!(moby_proc([0.0, 30.0 * k, 50.0 * k], 1.0 * k, &i), Err(Cull::Frustum));
    }

    #[test]
    fn placed_view_preserves_culling_and_lod() {
        let eye = Vec3::new(3.0, 5.0, 7.0);
        let fwd = Vec3::new(0.6, 0.8, 0.0);
        let rows = camera_rows(fwd, Vec3::new(-0.8, 0.6, 0.0), Vec3::Z);
        let tans = (0.65, 0.48);
        let view = ProcView::new(eye, rows, tans);
        let input = inp(64, 32, 24);
        for x in [-30.0, 0.0, 30.0] {
            for y in [-30.0, 0.0, 30.0] {
                for z in [-2.0, 0.0, 16.0, 32.0, 63.0, 65.0] {
                    let centre = eye + rows[0] * x + rows[1] * y + rows[2] * z;
                    let sphere = [centre.x * UNITS, centre.y * UNITS, centre.z * UNITS, UNITS];
                    assert_eq!(view.select(sphere, &input, true),
                        moby_proc_view(view_centre(sphere, eye, &rows), sphere[3], &input, tans));
                }
            }
        }
    }

    #[test]
    fn shine_alpha() {
        let k = 1024.0;
        let i = inp(64, 0xff, SHINE_DISTANCE);
        assert_eq!(moby_proc([0.0, 0.0, 5.0 * k], 1.0 * k, &i).unwrap().shine, 0x80);
        assert_eq!(moby_proc([0.0, 0.0, 9.0 * k], 1.0 * k, &i).unwrap().shine, 0x80); // 24 − 8 = 16 units
        assert_eq!(moby_proc([0.0, 0.0, 17.0 * k], 1.0 * k, &i).unwrap().shine, 0x40);
        assert_eq!(moby_proc([0.0, 0.0, 25.0 * k], 1.0 * k, &i).unwrap().shine, 0);
        assert_eq!(moby_proc([0.0, 0.0, 5.0 * k], 1.0 * k, &inp(64, 0xff, 0)).unwrap().shine, 0);
    }

    #[test]
    fn shine_basis_straight_ahead_is_the_camera_rotation() {
        // Camera at the origin looking down game +y, moby 10 units ahead: d = (0, 0, 1), A = B = identity,
        // E_i = camera-space rows.
        let cam = camera_rows(Vec3::Y, -Vec3::X, Vec3::Z);
        let rows = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let e = shine_basis([0.0, 10240.0, 0.0, 100.0], Vec3::ZERO, &cam, &rows);
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(close(e[0], [1.0, 0.0, 0.0]) && close(e[1], [0.0, 0.0, 1.0]) && close(e[2], [0.0, -1.0, 0.0]), "{e:?}");
        // Off-axis: both steps use the same unrenormalised d, so the view direction does not land exactly on
        // +z: B(A(d)) = (d.z·d.x − d.x·(d.y² + d.z²), 0, d.x² + d.z·(d.y² + d.z²)) (camera space).
        let e = shine_basis([3000.0, 10240.0, -2000.0, 100.0], Vec3::ZERO, &cam, &rows);
        let w = Vec3::new(3000.0, 10240.0, -2000.0).normalize();
        let v: [f32; 3] = std::array::from_fn(|k| e[0][k] * w.x + e[1][k] * w.y + e[2][k] * w.z);
        let d = Vec3::new(w.x, -w.z, w.y);
        let s = d.y * d.y + d.z * d.z;
        assert!(close(v, [d.z * d.x - d.x * s, 0.0, d.x * d.x + d.z * s]), "{v:?}");
        assert!(v[2] < 0.99, "{v:?}");
    }

}
