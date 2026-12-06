//! Oozla's small objects (L01 class updates; no names in any reference, so they go by o_class).
//!
//! * 0x08fb (`0x41dee0`): sets mode 0x802 (no update; 0x800) and nothing else.
//! * 0x0f14 (`0x4108b0`): on its first tick state 1, update distance 0xff.
//! * 0x0a6a / 0x0a6b / 0x0aa0 / 0x0aa1 (`0x3ca620`): movers between two poses ([`update_mover`]).
//! * 0x0c58 (`0x3ed598`): moves once to a cuboid's place when poked ([`update_0c58`]).
//! * 0x0e89 (`0x406860`): the same move, silent, started also by its moby gone or the boots ([`update_0e89`]).
//! * 0x0a17 (`0x3bcdd8`): the swamp's water level and draw: crate::water::ocean.
//! * 0x0a92 / 0x0a93 (`0x3cfcc0`): float on that water ([`update_float`]).
//! * 0x0a53 (`0x41def0`): the floating bridges, tilting under Ratchet or sinking with him ([`update_0a53`]).
//! * 0x0a56 (`0x3c3ad8`): the lily pads, on the floating platforms' rocking ([`update_0a56`]).
//! * 0x0cb5 (`0x3efbc8`): the targets the Dynamo's shot (class 0x825) switches on ([`update_0cb5`]).
//! * 0x0936 / 0x08fa / 0x0a00 (`0x3b3310`): the platforms those targets move ([`update_dynamo_platform`]).
//! * 0x0a95 (`0x3d01f8`): the Dynamo to pick up ([`update_0a95`]).
//! * 0x0a7b (`0x3cb158`): the conveyor platforms the Dynamo slides out ([`update_0a7b`]).
//! * 0x061c (`0x3a6fb8`): the path riders on the swamp, knocked off and sinking when hit ([`update_061c`]).
//! * 0x0ace (`0x3d42b0`): the Tractor Beam's seller ([`update_0ace`]).
//!
//! * 0x0fa0 (`0x412650`): a pulsing glow ([`update_0fa0`]).
//! * 0x0ab3 (`0x3d4098`): gone once the Tractor Beam is had ([`update_0ab3`]).
//! * 0x0b07 (`0x3d97c0`): the platforms up out of the water once the flower is dead ([`update_0b07`]).
//! * 0x0b21 (`0x3dad40`): the lily pads of the low basin ([`update_0b21`]).
//! * 0x02e1 (`0x395620`): the camera cutaways, as the flower's first sight ([`update_02e1`]).
//!

use crate::hero::physics::{add, add_rot, approach, dist2, scale, set_len, sub, sub_rot, through, V3};
use crate::moby::attach::rows_of;
use crate::moby::hits::HitTemplate;
use crate::moby::{ai, carry_hero, mode, Ctx, MobyWorld};
use std::f32::consts::PI;

/// 0x08fb.
pub fn update_08fb(w: &mut MobyWorld, id: usize, _ctx: &mut Ctx) { w.mobys[id].mode |= 0x802; }

/// 0x0f14.
pub fn update_0f14(w: &mut MobyWorld, id: usize, _ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.state = 1;
        m.update_dist = 0xff;
    }
}

/// 0x0fa0 (`0x412650`): state 1; then (not on level 0x33, with pvars) its glow word pulses (`0x31cf58`: the phase
/// `+0x68`[0xc] on by a step a tick, the colour mixed by its sine / 2 + ½): in a scene (`$gp−0x60b0` = 2) by 0.0553
/// from 0x80aabed2, else by 0.0378 from 0x8096aaaa, to 0x80466464.
pub fn update_0fa0(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 { return m.set_state(1, -1); }
    if m.state != 1 || ctx.game.level == 0x33 || m.pvars.len() < 0x10 { return; }
    let (step, from) = if ctx.game.scenes.mode == crate::scene::SCENE { (0.055_268_77, 0x80aa_bed2) } else { (0.037_815_47, 0x8096_aaaa) };
    let phase = m.pv_f(0xc);
    m.set_pv_f(0xc, add_rot(phase, step));
    m.glow = crate::hud::lerp_rgba(phase.sin() * 0.5 + 0.5, from, 0x8046_6464);
}

/// 0x0ab3 (`0x3d4098`): `+0x68`[0x5c] |= 1; deleted once stirred (`+0xbc`) or the Tractor Beam is had (`0x1a7b2e`).
pub fn update_0ab3(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::items::TRACTOR;
    let m = &mut w.mobys[id];
    if 0x60 <= m.pvars.len() { m.set_pv_i(0x5c, m.pv_i(0x5c) | 1); }
    if m.timer != 0 || ctx.game.items.get(TRACTOR as usize).is_some_and(|&b| b != 0) { w.delete(id); }
}

/// 0x02e1 (`0x395620`, 3 placed): a camera cutaway, once (the uid's count). Its pvars: `[0x20]` the cuboid that sets it
/// off (−1: only a poke, `+0xbc` = 1), `[0x24]` the camera's cuboid (its place and angles), `[0x28]` where Ratchet is
/// put (−1: where he is), `[0x2c]` the ticks, `[0x30]` the mode, `[0x34]` its move's ticks, bytes `[0x38]` its mission
/// done (and the checkpoint) at the end, `[0x39]` gone at the start once its mission (`+0xb0`) is done, `[0x3a]` only
/// with Ratchet on the ground.
/// * **0**: gone (as above, or with no camera), else 1, updated and drawn at any distance.
/// * **1**: not played yet, set off: Ratchet held (state 0x6f, `0x2b9b38`) at `[0x28]`, the script camera
///   (`0x42bd08`) at the camera's cuboid, springing there (mode 0), or with a mode moving there from the view over
///   `[0x34]` ticks; the uid counted; 2.
/// * **2**: for `[0x2c]` ticks while poked Ratchet stays held and the camera's targets are the cuboid's; then the
///   camera let go (`0x42be78`: behind Ratchet, or with a mode blended), Ratchet idle (`0x2c1ca8(0)`), 3.
/// * **3**: with `[0x38]` its mission done (`0x309060`) and the checkpoint at its place (`0x34fea8`); poked again, 1.
///
/// Not ported: level 0x13's own path, the flags `0x1b1fa8` (held while it plays) and `0x1b22a8` (`[0x3b]`).
pub fn update_02e1(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::script_camera::{MODE_MOVE, MODE_SPRING, RELEASE_BLEND, RELEASE_CUT_BEHIND};
    let level = ctx.game.level.max(0) as usize;
    let done = |g: &crate::game::GameState, mission: u8| mission != 0xff && g.missions.get(level * 0x10 + mission as usize).is_some_and(|b| b & 0x80 != 0);
    let m = &w.mobys[id];
    match m.state {
        0 => {
            if (m.pv_b(0x39) == 0 || !done(ctx.game, m.mission)) && m.pv_i(0x24) != -1 {
                let m = &mut w.mobys[id];
                (m.state, m.update_dist, m.draw_dist) = (1, 0xff, 0xff);
                return;
            }
            w.delete(id);
        }
        1 => {
            let uid = m.uid;
            if ctx.game.uid_dead.get(uid.max(0) as usize).copied().unwrap_or(0) != 0 || ctx.game.uid_count(uid) != 0 { return; }
            if !ctx.level.in_cuboid(m.pv_i(0x20), ctx.hero.pos) && m.timer != 1 { return; }
            if m.pv_b(0x3a) != 0 && ctx.hero.grounded_ticks == 0 { return; }
            if let Some((p, r)) = ctx.level.cuboid_place(m.pv_i(0x28)) { ctx.hero.teleport(p, r); }
            ctx.hero.request_state(0x6f, true);
            let Some((cp, cr)) = ctx.level.cuboid_place(m.pv_i(0x24)) else { return };
            if m.pv_i(0x30) == 0 {
                ctx.game.cameras.camera_script(cp, cr, MODE_SPRING, 0, false, ctx.hero);
            } else {
                let (vp, ve) = ctx.game.cameras.view_euler();
                ctx.game.cameras.camera_script(vp, ve, MODE_MOVE, m.pv_i(0x34), false, ctx.hero);
            }
            ctx.game.bump_uid(uid);
            let m = &mut w.mobys[id];
            (m.state, m.timer) = (2, 1);
            m.set_pv_v(0, cp);
            m.set_pv_v(0x10, cr);
        }
        2 => {
            let m = &mut w.mobys[id];
            let mut t = m.pv_i(0x2c);
            let out = crate::moby::countdown(&mut t);
            m.set_pv_i(0x2c, t);
            if !out && m.timer == 1 {
                if ctx.hero.state != 0x6f { ctx.hero.request_state(0x6f, true); }
                ctx.game.cameras.camera_script_targets(Some(m.pv_v(0)), Some(m.pv_v(0x10)));
                return;
            }
            let kind = if m.pv_i(0x30) == 0 { RELEASE_CUT_BEHIND } else { RELEASE_BLEND };
            (m.state, m.timer) = (3, 0);
            ctx.game.cameras.camera_script2(kind, ctx.hero);
            ctx.hero.request_state(0, true);
        }
        3 => {
            if m.pv_b(0x38) != 0 && !done(ctx.game, m.mission) {
                let (mission, pos, rot) = (m.mission, m.pos, m.rot);
                ctx.game.mission_done(mission);
                ctx.game.save_checkpoint(pos, rot);
            }
            if w.mobys[id].timer == 1 { w.mobys[id].state = 1; }
        }
        _ => {}
    }
}

/// `0x314a20(a, b, t)`: the angle `t` of the way from `a` to `b` (the short way round).
fn lerp_rot(a: f32, b: f32, t: f32) -> f32 { add_rot(a, sub_rot(b, a) * t) }

/// `(1 − cos(p·π)) / 2`: the movers' ease of their progress `p` (0..1).
fn ease(p: f32) -> f32 { (1.0 - (p * PI).cos()) * 0.5 }

/// The movers' other moby `+0xb0` (`$gp+0x356c` + index · 0x100): `None` for −1, a free slot (state 0xfe) or 0xfd.
fn other(w: &MobyWorld, i: i32) -> Option<usize> {
    let i = usize::try_from(i).ok()?;
    w.mobys.get(i).filter(|m| m.state != 0xfe && m.state != 0xfd).map(|_| i)
}

/// 0x0a6a / 0x0a6b / 0x0aa0 / 0x0aa1 (`0x3ca620`): a mover. Its pvars: `+0x20` the carry block, `+0x60` / `+0x70` the
/// home position and angles (kept on the first tick), `+0x80` the offset (in the home frame) and `+0x90` the angles it
/// turns by, `+0xa0` the cuboid, `+0xa4` the ticks a move takes, `+0xa8` stay open, `+0xac` the progress, `+0xb0` a
/// moby that also opens it (−1 none), `+0xb8` silent. Ratchet (or that moby) in the cuboid opens it (state 2, the
/// class sound 0 unless silent), eased over `+0xa4` ticks; open (3) it waits while he (or the moby) is still there,
/// then closes (4) the same way and opens again if he comes back. The game ends the close only at a progress of 1
/// (`c.le.S 1.0, +0xac` at `0x3caab8`), which a close never reaches: a closed mover stays in state 4, which behaves
/// as state 1. It carries Ratchet with it (`0x318560`).
pub fn update_mover(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let (old, old_yaw) = (w.mobys[id].pos, w.mobys[id].rot[2]);
    w.mobys[id].state_ticks = w.mobys[id].state_ticks.wrapping_add(1);
    let vol = w.mobys[id].pv_i(0xa0);
    let hero_in = |ctx: &Ctx| ctx.level.in_cuboid(vol, ctx.hero.pos);
    let sound = |w: &MobyWorld, ctx: &mut Ctx| if w.mobys[id].pv_i(0xb8) == 0 { ctx.host.play_sound(&w.mobys[id], 0, 0); };
    // The other moby in the cuboid: Some(true) in, Some(false) out, None no moby (or a free / 0xfd slot).
    let other_in = |w: &MobyWorld, ctx: &Ctx| other(w, w.mobys[id].pv_i(0xb0)).map(|o| ctx.level.in_cuboid(vol, w.mobys[o].pos));
    // States 1 and 4: Ratchet or the other moby in the cuboid opens it.
    let watch = |w: &mut MobyWorld, ctx: &mut Ctx| {
        if hero_in(ctx) {
            sound(w, ctx);
            w.mobys[id].set_state(2, -1);
        }
        if other_in(w, ctx) == Some(true) {
            sound(w, ctx);
            w.mobys[id].set_state(2, -1);
        }
    };
    let step = |w: &mut MobyWorld, d: f32| {
        let m = &mut w.mobys[id];
        let p = (m.pv_f(0xac) + d / m.pv_f(0xa4)).clamp(0.0, 1.0);
        m.set_pv_f(0xac, p);
        let e = ease(p);
        let (home, angles) = (m.pv_v(0x60), m.pv_v(0x70));
        m.pos = add(home, through(&rows_of(angles), scale(m.pv_v(0x80), e)));
        for k in [2, 1, 0] {
            m.rot[k] = lerp_rot(angles[k], add_rot(angles[k], m.pv_f(0x90 + 4 * k)), e);
        }
        p
    };
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.mode |= 0x800;
            let (pos, rot) = (m.pos, m.rot);
            m.set_pv_v(0x60, pos);
            m.set_pv_v(0x70, rot);
            m.set_pv_f(0xac, 0.0);
            m.set_state(1, -1);
        }
        1 => watch(w, ctx),
        2 => {
            if 1.0 <= step(w, 1.0) { w.mobys[id].set_state(3, -1); }
        }
        3 => {
            if w.mobys[id].pv_i(0xa8) == 0 && !hero_in(ctx) {
                let close = match w.mobys[id].pv_i(0xb0) {
                    -1 => true,
                    _ => other_in(w, ctx) == Some(false),
                };
                if close {
                    sound(w, ctx);
                    w.mobys[id].set_state(4, -1);
                }
            }
        }
        4 => {
            if 1.0 <= step(w, -1.0) { w.mobys[id].set_state(1, -1); }
            watch(w, ctx);
        }
        _ => {}
    }
    w.mobys[id].timer = 0;
    if other(w, w.mobys[id].pv_i(0xb0)).is_none() { w.mobys[id].set_pv_i(0xb0, -1); }
    let m = &w.mobys[id];
    if m.state < 5 { carry_hero(ctx, id, old, old_yaw, m.pos, m.rot[2]); }
}

/// 0x0ca0 (`0x3ee1d0`): a pressure plate. Ratchet standing on it (his ground moby `0x18a15c`, grounded) within 0.5
/// across of its joint 0 counts its uid in the level's save bits; with the count (or the uid gone for good) and a
/// mission (`+0xb0` ≠ −1) it is pressed (state 1) and pokes its moby `+0x68`[0] (`+0xbc`: Oozla's ladder, 0x0c58,
/// swings down), so a save keeps it pressed. Its glow pulses (`+0x78`: grey `(4·sin p − 3)·128`, 0x20..0x80; p `[1]`
/// 6°/tick); pressed it glows 0x80208010. Not ported: the sound 0x8a1 when pressed (`0x356a20`).
pub fn update_0ca0(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    let p = add_rot(m.pv_f(4), 0.104_719_76);
    m.set_pv_f(4, p);
    if m.state != 0 {
        m.set_pv_i(8, 1);
        m.glow = 0x8020_8010;
        return;
    }
    m.set_pv_i(8, 0);
    let on = ctx.hero.ground_moby == Some(id) && ctx.hero.air_ticks == 0;
    let near = ctx.host.joint(&w.mobys[id], 0).is_some_and(|j| dist2(ctx.hero.pos, j) < 0.5);    let uid = w.mobys[id].uid;
    if on && near { ctx.game.count_uid(uid); }
    let m = &w.mobys[id];
    let pressed = m.mission != 0xff && (ctx.game.uid_dead.get(uid.max(0) as usize).is_some_and(|&d| d != 0) || ctx.game.uid_count(uid) != 0);
    if pressed {
        let target = usize::try_from(m.pv_i(0)).ok();
        let m = &mut w.mobys[id];
        m.state = 1;
        m.timer = 1;
        if let Some(t) = target.and_then(|t| w.mobys.get_mut(t)) { t.timer = 1; }
    }
    let m = &mut w.mobys[id];
    let v = ((m.pv_f(4).sin() * 4.0 - 3.0) * 128.0) as i32;
    let v = v.clamp(0x20, 0x80) as u32;
    m.glow = 0x8000_0000 | v << 16 | v << 8 | v;
}

/// 0x0c58 (`0x3ed598`): poked (`+0xbc`, by a switch) it plays its looped sound 0 (handle `+0x90`) and moves over
/// `+0x84` ticks (progress `+0x88`, eased as the movers) from its place (kept at `+0x60` / `+0x70` on the first tick)
/// to the cuboid `+0x80`'s place and angles (its `+0x30` / `+0x70`), carrying Ratchet; there the loop stops, the sound
/// 1 plays and it stays (state 3).
pub fn update_0c58(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let (old, old_yaw) = (w.mobys[id].pos, w.mobys[id].rot[2]);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.set_pv_i(0x90, -1);
            m.set_pv_f(0x88, 0.0);
            m.set_pv_i(0x5c, m.pv_i(0x5c) | 1);
            let (pos, rot) = (m.pos, m.rot);
            m.set_pv_v(0x60, pos);
            m.set_pv_v(0x70, rot);
            m.set_state(1, -1);
        }
        1 => {
            if w.mobys[id].timer != 0 {
                let h = ctx.host.play_sound(&w.mobys[id], 0, 4);
                w.mobys[id].set_pv_i(0x90, h);
                w.mobys[id].set_state(2, -1);
            }
            w.mobys[id].hit_slot = -1;
        }
        2 => {
            let Some((to, to_rot)) = ctx.level.cuboid_place(w.mobys[id].pv_i(0x80)) else { return };
            let m = &mut w.mobys[id];
            let p = (m.pv_f(0x88) + 1.0 / m.pv_f(0x84)).min(1.0);
            m.set_pv_f(0x88, p);
            let e = ease(p);
            let (home, angles) = (m.pv_v(0x60), m.pv_v(0x70));
            m.pos = add(home, scale(sub(to, home), e));
            for k in [2, 1, 0] { m.rot[k] = lerp_rot(angles[k], to_rot[k], e); }
            if 1.0 <= p {
                let h = m.pv_i(0x90);
                if h != -1 {
                    ctx.host.stop_sound(h);
                    w.mobys[id].set_pv_i(0x90, -1);
                }
                ctx.host.play_sound(&w.mobys[id], 1, 0);
                w.mobys[id].set_state(3, -1);
            }
        }
        _ => {}
    }
    let m = &w.mobys[id];
    if m.state < 3 { carry_hero(ctx, id, old, old_yaw, m.pos, m.rot[2]); }
}

/// 0x0e89 (`0x406860`): 0x0c58's move without its sounds. It starts (state 2) when poked (`+0xbc`), when its moby
/// `+0x8c` is −1 or gone (state 0xfe / 0xfd), without the Gravity Boots (`0x1a7b13`) or with the item 0x32
/// (`0x1a7b32`); it moves over `+0x84` ticks (progress `+0x88`) from its place (`+0x60` / `+0x70`) to the cuboid
/// `+0x80`'s, carrying Ratchet, and there it freezes (state 3, mode |= 2).
pub fn update_0e89(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let (old, old_yaw) = (w.mobys[id].pos, w.mobys[id].rot[2]);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.set_pv_f(0x88, 0.0);
            m.set_pv_i(0x5c, m.pv_i(0x5c) | 1);
            let (pos, rot) = (m.pos, m.rot);
            m.set_pv_v(0x60, pos);
            m.set_pv_v(0x70, rot);
            m.set_state(1, -1);
        }
        1 => {
            let had = |i: usize| ctx.game.items.get(i).is_some_and(|&b| b != 0);
            if w.mobys[id].timer != 0 || other(w, w.mobys[id].pv_i(0x8c)).is_none() || !had(0x13) || had(0x32) {
                w.mobys[id].set_state(2, -1);
            }
            w.mobys[id].hit_slot = -1;
        }
        2 => {
            if let Some((to, to_rot)) = ctx.level.cuboid_place(w.mobys[id].pv_i(0x80)) {
                let m = &mut w.mobys[id];
                let p = (m.pv_f(0x88) + 1.0 / m.pv_f(0x84)).min(1.0);
                m.set_pv_f(0x88, p);
                let e = ease(p);
                let (home, angles) = (m.pv_v(0x60), m.pv_v(0x70));
                m.pos = add(home, scale(sub(to, home), e));
                for k in [2, 1, 0] { m.rot[k] = lerp_rot(angles[k], to_rot[k], e); }
                if 1.0 <= p { m.set_state(3, -1); }
            }
        }
        3 => w.mobys[id].mode |= 2,
        _ => {}
    }
    let m = &w.mobys[id];
    if m.state < 3 { carry_hero(ctx, id, old, old_yaw, m.pos, m.rot[2]); }
}

/// `0x3cfc30(home, gain, damping, radius, &x, &v)`: one axis of a floater's drift about its home, the pull growing
/// with the square of the distance up to `radius`.
fn drift(home: f32, gain: f32, damping: f32, radius: f32, x: &mut f32, v: &mut f32) {
    let r2 = radius * radius;
    *v *= 1.0 - damping;
    let pull = (*x - home).powi(2).min(r2) * gain / r2;
    if home < *x { *v -= pull } else { *v += pull }
    *x += *v;
}

/// 0x0a92 / 0x0a93 (`0x3cfcc0`): float on the water. Once there is water (`game.water_z` above 0) it keeps its
/// place (`+0x00`) and random sway phases (`+0x20` / `+0x24`, the float height `+0x28` = 0.02). Then each tick it
/// sways (0.04, 30 and 40 °/s: `$gp+0x13d0..0x13d8`), drifts about its place across (`+0x10` / `+0x14` the
/// velocities: 10/3600, damping 0.1, within 3), is pushed off by Ratchet within 1.2 across unless he is 0.8 above it
/// (by 0.08 of the overlap), and rises or sinks to the water + 0.02, at most 0.05 a tick.
pub fn update_float(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const STEP: f32 = 0.000_290_888_25;
    let water = ctx.game.water_z;
    match w.mobys[id].state {
        0 => {
            if water <= 0.0 { return; }
            let (a, b) = (ctx.game.rng.rand_angle(), ctx.game.rng.rand_angle());
            let m = &mut w.mobys[id];
            m.set_pv_f(0x20, a);
            m.set_pv_f(0x24, b);
            m.set_pv_f(0x28, 0.02);
            let pos = m.pos;
            m.set_pv_v(0, pos);
            m.set_state(1, -1);
        }
        1 => {
            let m = &mut w.mobys[id];
            super::props::sway(m, 0.0402, 30.0 * STEP, 40.0 * STEP, 0x20, 0x24);
            let gain = 10.0 / 3600.0;
            for k in 0..2 {
                let (mut x, mut v) = (m.pos[k], m.pv_f(0x10 + 4 * k));
                drift(m.pv_f(4 * k), gain, 0.1, 3.0, &mut x, &mut v);
                m.pos[k] = x;
                m.set_pv_f(0x10 + 4 * k, v);
            }
            let hero = ctx.hero.pos;
            let d = dist2(m.pos, hero);
            if d < 1.2 && hero[2] < m.pos[2] + 0.8 {
                let away = sub(m.pos, hero);
                let push = scale([away[0], away[1], 0.0], (1.2 - d) * 0.08);
                m.pos = add(m.pos, push);
            }
            let dz = (water + m.pv_f(0x28) - m.pos[2]).clamp(-0.05, 0.05);
            m.pos[2] += dz;
        }
        _ => {}
    }
}

/// The teleporter's pads (`[5..8]`): at its place 0.4 lower, out along their facing by `[8]`·2.4 − 1.2, tilted by
/// `[9]`·−60° − 20°, their rows rebuilt (`0x399d28`).
fn teleporter_pads(w: &mut MobyWorld, id: usize, ctx: &Ctx) {
    let m = &w.mobys[id];
    let (pos, out, tilt) = (m.pos, m.pv_f(0x20) * 2.4 - 1.2, m.pv_f(0x24) * -1.047_197_7 - 0.349_065_9);
    for k in 0..3 {
        let Some(p) = usize::try_from(w.mobys[id].pv_i(0x14 + 4 * k)).ok().filter(|&p| p < w.mobys.len()) else { continue };
        let pm = &mut w.mobys[p];
        pm.rot[1] = -20.0 * 0.017_453_294;
        let rows = rows_of(pm.rot);
        pm.pos = add([pos[0], pos[1], pos[2] - 0.4], set_len(rows[0], out));
        pm.rot[1] = tilt;
        pm.drive = true;
        w.rebuild(p, &*ctx.host);
    }
}

/// Its pads shown (with collision) or hidden (`0x39a4d8` / `0x39a488`).
fn teleporter_show(w: &mut MobyWorld, id: usize, show: bool) {
    let solid = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
    let pads: Vec<usize> = (0..3).filter_map(|k| usize::try_from(w.mobys[id].pv_i(0x14 + 4 * k)).ok()).filter(|&p| p < w.mobys.len()).collect();
    for i in std::iter::once(id).chain(pads) {
        let m = &mut w.mobys[i];
        if show { (m.mode, m.drawn) = (m.mode & !1, 1) } else { (m.mode, m.drawn) = (m.mode | 1, 0) }
        if i == id { m.has_collision = show && solid; }
    }
}

/// `0x399e80`'s texts by level (`$gp+0x568` on Oozla; the other levels' tables are in their own overlays, not read
/// yet), indexed by the teleporter's `[4]`.
fn teleporter_text(level: i32, k: i32) -> Option<u32> {
    let table: &[u32] = match level { 1 => &[0x12e5, 0x12e6], _ => &[] };
    usize::try_from(k).ok().and_then(|k| table.get(k)).copied()
}

/// 0x046f (`0x3994c0`, levels 1, 8, 9, 12, 17): a teleporter to its partner `+0x68`[0] (on Oozla to the Megacorp
/// store and back). Hidden until Ratchet first enters its cuboid `[1]` (its uid counted in the save; kept for good),
/// with its three pads (class 0x13b, made at the set-up; its group poked at the start). With `[0xf]` it is there only
/// in the challenge mode; with `[2]` it works once that mission is done. Standing on it (his ground moby, grounded)
/// he gets its prompt (`0x399e80`: [`teleporter_text`] by `[4]`, the lease's owner 4; just arrived, held without a
/// text till he moves); △ (and a 1.5 sphere
/// pushing 20 off it) walks him to its centre (`0x2d4440`, facing its yaw) while it powers up (`[8]` / `[9]` eased
/// to 1: 12/3600, at most 32/60: `$gp+0x558..0x560`); once he is there (his state 0x64; or after 360 ticks) the beam
/// `[0xd]` fades from 1.95 and he is put on the partner 0.2 up, facing its way (`0x2b9e68`); the partner powers down
/// (4). Not ported: the beam's draw (`0x399f40` through `0x2dce00`, with Ratchet's shrink `0x18be40..` and the flash
/// `0x1b1fa4`), on arrival the area switch `0x2f9bd8([0x13], …)` and the camera reset `0x42ec78` (by the partner's
/// `[0x12]`; both −1 on Oozla), the partner's music (`0x3245e8([0x10], [0x11])`), Ratchet's pull to its centre while
/// the beam is under 1.15 (`0x189f20`). It waits while its own prompt is up (`$gp−0x5ffc` = 4 with `[8]` past 0.25);
/// powering down, its first tick shows the pads (mode 0x80 off).
pub fn update_046f(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::physics::ease;
    let uid = w.mobys[id].uid;
    let mut on = ctx.game.uid_dead.get(uid.max(0) as usize).is_some_and(|&d| d != 0) || ctx.game.uid_count(uid) != 0;
    if !on && w.mobys[id].pv_i(4) != -1 && ctx.level.in_cuboid(w.mobys[id].pv_i(4), ctx.hero.pos) {
        on = true;
        ctx.game.count_uid(uid);
        teleporter_show(w, id, true);
        if w.mobys[id].state == 5 { w.mobys[id].set_state(1, -1); }
    }
    // The item gate `[0xf]`: only in the challenge mode (`0x1a7a12`), else no collision and hidden.
    if w.mobys[id].pv_i(0x3c) != 0 {
        let solid = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
        let m = &mut w.mobys[id];
        if !ctx.game.challenge {
            m.has_collision = false;
            m.mode |= 0x41;
            return;
        }
        m.has_collision = solid;
        m.mode &= !0x41;
    }
    let m = &mut w.mobys[id];
    if (m.state_ticks as u16) < 0x7ffd { m.state_ticks += 1; }
    let (a, b, most) = (12.0 / 3600.0, 12.0 / 3600.0, 32.0 / 60.0);
    let ease_to = |m: &mut crate::moby::Moby, t: f32, x: usize, v: usize| {
        let (mut p, mut s) = (m.pv_f(x), m.pv_f(v));
        ease(t, a, b, most, &mut p, &mut s);
        m.set_pv_f(x, p);
        m.set_pv_f(v, s);
    };
    match m.state {
        0 => {
            m.update_dist = 0xff;
            let (pos, rot, ud) = (m.pos, m.rot, m.update_dist);
            for k in 0..3 {
                let p = w.create(0x013b);
                let pm = &mut w.mobys[p];
                pm.draw_dist = 0x40;
                pm.drawn = 1;
                pm.pos = pos;
                pm.rot = [rot[0], rot[1], add_rot(rot[2], k as f32 * 2.094_395_4)];
                pm.update_dist = ud;
                pm.set_pv_i(0, id as i32);
                w.mobys[id].set_pv_i(0x14 + 4 * k, p as i32);
            }
            if w.mobys[id].pv_i(0x38) == 0 && !on {
                w.mobys[id].set_state(5, -1);
                teleporter_show(w, id, false);
            } else {
                w.mobys[id].set_state(6, -1);
            }
        }
        6 => {
            let g = w.mobys[id].group;
            if g != -1 { w.poke_group(g as i32, 1); }
            w.mobys[id].set_state(1, -1);
        }
        1 => {
            let m = &w.mobys[id];
            // The mission gate `[2]`: nothing till its mission is done.
            let mission = m.pv_i(8);
            let level = ctx.game.level.max(0) as usize;
            if 0 <= mission && ctx.game.missions.get(level * 0x10 + mission as usize).is_none_or(|b| b & 0x80 == 0) { return; }
            if m.pv_i(0) == -1 || ctx.hero.ground_moby != Some(id) || ctx.hero.air_ticks != 0 { teleporter_pads(w, id, ctx); return; }
            if m.pv_i(0x50) == 0 {
                // `0x399e80`: its help, the prompt's lease (owner 4) with the level's text `[4]`.
                if let Some(t) = teleporter_text(ctx.game.level, m.pv_i(0x10)) { ctx.game.prompt.request(4, t, 1); }
            } else {
                // Just arrived: the lease held without a text till Ratchet moves (`0x1a8ff4` = 4, the hold 2).
                let idle = ctx.hero.state == 0;
                w.mobys[id].set_pv_i(0x50, idle as i32);
                ctx.game.prompt.force(4, 0, 2);
            }
            if ctx.hero.items.pressed & crate::pad::button::TRIANGLE != 0 {
                ctx.host.play_sound(&w.mobys[id], 0, 0);
                let m = &mut w.mobys[id];
                m.set_state(2, -1);
                m.set_pv_i(0x28, 0);
                m.set_pv_i(0x30, -1);
                m.set_pv_i(0x2c, 0);
                let (yaw, at) = (m.rot[2], m.pos);
                ctx.hero.script_walk_to(yaw, at, false);
                ai::attack_sphere(w, id, ctx, 1.5, 20.0, 1.0, at, 0x10000, 0, 1, 0);
                return;
            }
        }
        2 => {
            let walk = match ctx.hero.state { 0x62 | 0x63 => 1, 0x64 => 2, _ => 0 };
            if m.pv_f(0x20) < 1.0 {
                ease_to(m, 1.0, 0x20, 0x28);
            } else if m.pv_f(0x24) < 1.0 {
                ease_to(m, 1.0, 0x24, 0x2c);
            } else if ctx.game.prompt.owner == 4 && 0.25 < m.pv_f(0x20) {
                // Its prompt still up (`$gp−0x5ffc` = 4): it waits.
            } else if walk == 2 || (walk != 0 && 0x168 < m.state_ticks) {
                if walk != 2 { ctx.hero.request_state(0, true); }
                m.set_pv_f(0x34, 1.95);
                m.set_state(3, -1);
            } else if walk == 0 {
                m.set_state(4, -1);
            }
        }
        3 => {
            if m.pv_f(0x34) != 0.0 {
                let mut f = m.pv_f(0x34);
                approach(0.0, 0.066_666_67, &mut f);
                m.set_pv_f(0x34, f);
                return;
            }
            let Some(p) = usize::try_from(m.pv_i(0)).ok().filter(|&p| p < w.mobys.len()) else { return };
            let (to, rot) = (w.mobys[p].pos, w.mobys[p].rot);
            ctx.hero.teleport([to[0], to[1], to[2] + 0.2], rot);
            // His walk to the old pad's centre ends there (he stands on the new pad).
            ctx.hero.request_state(0, true);
            let pm = &mut w.mobys[p];
            pm.set_state(4, -1);
            for o in [0x28, 0x2c, 0x34] { pm.set_pv_i(o, 0); }
            pm.set_pv_f(0x24, 1.0);
            pm.set_pv_f(0x20, 1.0);
            pm.set_pv_i(0x50, 1);
            ctx.host.play_sound(&w.mobys[p], 1, 0);
            let m = &mut w.mobys[id];
            m.set_state(1, -1);
            for o in [0x2c, 0x20, 0x24, 0x28] { m.set_pv_i(o, 0); }
            m.set_pv_f(0x34, 1.95);
        }
        4 | 8 => {
            // `0x320328`: its first tick shows its pads again (mode 0x80 off).
            if m.first() {
                for k in 0..3 {
                    let p = w.mobys[id].pv_i(0x14 + 4 * k);
                    if let Some(pm) = usize::try_from(p).ok().and_then(|p| w.mobys.get_mut(p)) { pm.mode &= !0x80; }
                }
            }
            let m = &mut w.mobys[id];
            if m.pv_f(0x34) < 1.95 {
                let mut f = m.pv_f(0x34);
                approach(1.95, 0.066_666_67, &mut f);
                m.set_pv_f(0x34, f);
            } else if 0.0 < m.pv_f(0x24) {
                ease_to(m, 0.0, 0x24, 0x28);
            } else if m.pv_f(0x20) <= 0.0 {
                m.set_state(1, -1);
            } else {
                ease_to(m, 0.0, 0x20, 0x2c);
            }
        }
        7 => {
            if m.pv_f(0x20) < 1.0 {
                ease_to(m, 1.0, 0x20, 0x28);
            } else if m.pv_f(0x24) < 1.0 {
                ease_to(m, 1.0, 0x24, 0x2c);
            } else {
                ctx.host.play_sound(&w.mobys[id], 1, 0);
                let m = &mut w.mobys[id];
                m.set_state(8, -1);
                m.set_pv_f(0x34, 0.0);
            }
        }
        _ => return,
    }
    teleporter_pads(w, id, ctx);
}

/// 0x0a53 (`0x41def0`, 4 placed): a floating bridge on the swamp. Once there is water (above 100) it keeps its height over the
/// water (`+0x6c`, the lowest `+0x64` = 3 under it), its angles (`+0x80..`) and two rocking phases (`+0x78` / `+0x7c`);
/// `+0xa0` set makes it a sinker (1), else it tilts (2).
///
/// * 1, the sinker: with Ratchet grounded on it, it sinks toward the lowest at 0.4 a second eased out over the 3
///   (`0x31b918`: `1 − (1 − x)²` of what is left); without him it rises back at 0.6 a second the same way.
/// * 2, the tilting pad: with Ratchet grounded on it, his offset along its rows springs its roll to −0.01 × the side
///   offset and its pitch to 0.025 × the forward one (`0x31f0c8`: 0.01, 0.3, at most 0.1); without him both spring
///   back to 0.
///
/// Both rock 1.15° on the water (`0x31a3c0`: 30 and 40 °/s, the tunables `$gp+0x2adc..0x2ae4`), the tilt on top, and
/// carry him (`0x322668`, the block `+0x20`).
///
/// Not ported: the zone test `0x321a78` (the scheduler's distances stand in), the sinker giving way under a swimming
/// Ratchet (his state 0x19 under it: its collision off), the pad's colour pulse when drawn (`+0x78` of the moby,
/// `+0xac` 3°/tick), the unused carried point `0x317e68`.
pub fn update_0a53(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::physics::{dot, turn_spring};
    const STEP: f32 = 0.000_290_888_25;
    const DEPTH: f32 = 3.0;
    let water = ctx.game.water_z;
    let on = ctx.hero.ground_moby == Some(id) && ctx.hero.air_ticks == 0;
    let solid = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
    let m = &mut w.mobys[id];
    let (old, old_yaw) = (m.pos, m.rot[2]);
    match m.state {
        0 => {
            if water <= 100.0 { return; }
            let (a, b) = (ctx.game.rng.rand_angle(), ctx.game.rng.rand_angle());
            m.set_pv_f(0x78, a);
            m.set_pv_f(0x7c, b);
            m.set_pv_f(0x68, 0.0);
            let h = m.pos[2] - water;
            m.set_pv_f(0x6c, h);
            m.set_pv_f(0x60, h);
            m.set_pv_f(0x64, h - DEPTH);
            let rot = m.rot;
            m.set_pv_v(0x80, rot);
            m.set_pv_v(0x90, [0.0; 3]);
            let s = if m.pv_i(0xa0) == 0 { 2 } else { 1 };
            m.set_state(s, -1);
            return;
        }
        1 => {
            m.has_collision = solid;
            let sunk = m.pv_f(0x6c) - m.pv_f(0x64);
            let ease_out = |x: f32| 1.0 - (1.0 - x) * (1.0 - x);
            let v = if on { -(0.4 / 60.0) * ease_out(sunk / DEPTH) } else { 0.6 * ease_out((DEPTH - sunk) / DEPTH) / 60.0 };
            m.set_pv_f(0x68, v);
            let h = m.pv_f(0x6c) + v;
            m.set_pv_f(0x6c, h);
            m.pos[2] = water + h;
            super::props::sway(m, 0.020_071_289, 30.0 * STEP, 40.0 * STEP, 0x78, 0x7c);
        }
        2 => {
            let (mut rx, mut vx, mut ry, mut vy) = (m.pv_f(0x80), m.pv_f(0x90), m.pv_f(0x84), m.pv_f(0x94));
            if on {
                let d = sub(ctx.hero.pos, m.pos);
                let (fwd, side) = (dot(d, m.rows[0]), dot(d, m.rows[1]));
                turn_spring(-0.01 * side, 0.01, 0.3, 0.1, &mut rx, &mut vx, 0);
                turn_spring(0.025 * fwd, 0.01, 0.3, 0.1, &mut ry, &mut vy, 0);
            } else {
                turn_spring(0.0, 0.01, 0.3, 0.1, &mut rx, &mut vx, 0);
                turn_spring(0.0, 0.01, 0.3, 0.1, &mut ry, &mut vy, 0);
            }
            m.set_pv_f(0x80, rx);
            m.set_pv_f(0x90, vx);
            m.set_pv_f(0x84, ry);
            m.set_pv_f(0x94, vy);
            m.pos[2] = water + m.pv_f(0x6c);
            super::props::sway(m, 0.020_071_289, 30.0 * STEP, 40.0 * STEP, 0x78, 0x7c);
            m.rot[0] = add_rot(rx, m.rot[0]);
            m.rot[1] = add_rot(ry, m.rot[1]);
        }
        _ => return,
    }
    let (pos, yaw) = (m.pos, m.rot[2]);
    carry_hero(ctx, id, old, old_yaw, pos, yaw);
}

/// 0x0a56 (`0x3c3ad8`, 8 placed): a lily pad. Once there is water it keeps two spare phases (`+0x120` / `+0x124`,
/// `+0x128` = 0.02) and its angles (`+0x130`), sets up the floating platforms' rocking at `+0x60`
/// ([`crate::moby::floater`], with its own tunables, as the live block shows: tilts clamped to 0.17, sink 0.19,
/// response 0.027 / 0.027 / 0.05, wobble 0.03 / 0.03 / 0.057) and goes to 1. In 1, drawn and within 32 of the camera,
/// its home height follows the water (`$gp+0xf24` = 0 above it) and it rocks.
pub fn update_0a56(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::moby::floater;
    const BLOCK: usize = 0x60;
    let water = ctx.game.water_z;
    match w.mobys[id].state {
        0 => {
            if water <= 0.0 { return; }
            let (a, b) = (ctx.game.rng.rand_angle(), ctx.game.rng.rand_angle());
            let m = &mut w.mobys[id];
            m.set_pv_f(0x120, a);
            m.set_pv_f(0x124, b);
            m.set_pv_f(0x128, 0.02);
            let rot = m.rot;
            m.set_pv_v(0x130, rot);
            m.set_pv_v(0x140, [0.0; 3]);
            m.set_state(1, -1);
            let p = floater::Params {
                clamp: [0.17, 0.17, 0.19],
                response: [0.027, 0.027, 0.05],
                amplitude: [0.03, 0.03, 0.057],
                ..Default::default()
            };
            floater::init(w, id, ctx, BLOCK, &p);
        }
        1 => {
            let m = &w.mobys[id];
            if m.drawn == 0 || 32.0 <= dist2(m.pos, ctx.host.camera_pos()) { return; }
            w.mobys[id].set_pv_f(BLOCK + 8, water);
            floater::step(w, id, ctx, BLOCK);
        }
        _ => {}
    }
}

/// Ratchet grounded on moby `id`, and his offsets along its rows 0 and 1 (`0x2e4268`).
fn stood_on(w: &MobyWorld, id: usize, ctx: &Ctx) -> Option<(f32, f32)> {
    use crate::hero::physics::dot;
    if ctx.hero.ground_moby != Some(id) || ctx.hero.air_ticks != 0 { return None; }
    let m = &w.mobys[id];
    let d = sub(ctx.hero.pos, m.pos);
    Some((dot(d, m.rows[0]), dot(d, m.rows[1])))
}

/// 0x0b07 (`0x3d97c0`, 2 placed): the platforms that come up out of the swamp once the flower (0x0a8e, its moby
/// `+0x68`[0x8c]) is dead. Its top (`[0x84]`) is the water (`0x3bc3b8`) + 0.2.
/// * **0**: once there is water, its tilts (`[0x60]` / `[0x64]`) its pitch and roll, their speeds 0; no flower (−1)
///   leaves it as it is (2); else it waits (1) 5 under the top, its pitch and roll ±90° at random.
/// * **1**: till the flower is gone (state 0xfe / 0xfd), then 2.
/// * **2**: with Ratchet grounded on it its tilts spring (`0x315168`: 0.03, 0.3, at most 0.1) to −0.025 × his offset
///   across (pitch) and 0.025 × along (roll) and it holds its height; else it rises 1/60 of what is left a tick (and
///   1/60 more while 2 under the top), its tilts spring back to 0 (0.01) once within 2, never above the top, its
///   class sound 0 once on coming up within 0.3 of it. It rocks 1.15° (`0x31a3c0`: 25°/s and 31°/s, `[0x90]` /
///   `[0x94]`), its tilts on top, and carries Ratchet (`0x318560`, the block `[0x20]`).
///
/// Not ported: Ratchet's point turned with the tilt (`0x317e68` into `0x189f20`).
pub fn update_0b07(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::physics::turn_spring;
    let top = ctx.game.water_z + 0.2;
    let stood = stood_on(w, id, ctx);
    let m = &mut w.mobys[id];
    let (old, old_yaw) = (m.pos, m.rot[2]);
    m.set_pv_f(0x84, top);
    match m.state {
        0 => {
            if ctx.game.water_z <= 0.0 { return; }
            m.set_pv_i(0x80, 1);
            let rot = m.rot;
            m.set_pv_f(0x60, rot[0]);
            m.set_pv_f(0x64, rot[1]);
            m.set_pv_f(0x70, 0.0);
            m.set_pv_f(0x74, 0.0);
            if m.pv_i(0x8c) == -1 { return m.state = 2; }
            m.pos[2] = top - 5.0;
            let rng = &mut ctx.game.rng;
            m.rot[0] = rng.randf(-1.570_796_4, 1.570_796_4);
            m.rot[1] = rng.randf(-1.570_796_4, 1.570_796_4);
            m.state = 1;
            return;
        }
        1 => {
            let f = m.pv_i(0x8c);
            let alive = usize::try_from(f).ok().and_then(|f| w.mobys.get(f)).is_some_and(|f| f.state != 0xfe && f.state != 0xfd);
            if !alive { w.mobys[id].state = 2; }
            return;
        }
        2 => {}
        _ => return,
    }
    let (mut px, mut vx, mut py, mut vy) = (m.pv_f(0x60), m.pv_f(0x70), m.pv_f(0x64), m.pv_f(0x74));
    if let Some((fwd, side)) = stood {
        turn_spring(-0.025 * side, 0.03, 0.3, 0.1, &mut px, &mut vx, 0);
        turn_spring(0.025 * fwd, 0.03, 0.3, 0.1, &mut py, &mut vy, 0);
    } else {
        let was = m.pos[2];
        let mut z = was + (top - was) * 0.016_666_668;
        if z < top - 2.0 {
            z += 0.016_666_668;
        } else {
            turn_spring(0.0, 0.01, 0.3, 0.1, &mut px, &mut vx, 0);
            turn_spring(0.0, 0.01, 0.3, 0.1, &mut py, &mut vy, 0);
        }
        m.pos[2] = z.min(top);
        if was < top - 0.3 && top - 0.3 <= m.pos[2] && m.pv_i(0xa0) == 0 {
            m.set_pv_i(0xa0, 1);
            ctx.host.play_sound(&w.mobys[id], 0, 0);
        }
    }
    let m = &mut w.mobys[id];
    m.set_pv_f(0x60, px);
    m.set_pv_f(0x70, vx);
    m.set_pv_f(0x64, py);
    m.set_pv_f(0x74, vy);
    super::props::sway(m, 0.020_071_287, 0.007_272_205, 0.009_005_7, 0x90, 0x94);
    m.rot[0] = add_rot(px, m.rot[0]);
    m.rot[1] = add_rot(py, m.rot[1]);
    let (pos, yaw) = (m.pos, m.rot[2]);
    carry_hero(ctx, id, old, old_yaw, pos, yaw);
}

/// 0x0b21 (`0x3dad40`, 59 placed): the lily pads of the swamp's low basin, kept about its creature (Swamp Monster II, 0x0a54, its
/// moby `+0x68`[0xc0]; `[0xc8]` + 1 once known; crate::moby::classes::swamp_monster). The water `0x3bc3b8`.
/// * Any state but 0: nothing while its home (`[0xb0]`) is over 5 under the water; with the creature in its
///   sub-state above 6 or its `[0x20]` at 0 it goes back home (its height at least home − 0.2), `[0xc4]` 0, state 1.
/// * **0**: once there is water: no creature (−1) deletes it; else its angles at `[0x90]`, their speeds `[0xa0]` 0,
///   its home its place; 1.
/// * **1**: with Ratchet grounded on it its tilts spring (`0x315168`: 0.0002, 0.01, at most 0.00073) to −0.025 × his
///   offset across and 0.025 × along; else back to 0 (0.00005) and, the creature alive and past sub-state 1, pushed
///   from it or from the point 5 ahead of it (whichever is nearer) within 11 (full within 9, at most 3/60 a tick)
///   and toward its ring round the cuboid `+0x2cc` names. Drawn home by 0.01 of the way (at most 1.5/60 a tick);
///   apart from its group within 4.75 (full within 4, at most 3/60: the one farther from the creature moves, the
///   other then kept 27..54 from that cuboid); itself kept 27..54 from it, at the water. It bobs 0.08 (`0x31a308`,
///   0.5° a tick, `[0xd8]` / `[0xdc]`) and rocks 2.5° (`0x31a3c0`, `[0xd0]` / `[0xd4]`), its tilts on top. A hit
///   (flags 1) from 0x0b24 or the creature, while the creature is not in state 1, 4 or 5, sinks it for 600 ticks
///   (`0x3dac90`: `[0xc4]`, state 2).
/// * **2**: it sinks 5 a second to 4 under the water; at the end 3. **3**: it rises 2 a second to the water; 1.
///
/// Every tick its place is kept within 10..1013 and (but sinking) it carries Ratchet (`0x318560`, the block `[0x50]`).
///
/// Not ported: Ratchet's point turned with the tilt (`0x317e68`).
pub fn update_0b21(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::physics::{len, set_len, turn_spring};
    const DEG: f32 = 0.000_290_888_25;
    const SEC: f32 = 4.848_137_5e-6;
    let water = ctx.game.water_z;
    let stood = stood_on(w, id, ctx);
    let (old, old_yaw) = (w.mobys[id].pos, w.mobys[id].rot[2]);
    let leader = w.mobys[id].pv_link(0xc8).map(|l| l - 1).filter(|&l| l < w.mobys.len());
    let clamp_len = |v: V3, max: f32| if max < len(v) { set_len(v, max) } else { v };
    if w.mobys[id].state != 0 {
        let home = w.mobys[id].pv_v(0xb0);
        if water > home[2] + 5.0 { return; }
        if let Some(l) = leader {
            let c = &w.mobys[l];
            if 6 < c.sub_state || c.pv_f(0x20) == 0.0 {
                let m = &mut w.mobys[id];
                m.pos[0] = home[0];
                m.pos[1] = home[1];
                if m.pos[2] < home[2] - 0.2 { m.pos[2] = home[2]; }
                m.set_pv_i(0xc4, 0);
                return m.set_state(1, -1);
            }
        }
    }
    match w.mobys[id].state {
        0 => {
            if 0.0 < water {
                let m = &mut w.mobys[id];
                let c = m.pv_i(0xc0);
                if c == -1 { return w.delete(id); }
                m.set_pv_i(0xc8, c + 1);
                let rot = m.rot;
                m.set_pv_v(0x90, rot);
                m.set_pv_v(0xa0, [0.0; 3]);
                let pos = m.pos;
                m.set_pv_v(0xb0, pos);
                m.set_state(1, -1);
            }
        }
        1 => {
            let m = &w.mobys[id];
            let (mut px, mut vx, mut py, mut vy) = (m.pv_f(0x90), m.pv_f(0xa0), m.pv_f(0x94), m.pv_f(0xa4));
            let mut pos = m.pos;
            // The creature's ring: its cuboid's centre (at this height) and the point 5 ahead of it.
            let ring = leader.map(|l| {
                let c = &w.mobys[l];
                let centre = ctx.level.cuboid_place(c.pv_i(0x2cc)).map_or(c.pos, |(p, _)| [p[0], p[1], pos[2]]);
                (l, centre, add(c.pos, scale(c.rows[0], 5.0)))
            });
            if let Some((fwd, side)) = stood {
                turn_spring(-0.025 * side, 40.0 * SEC, 0.01, 2.5 * DEG, &mut px, &mut vx, 0);
                turn_spring(0.025 * fwd, 40.0 * SEC, 0.01, 2.5 * DEG, &mut py, &mut vy, 0);
            } else {
                turn_spring(0.0, 10.0 * SEC, 0.01, 2.5 * DEG, &mut px, &mut vx, 0);
                turn_spring(0.0, 10.0 * SEC, 0.01, 2.5 * DEG, &mut py, &mut vy, 0);
                if let Some((l, centre, ahead)) = ring {
                    let c = &w.mobys[l];
                    if c.state != 0xfe && c.state != 0xfd && 1 < c.sub_state {
                        let mut e = sub(pos, c.pos);
                        let mut d = len(e);
                        let a = dist2(pos, ahead);
                        if a < d {
                            e = sub(pos, ahead);
                            d = a;
                        }
                        if d < 11.0 {
                            let t = ((11.0 - d) / 2.0).clamp(0.0, 1.0);
                            let e = clamp_len(set_len(e, (11.0 - d) * t), 3.0 / 60.0);
                            let r = dist2(c.pos, centre);
                            let o = sub(pos, centre);
                            let l = len(o);
                            let o = set_len(o, 3.0 * ((l - r) / (l - r).abs()) / 60.0 * t);
                            pos = add(add(pos, o), e);
                        }
                    }
                }
            }
            let home = w.mobys[id].pv_v(0xb0);
            pos = add(pos, clamp_len(scale(sub(home, pos), 0.01), 1.5 / 60.0));
            if let Some((l, centre, ahead)) = ring {
                let lpos = w.mobys[l].pos;
                let (dl, da) = (dist2(pos, lpos), dist2(pos, ahead));
                let g = w.mobys[id].group;
                let members: Vec<usize> = usize::try_from(g).ok().and_then(|g| w.groups.get(g)).cloned().unwrap_or_default();
                for o in members {
                    if o == id || w.mobys.get(o).is_none_or(|m| m.state >= 0x80) { continue; }
                    let op = w.mobys[o].pos;
                    let e = sub(pos, op);
                    let d = len(e);
                    if 4.75 <= d { continue; }
                    let theirs = dist2(op, lpos).min(dist2(pos, ahead));
                    let t = ((4.75 - d) / 0.75).clamp(0.0, 1.0);
                    let e = clamp_len(set_len(e, (4.75 - d) * t), 3.0 / 60.0);
                    if theirs <= da.min(dl) {
                        pos = add(pos, e);
                    } else {
                        let mut np = sub(op, e);
                        let r = sub(np, centre);
                        let rl = len(r);
                        if rl < 27.0 { np = add(centre, set_len(r, 27.0)); } else if 54.0 < rl { np = add(centre, set_len(r, 54.0)); }
                        w.mobys[o].pos = np;
                    }
                }
                let r = sub(pos, centre);
                let rl = len(r);
                if rl < 27.0 { pos = add(centre, set_len(r, 27.0)); } else if 54.0 < rl { pos = add(centre, set_len(r, 54.0)); }
            }
            pos[2] = water;
            let m = &mut w.mobys[id];
            m.pos = pos;
            m.set_pv_f(0x90, px);
            m.set_pv_f(0xa0, vx);
            m.set_pv_f(0x94, py);
            m.set_pv_f(0xa4, vy);
            // `0x31a308(0.08, 0.5°, −1, m, [0xd8], [0xdc])`: the last bob taken off, the next put on.
            m.pos[2] -= m.pv_f(0xdc);
            let phase = add_rot(m.pv_f(0xd8), 0.008_726_646);
            m.set_pv_f(0xd8, phase);
            let bob = phase.sin() * 0.08;
            m.set_pv_f(0xdc, bob);
            m.pos[2] += bob;
            super::props::sway(m, 0.043_633_23, 0.007_272_205, 0.009_005_7, 0xd0, 0xd4);
            m.rot[0] = add_rot(px, m.rot[0]);
            m.rot[1] = add_rot(py, m.rot[1]);
            // `0x3dac90`.
            if let Some(h) = w.hit_message(id).filter(|h| h.tmpl.flags & 1 != 0) {
                let from = h.tmpl.source.and_then(|s| w.mobys.get(s)).is_some_and(|s| matches!(s.o_class, 0x0b24 | 0x0a54));
                let free = leader.is_some_and(|l| !matches!(w.mobys[l].state, 1 | 4 | 5));
                if from && free {
                    w.mobys[id].set_pv_i(0xc4, 600);
                    w.mobys[id].set_state(2, -1);
                }
            }
            w.clear_hit(id);
        }
        2 => {
            let m = &mut w.mobys[id];
            if water - 4.0 < m.pos[2] { m.pos[2] -= 5.0 / 60.0; }
            let mut t = m.pv_i(0xc4);
            let out = crate::moby::countdown(&mut t);
            m.set_pv_i(0xc4, t);
            if out { m.set_state(3, -1); }
        }
        3 => {
            let m = &mut w.mobys[id];
            if m.pos[2] < water {
                m.pos[2] += 2.0 / 60.0;
                if water < m.pos[2] {
                    m.pos[2] = water;
                    m.set_state(1, -1);
                }
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    for v in &mut m.pos { *v = v.clamp(10.0, 1013.0); }
    if m.state != 2 {
        let (pos, yaw) = (m.pos, m.rot[2]);
        carry_hero(ctx, id, old, old_yaw, pos, yaw);
    }
}

/// 0x0cb5 (`0x3efbc8`, 12 placed): a target that switches its group on. At its set-up it rises 1 over its place,
/// keeps its pitch (`+0x14`) and goes in the target list (mode 0x1000), its sequence 0. Each tick its hit check
/// (`0x3efdb8`): a hit from the Dynamo's shot (class 0x825) pokes its group (`0x31c970`: each member's `+0xbc` = 2,
/// itself too). Poked (state 1) it leaves the list, sequence 1, and stays on (state 2): with a time `+0x00` it blinks
/// between its two glows (`$gp+0x1cc0` / `+0x1cc4`) every 10 ticks for `+0x04` ticks, then (its `+0xbc` cleared,
/// sequence 3) back in the list, waiting again (1); without one it keeps the "on" glow. Its group's platforms:
/// [`update_dynamo_platform`].
pub fn update_0cb5(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const GLOW_OFF: u32 = 0x8000_30e1;
    const GLOW_ON: u32 = 0x8000_df2a;
    use super::props::{seq, wrapped};
    if let Some(h) = w.hit_message(id).filter(|h| h.tmpl.flags & 0x10000 != 0) {
        let dynamo = h.tmpl.source.and_then(|s| w.mobys.get(s)).is_some_and(|s| s.o_class == 0x825);
        let g = w.mobys[id].group;
        if dynamo && g != -1 {
            w.poke_group(g as i32, 2);
        }
    }
    w.clear_hit(id);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.pos[2] += 1.0;
            let pitch = m.rot[0];
            m.set_pv_f(0x14, pitch);
            m.state = 1;
            m.set_pv_i(0x50, 0);
            m.mode |= crate::moby::mode::TARGET;
            if seq(w, id, ctx) != 0 { ctx.host.set_anim(&w.mobys[id], 0, 0, 0xc); }
        }
        1 => {
            if wrapped(w, id, ctx) && seq(w, id, ctx) != 0 { ctx.host.set_anim(&w.mobys[id], 0, 0, 0); }
            if w.mobys[id].timer == 0 { return; }
            w.mobys[id].mode &= !crate::moby::mode::TARGET;
            ctx.host.set_anim(&w.mobys[id], 1, 0, 0);
            let m = &mut w.mobys[id];
            m.state = 2;
            if m.pv_i(0) != 0 {
                m.set_pv_i(0x10, 10);
                m.set_pv_i(0xc, m.pv_i(4));
            } else {
                m.glow = GLOW_ON;
                m.set_pv_i(0xc, 0);
            }
        }
        2 => {
            let m = &mut w.mobys[id];
            if m.pv_i(0) != 0 {
                let mut t = m.pv_i(0x10);
                if crate::moby::countdown(&mut t) {
                    m.glow = if m.glow == GLOW_OFF { GLOW_ON } else { GLOW_OFF };
                    t = 10;
                }
                m.set_pv_i(0x10, t);
                let mut left = m.pv_i(0xc);
                if crate::moby::countdown(&mut left) { m.timer = 0; }
                m.set_pv_i(0xc, left);
            }
            let wrap = wrapped(w, id, ctx);
            if wrap && seq(w, id, ctx) == 1 { ctx.host.set_anim(&w.mobys[id], 2, 0, 0); }
            if w.mobys[id].timer == 0 && wrap {
                w.mobys[id].mode |= crate::moby::mode::TARGET;
                ctx.host.set_anim(&w.mobys[id], 3, 0, 0);
                let m = &mut w.mobys[id];
                m.state = 1;
                m.glow = GLOW_OFF;
            }
        }
        _ => {}
    }
}

/// 0x0936 / 0x08fa / 0x0a00 (`0x3b3310`, 8 placed): a platform the Dynamo's targets move (their group's poke,
/// `+0xbc`), between its place (kept at `+0x60` / `+0x70`) and the cuboid `+0x80`'s place and angles. Poked at home
/// (1, no collision there) it waits `+0x84` ticks (2) and goes over `+0x88` ticks (3: `t` `+0x9c`, eased
/// `(1 − cos πt)/2`, each angle turned the short way, `0x31e980`); there it holds `+0x8c` ticks (4) or, with −1, until
/// poked again (5: then `+0x84` more); back the same way (6); then, `+0x98` −1, it waits `+0x94` (7) and goes again;
/// else it counts its trips down (`+0xa4`): with some left it waits `+0x94` and goes again, at the last its group's
/// pokes cleared (`0x31c970(group, 0)`) it is home again (1). It carries Ratchet (`0x322668`, the block `+0x20`).
///
/// Its look: a green projection, shown only once poked ([`hologram`], the phase `+0xac`, on from state 2).
///
/// Not ported: its moving sound (class 0x9ea's, looped, `+0xa8`).
#[allow(clippy::collapsible_match)]
pub fn update_dynamo_platform(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let solid = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
    let m = &mut w.mobys[id];
    let (old, old_rot) = (m.pos, m.rot);
    let poked = m.timer != 0;
    let place = ctx.level.cuboid_place(m.pv_i(0x80));
    let tick_down = |m: &mut crate::moby::Moby, off: usize| {
        let mut t = m.pv_i(off);
        let done = crate::moby::countdown(&mut t);
        m.set_pv_i(off, t);
        done
    };
    let pose = |m: &mut crate::moby::Moby, t: f32| {
        let Some((to, angles)) = place else { return };
        let f = (1.0 - (t * PI).cos()) * 0.5;
        let home = m.pv_v(0x60);
        m.pos = add(home, scale(sub(to, home), f));
        for (k, a) in angles.iter().enumerate() { m.rot[k] = lerp_rot(m.pv_f(0x70 + 4 * k), *a, f); }
    };
    match m.state {
        0 => {
            m.mode |= 0x2000;
            m.set_pv_i(0xa8, -1);
            let (pos, rot) = (m.pos, m.rot);
            m.set_pv_v(0x60, pos);
            m.set_pv_v(0x70, rot);
            m.set_state(1, -1);
            m.has_collision = false;
        }
        1 => {
            if poked {
                m.set_pv_i(0xa4, m.pv_i(0x98));
                m.set_pv_i(0xa0, m.pv_i(0x84));
                m.set_state(2, -1);
                m.has_collision = solid;
            }
        }
        2 => {
            if tick_down(m, 0xa0) {
                m.set_pv_f(0x9c, 0.0);
                m.set_state(3, -1);
            }
        }
        3 => {
            let t = (m.pv_f(0x9c) + 1.0 / m.pv_f(0x88)).min(1.0);
            m.set_pv_f(0x9c, t);
            pose(m, t);
            if 1.0 <= t {
                if m.pv_i(0x8c) != -1 {
                    m.set_pv_i(0xa0, m.pv_i(0x8c));
                    m.set_state(4, -1);
                } else {
                    m.set_state(5, -1);
                }
            }
        }
        4 => {
            if tick_down(m, 0xa0) {
                m.set_pv_f(0x9c, 1.0);
                m.set_state(6, -1);
            }
        }
        5 => {
            if poked {
                m.set_pv_i(0xa0, m.pv_i(0x84));
                m.timer = 0;
                m.set_state(4, -1);
            }
        }
        6 => {
            let t = (m.pv_f(0x9c) - 1.0 / m.pv_f(0x88)).max(0.0);
            m.set_pv_f(0x9c, t);
            pose(m, t);
            if t <= 0.0 {
                if m.pv_i(0x98) == -1 || !tick_down(m, 0xa4) {
                    m.set_pv_i(0xa0, m.pv_i(0x94));
                    m.set_state(7, -1);
                } else {
                    let g = m.group;
                    m.set_state(1, -1);
                    m.has_collision = false;
                    if g != -1 {
                        for i in usize::try_from(g).ok().and_then(|g| w.groups.get(g)).cloned().unwrap_or_default() { w.mobys[i].timer = 0; }
                    }
                }
            }
        }
        7 => {
            if tick_down(m, 0xa0) {
                m.set_pv_f(0x9c, 0.0);
                m.set_state(3, -1);
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    m.timer = 0;
    if m.state < 8 {
        let (pos, yaw) = (m.pos, m.rot[2]);
        carry_hero(ctx, id, old, old_rot[2], pos, yaw);
    }
    let on = 1 < w.mobys[id].state;
    hologram(&mut w.mobys[id], 0xac, on, &mut ctx.game.rng);
}

/// `0x321ba0(m, phase, on)`: a projection's look. While it is on, or not yet faded out, the phase (a pvar) turns 0.1455
/// a tick (wrapped to ±π) and the ambient pulses between (0x20, 0xc0, 0) and (0, 0x80, 0) by `(sin + 0.5) / 2`, one
/// tick in twenty (`0x3117a0`) 0.3 of the way to (0xff, 0xff, 0x80); the alpha (`+0x23`) goes 3 a tick up to 0x40 on, down
/// to 0 off. So a platform spawned at 0x80 fades out at the start and shows only while it is out.
pub(crate) fn hologram(m: &mut crate::moby::Moby, phase: usize, on: bool, rng: &mut crate::rng::Rng) {
    if m.alpha == 0 && !on { return; }
    let p = add_rot(m.pv_f(phase), 0.145_444_1);
    m.set_pv_f(phase, p);
    let lerp = |t: f32, a: [u8; 3], b: [u8; 3]| -> [u8; 3] { std::array::from_fn(|k| (a[k] as f32 * (1.0 - t) + b[k] as f32 * t) as u8) };
    let mut c = lerp((p.sin() + 0.5) * 0.5, [0x20, 0xc0, 0x00], [0x00, 0x80, 0x00]);
    if rng.randf(0.0, 1.0) < 0.05 { c = lerp(0.3, c, [0xff, 0xff, 0x80]); }
    m.ambient = c;
    m.alpha = match (on, m.alpha) {
        (false, a) if a < 4 => 0,
        (false, a) => a - 3,
        (true, a) if a < 0x3d => a + 3,
        (true, _) => 0x40,
    };
}

/// 0x0a95 (`0x3d01f8`, 1 placed): the Dynamo (item 0x24) to pick up. Not had yet it floats 0.75 over its place at
/// 1.5 times its scale (else it is gone at once), turning 4.5° a tick; Ratchet in its cuboid `+0x04` asks for the
/// scene 0x26 (`0x2f4ee8`, then `0x2f5030`: the chain started) and it waits (2), hidden while the scene plays. Once no
/// scene is asked for or playing (`0x371ba8`) Ratchet is put at the cuboid `+0x08` (`0x2b9e68`), the Dynamo
/// is his (`0x2f46e0`), asked for in his hand (`0x3227d8`), the autosave (`0x303030(0, −1)` = L00 `0x30d658`,
/// crate::game::GameState::autosave) and it is gone.
///
/// Not ported: its sparkle (`0x3cff58`), the message 0x1225 (`0x327448`), the camera of
/// the moby `+0x0c` (`0x42d968`), the help 0x9b9 after three minutes.
pub fn update_0a95(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::items::DYNAMO;
    let scale_of = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    match w.mobys[id].state {
        0 => {
            if ctx.game.items.get(DYNAMO as usize).copied().unwrap_or(0) != 0 {
                w.delete(id);
                return;
            }
            let m = &mut w.mobys[id];
            m.pos[2] += 0.75;
            m.scale = scale_of * 1.5;
            m.set_state(1, -1);
        }
        1 => {
            let m = &mut w.mobys[id];
            m.rot[2] = add_rot(m.rot[2], 0.078_539_82);
            if !ctx.level.in_cuboid(m.pv_i(4), ctx.hero.pos) { return; }
            if !ctx.game.scenes.queue.push(0x26) { return; }
            ctx.game.scenes.start_queue(ctx.hero.hp);
            w.mobys[id].set_state(2, -1);
        }
        2 => {
            let m = &mut w.mobys[id];
            m.state_ticks = m.state_ticks.wrapping_add(1);
            if ctx.game.scenes.mode == crate::scene::SCENE {
                m.drawn = 0;
                m.mode |= 1;
            }
            if ctx.game.scenes.in_scene() { return; }
            if let Some((pos, rot)) = ctx.level.cuboid_place(m.pv_i(8)) {
                ctx.hero.teleport(pos, rot);
                // The game holds him in 0x6f for the camera of `+0x0c` (`0x42d968`, not ported): idle at once here.
                ctx.hero.request_state(0, true);
            }
            // `0x2e99e8(0x24)` then `0x3186d0(0x24)` (L01's `0x2f46e0` / `0x3227d8`): his, then in his hand.
            ctx.game.get_item(DYNAMO);
            let held = ctx.game.held;
            ctx.hero.items.ask(held, DYNAMO);
            ctx.game.autosave(-1);
            w.delete(id);
        }
        _ => {}
    }
}

/// 0x0a7b (`0x3cb158`, 3 placed): a conveyor platform a Dynamo target slides out. Poked (`+0xbc`) at home (1, no
/// collision there) it goes over `+0x60` ticks (2: `t` `+0x70`, eased `(1 − cos πt)/2`) toward the cuboid `+0x94`
/// (its distance kept in `+0x98` at the set-up; −1: 10 along its first row), holds `+0x64` ticks (3), comes back (4)
/// and, home, its group's pokes cleared, waits again (1). Out (2..4) its belt pushes whoever stands on it along its
/// first row, `+0x68` · `+0x7c` a second (the mover block `+0x20`, `0x322668`: the belt's push, not the platform's
/// slide).
///
/// Out, it draws its belt ([`draw_0a7b`]). Not ported: its loop sound (`+0x90`, when on screen within 255).
pub fn update_0a7b(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let solid = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
    let cuboid = ctx.level.cuboid_place(w.mobys[id].pv_i(0x94)).map(|(p, _)| p);
    let m = &mut w.mobys[id];
    let place = |m: &mut crate::moby::Moby, t: f32| {
        let f = (1.0 - (t * PI).cos()) * 0.5;
        let home = m.pv_v(0x80);
        let d = match cuboid {
            Some(c) => set_len(sub(c, home), m.pv_f(0x98) * f),
            None => set_len(m.rows[0], f * 10.0),
        };
        m.pos = add(home, d);
    };
    match m.state {
        0 => {
            m.set_pv_i(0x90, -1);
            m.set_pv_f(0x70, 0.0);
            m.set_pv_i(0x5c, m.pv_i(0x5c) | 4);
            m.set_pv_i(0x6c, 0);
            m.set_pv_i(0x74, 0);
            m.has_collision = false;
            let pos = m.pos;
            m.set_pv_v(0x80, pos);
            if let Some(c) = cuboid { m.set_pv_f(0x98, crate::hero::physics::dist(pos, c)); }
            m.set_state(1, -1);
        }
        1 => {
            if m.timer != 0 {
                m.has_collision = solid;
                m.set_state(2, -1);
            }
        }
        2 => {
            let t = (m.pv_f(0x70) + 1.0 / m.pv_f(0x60)).clamp(0.0, 1.0);
            m.set_pv_f(0x70, t);
            place(m, t);
            if 1.0 <= t {
                m.set_pv_i(0x6c, m.pv_i(0x64));
                m.set_state(3, -1);
            }
        }
        3 => {
            let mut t = m.pv_i(0x6c);
            if crate::moby::countdown(&mut t) { m.set_state(4, -1); }
            m.set_pv_i(0x6c, t);
        }
        4 => {
            let t = (m.pv_f(0x70) - 1.0 / m.pv_f(0x60)).clamp(0.0, 1.0);
            m.set_pv_f(0x70, t);
            place(m, t);
            if t <= 0.0 {
                m.has_collision = false;
                let g = m.group;
                m.set_state(1, -1);
                if g != -1 {
                    for i in usize::try_from(g).ok().and_then(|g| w.groups.get(g)).cloned().unwrap_or_default() { w.mobys[i].timer = 0; }
                }
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    m.timer = 0;
    if (2..=4).contains(&m.state) {
        w.register_draw(id);
        let m = &mut w.mobys[id];
        let push = set_len(m.rows[0], m.pv_f(0x68) * m.pv_i(0x7c) as f32 * 0.016_666_668);
        let (pos, yaw) = (m.pos, m.rot[2]);
        carry_hero(ctx, id, sub(pos, push), yaw, pos, yaw);
    }
}

/// A belt of light (`0x3cac30` / `0x3d2ea8`): five layers of strips (ALPHA 0x44) from `base` stepping `along` (`step`
/// of the way a quad), ±`half` across, scrolling with `phase`, each edge's alpha sin(πk) × `fade` × 102.4 (the first
/// 0). Layer 0 green (0.25, 1, 0.5) `dz` up; 1 blue (0.25, 0.5, 1), half a texture on; 2 red, `dz` more, at
/// `scroll[0]` times the scroll, ±`red_half` across, its steps `shrink` as long and as many more; 3 and 4 white at
/// `scroll[1]` times the scroll, as 2 but `rail` to each side.
struct Beam {
    fx: usize,
    base: V3,
    along: V3,
    step: f32,
    half: V3,
    rail: V3,
    dz: f32,
    red_half: f32,
    shrink: f32,
    scroll: [f32; 2],
    phase: f32,
    fade: f32,
}

fn draw_beam(b: &Beam, out: &mut Vec<crate::fx::FxQuad>) {
    let rgb = |r: f32, g: f32, bl: f32| (r * 255.0) as u32 | ((g * 255.0) as u32) << 8 | ((bl * 255.0) as u32) << 16;
    let frac = |x: f32| x - x.trunc();
    let (mut base, mut along, mut half, mut step) = (b.base, b.along, b.half, b.step);
    for layer in 0..5 {
        let (start, colour, v) = match layer {
            0 => {
                base[2] += b.dz;
                (base, rgb(0.25, 1.0, 0.5), frac(b.phase))
            }
            1 => (base, rgb(0.25, 0.5, 1.0), frac(b.phase + 0.5)),
            2 => {
                base[2] += b.dz;
                half = set_len(half, b.red_half);
                along = scale(along, b.shrink);
                step *= b.shrink;
                (base, rgb(1.0, 0.0, 0.0), frac(b.phase * b.scroll[0]))
            }
            3 => (add(base, b.rail), rgb(1.0, 1.0, 1.0), frac(b.phase * b.scroll[1])),
            _ => (sub(base, b.rail), rgb(1.0, 1.0, 1.0), frac(b.phase * b.scroll[1])),
        };
        let st = [[0.0, v], [1.0, v], [0.0, v + 1.0], [1.0, v + 1.0]];
        let mut e = start;
        let mut prev = (sub(e, half), add(e, half), colour);
        e = add(e, along);
        let mut k = step;
        while k < 1.0 {
            let a = ((k * PI).sin() * b.fade * 102.4) as i32 as u32;
            let c = (colour & 0xff_ffff) | a << 24;
            let (l, r) = (sub(e, half), add(e, half));
            e = add(e, along);
            out.push(crate::fx::FxQuad { fx: b.fx, additive: false, corners: [prev.0, prev.1, l, r], st, rgba: [prev.2, prev.2, c, c] });
            prev = (l, r, c);
            k += step;
        }
    }
}

/// `0x3cac30` (0x0a7b out, registered each tick): its belt ([`draw_beam`], FX 0x3f + `+0x78`) behind it along its
/// first row, scrolling with `+0x74` (down `+0x68` / 120 a frame), fading with the slide `+0x70`. Its scale `s`
/// against the class's: the start 10·s back with the direction `+0x7c` 1 (else at it), stepping 2 × `+0x7c` at 0.2
/// a step, ±2·s across, 0.02 up a layer; the red ±0.4·s with steps 0.4 as long, the scrolls 3 and 3.5, the rails 1.6·s.
pub fn draw_0a7b(w: &mut MobyWorld, id: usize, out: &mut Vec<crate::fx::FxQuad>) {
    let class_scale = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    let m = &mut w.mobys[id];
    let s = if class_scale != 0.0 { m.scale / class_scale } else { 1.0 };
    let phase = m.pv_f(0x74) - m.pv_f(0x68) * 0.016_666_668 / 2.0;
    m.set_pv_f(0x74, phase);
    let dir = m.pv_i(0x7c);
    let (row0, row1) = (m.rows[0], m.rows[1]);
    let base = if dir == 1 { add(m.pos, set_len(row0, s * -10.0)) } else { m.pos };
    let beam = Beam {
        fx: 0x3f + m.pv_i(0x78) as usize,
        base,
        along: set_len(row0, 2.0 * dir as f32),
        step: 0.2,
        half: set_len(row1, s * -2.0),
        rail: set_len(row1, 2.0 * s * 0.8),
        dz: 0.02,
        red_half: 2.0 * s * 0.2,
        shrink: 0.4,
        scroll: [3.0, 3.5],
        phase,
        fade: m.pv_f(0x70),
    };
    draw_beam(&beam, out);
}

/// `0x3d2ea8` (0x0a9d open, registered each tick): its light ([`draw_beam`], FX 0x3f + `+0xb4`) at its home `+0x60`,
/// from 1.05 back along its first row one step of 1.05 (half a step a quad), ±3.2 across, 0.02 down a layer,
/// scrolling with `+0xb8` (down 2.5 / 60 / 1.05 a frame), fading with its opening `+0xac`; the red ±1.6 with half
/// steps, the scrolls 3 and 4, the rails 1.6 (`$gp+0x1484..0x14ec`).
pub fn draw_0a9d(w: &mut MobyWorld, id: usize, out: &mut Vec<crate::fx::FxQuad>) {
    let m = &mut w.mobys[id];
    let phase = m.pv_f(0xb8) - 2.5 * 0.016_666_668 / 1.05;
    m.set_pv_f(0xb8, phase);
    let (row0, row1) = (m.rows[0], m.rows[1]);
    let beam = Beam {
        fx: 0x3f + m.pv_i(0xb4) as usize,
        base: add(m.pv_v(0x60), set_len(row0, -1.05)),
        along: set_len(row0, 1.05),
        step: 0.5,
        half: set_len(row1, -3.2),
        rail: set_len(row1, 1.6),
        dz: -0.02,
        red_half: 1.6,
        shrink: 0.5,
        scroll: [3.0, 4.0],
        phase,
        fade: m.pv_f(0xac),
    };
    draw_beam(&beam, out);
}

/// 0x0a9d / 0x0aa7 (`0x3d33a0`): a gate or hatch the launcher 0x0aae works, between its place (kept at `+0x60` /
/// `+0x70`) and that place plus `+0x80` turned by its angles, its angles plus `+0x90`. Set up (0) it is open for
/// good (2, `+0xa8`) when its mission is done or its uid counted, else shut (1). Poked (`+0xbc`) it opens over `+0xa4`
/// ticks (2: `t` `+0xac`, eased `(1 − cos πt)/2`), holds `+0xaa` ticks (3: `+0xb0`; while poked, longer), closes (4;
/// poked, it opens again). Ratchet in its cuboid `+0xa0` opens it for good and counts its uid. It carries Ratchet
/// (`0x318560`, the block `+0x20`); a 0x0a9d open draws its light ([`draw_0a9d`]); with `+0xa9` its pokes last a
/// tick.
pub fn update_gate(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let (old, old_rot) = (w.mobys[id].pos, w.mobys[id].rot);
    let inside = ctx.level.in_cuboid(w.mobys[id].pv_i(0xa0), ctx.hero.pos);
    let m = &mut w.mobys[id];
    let pose = |m: &mut crate::moby::Moby| {
        let t = m.pv_f(0xac);
        let f = (1.0 - (t * PI).cos()) * 0.5;
        let r = rows_of(m.pv_v(0x70));
        let o = scale(m.pv_v(0x80), f);
        m.pos = add(m.pv_v(0x60), add(add(scale(r[0], o[0]), scale(r[1], o[1])), scale(r[2], o[2])));
        for k in 0..3 {
            let home = m.pv_f(0x70 + 4 * k);
            m.rot[k] = lerp_rot(home, add_rot(home, m.pv_f(0x90 + 4 * k)), f);
        }
    };
    let duration = m.pv_f(0xa4);
    match m.state {
        0 => {
            let (pos, rot) = (m.pos, m.rot);
            m.set_pv_v(0x60, pos);
            m.set_pv_v(0x70, rot);
            m.set_pv_f(0xac, 0.0);
            m.set_pv_f(0xb8, 0.0);
            let done = ctx.game.missions.get(ctx.game.level.max(0) as usize * 0x10 + m.mission as usize).is_some_and(|b| b & 0x80 != 0);
            if !done && ctx.game.uid_count(m.uid) == 0 {
                m.set_state(1, -1);
            } else {
                m.set_pv_b(0xa8, 1);
                m.set_state(2, -1);
            }
        }
        1 => {
            if m.timer != 0 { m.set_state(2, -1); }
            if inside {
                ctx.game.count_uid(m.uid);
                m.set_pv_b(0xa8, 1);
                m.set_state(2, -1);
            }
        }
        2 => {
            let t = (m.pv_f(0xac) + 1.0 / duration).clamp(0.0, 1.0);
            m.set_pv_f(0xac, t);
            pose(m);
            if 1.0 <= t {
                m.set_pv_i(0xb0, m.pv_s(0xaa) as i32);
                m.set_state(3, -1);
            }
        }
        3 => {
            if inside {
                ctx.game.count_uid(m.uid);
                m.set_pv_b(0xa8, 1);
            }
            if m.pv_b(0xa8) == 0 && m.timer == 0 {
                let mut t = m.pv_i(0xb0);
                if crate::moby::countdown(&mut t) { m.set_state(4, -1); }
                m.set_pv_i(0xb0, t);
            }
        }
        4 => {
            let t = (m.pv_f(0xac) - 1.0 / duration).clamp(0.0, 1.0);
            m.set_pv_f(0xac, t);
            pose(m);
            if t <= 0.0 { m.set_state(1, -1); }
            if m.timer != 0 { m.set_state(2, -1); }
            if inside {
                m.set_pv_b(0xa8, 1);
                m.set_state(2, -1);
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    let state = m.state;
    if m.o_class == 0x0a9d && (2..=4).contains(&state) { w.register_draw(id); }
    if state < 5 {
        let (pos, yaw) = (w.mobys[id].pos, w.mobys[id].rot[2]);
        carry_hero(ctx, id, old, old_rot[2], pos, yaw);
    }
    let m = &mut w.mobys[id];
    if m.pv_b(0xa9) != 0 { m.timer = 0; }
}

/// `0x338b68(step, m, path, &pos, i, dir)`: along the path from its point `i` toward the next (`dir` 1: past the
/// last the first; else back, before the first the last): `pos` put on that leg at its distance along it + `step`,
/// on to the next leg past its end. Returns the point the leg starts at.
fn path_step(points: &[[f32; 4]], step: f32, pos: &mut V3, i: usize, dir: i32) -> usize {
    let n = points.len();
    let next = |i: usize| -> usize {
        if i == n - 1 { if 1 <= dir { 0 } else { n - 2 } } else if i == 0 { if 1 <= dir { 1 } else { n - 1 } } else { (i as i32 + dir) as usize }
    };
    let p = |k: usize| -> V3 { let q = points[k]; [q[0], q[1], q[2]] };
    let mut i = i;
    let j = next(i);
    let leg = sub(p(j), p(i));
    let l = crate::hero::physics::len(leg);
    let mut d = set_len(leg, 1.0);
    let mut t = crate::hero::physics::dot(sub(*pos, p(i)), d) + step;
    if l < t {
        d = set_len(sub(p(next(j)), p(j)), 1.0);
        t -= l;
        i = j;
    }
    *pos = add(p(i), set_len(d, t));
    i
}

/// 0x0a9e / 0x0a9f (`0x3d3b20`, sent by 0x0aae): at 0.95 of its class's scale, along the path `+0x74` (from the
/// point `+0x78`) at its launcher's `+0x20` a second; going down, its launcher's third moby (`+0x0c`) is poked (and
/// the first time, a sound); at the path's last point that poke is cleared and it is gone. It carries Ratchet.
///
/// Not ported: its sounds (`0x356978`).
pub fn update_sent(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let class_scale = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    let launcher = w.mobys[id].pv_i(0x70) as usize;
    let Some(lm) = w.mobys.get(launcher) else { return };
    let (speed, far) = (lm.pv_f(0x20), lm.pv_i(0xc));
    let Some(points) = usize::try_from(w.mobys[id].pv_i(0x74)).ok().and_then(|p| ctx.level.paths.get(p)).cloned() else { return };
    if points.len() < 2 { return; }
    let m = &mut w.mobys[id];
    m.scale = class_scale * 0.95;
    let (old, yaw) = (m.pos, m.rot[2]);
    m.set_pv_v(0x60, old);
    let mut pos = m.pos;
    let i = path_step(&points, speed * 0.016_666_668, &mut pos, m.pv_i(0x78).max(0) as usize, 1);
    m.pos = pos;
    m.set_pv_i(0x78, i as i32);
    let poke = |w: &mut MobyWorld, v: u8| if let Some(f) = usize::try_from(far).ok().and_then(|f| w.mobys.get_mut(f)) { f.timer = v; };
    if pos[2] < old[2] {
        m.set_pv_s(0x7c, m.pv_s(0x7c) | 0x80);
        poke(w, 1);
    }
    if i == points.len() - 1 {
        poke(w, 0);
        w.delete(id);
        return;
    }
    w.rebuild(id, &*ctx.host);
    carry_hero(ctx, id, old, yaw, pos, yaw);
}

/// 0x0aae (`0x3d3cf0`, 1 placed): the launcher. Poked (1) it pokes its first moby (`+0x04`, the gate) and for
/// `+0x24` ticks (2) every `+0x00` ticks sends a 0x0a9e or 0x0a9f (`0x3d3a18`) from the cuboid `+0x18` or `+0x1c`
/// (the pattern `0x297c70`: 0 the first of each, 1 the second of each, 2 the second class from the first cuboid) on
/// the path `+0x10` + 4·cuboid, poking its second moby (`+0x08`, the hatch) for 40 ticks each time; then (3) the gate's
/// poke and its group's cleared, waiting again (1). While it runs and Ratchet is in its cuboid `+0x38`, a camera
/// tweak (priority 5, `0x2d7468`) holds: pivot 6, firm, the stick off, facing −x once.
pub fn update_0aae(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const PATTERN: [i32; 16] = [0, 1, 2, 0, 0, 1, 0, 2, 0, 0, 1, 2, 0, 0, 1, 0];
    let poke = |w: &mut MobyWorld, at: i32, v: u8| if let Some(m) = usize::try_from(at).ok().and_then(|i| w.mobys.get_mut(i)) { m.timer = v; };
    let m = &mut w.mobys[id];
    match m.state {
        0 => {
            m.set_pv_i(0x34, 0);
            m.set_state(if m.pv_i(0x10) == -1 || m.pv_i(0x14) == -1 { 4 } else { 1 }, -1);
        }
        1 => {
            if m.timer != 0 {
                let gate = m.pv_i(4);
                m.set_pv_i(0x28, 0);
                m.timer = 0;
                m.set_pv_i(0x3c, 0);
                m.set_pv_i(0x2c, m.pv_i(0x24));
                m.set_state(2, -1);
                poke(w, gate, 1);
            }
        }
        2 => {
            let mut t = m.pv_i(0x28);
            let due = crate::moby::countdown(&mut t);
            m.set_pv_i(0x28, t);
            if due {
                let k = m.pv_i(0x3c);
                match PATTERN.get(k as usize).copied().unwrap_or(-1) {
                    0 => { m.set_pv_s(0x30, 0); m.set_pv_s(0x32, 0); }
                    1 => { m.set_pv_s(0x30, 1); m.set_pv_s(0x32, 1); }
                    2 => { m.set_pv_s(0x30, 0); m.set_pv_s(0x32, 1); }
                    _ => {}
                }
                m.set_pv_i(0x3c, k + 1);
                let (sel, kind) = (m.pv_s(0x30).clamp(0, 1) as usize, m.pv_s(0x32));
                let path = m.pv_i(0x10 + 4 * sel);
                let place = ctx.level.cuboid_place(m.pv_i(0x18 + 4 * sel));
                let (period, hatch) = (m.pv_i(0), m.pv_i(8));
                m.set_pv_i(0x28, period);
                if let Some((pos, rot)) = place {
                    let o = 0x0a9e + kind;
                    let scale = w.class(o).map_or(1.0, |c| c.scale) * 0.95;
                    let s = w.create(o);
                    let sm = &mut w.mobys[s];
                    (sm.drawn, sm.update_dist, sm.draw_dist, sm.state, sm.timer) = (1, 0xff, 0xff, 0, 0);
                    sm.scale = scale;
                    sm.pos = pos;
                    sm.rot = rot;
                    sm.set_pv_v(0x60, pos);
                    sm.set_pv_i(0x70, id as i32);
                    sm.set_pv_s(0x7c, sel as i16);
                    sm.set_pv_s(0x7e, -1);
                    sm.set_pv_i(0x74, path);
                    sm.set_pv_i(0x78, 0);
                    w.rebuild(s, &*ctx.host);
                }
                poke(w, hatch, 1);
            }
            let m = &mut w.mobys[id];
            if m.pv_i(0x28) < m.pv_i(0) - 0x28 {
                let hatch = m.pv_i(8);
                poke(w, hatch, 0);
            }
            let m = &mut w.mobys[id];
            let mut t = m.pv_i(0x2c);
            let over = crate::moby::countdown(&mut t);
            m.set_pv_i(0x2c, t);
            if over { m.set_state(3, -1); }
        }
        3 => {
            let (gate, g) = (m.pv_i(4), m.group);
            m.set_state(1, -1);
            poke(w, gate, 0);
            if g != -1 {
                for i in usize::try_from(g).ok().and_then(|g| w.groups.get(g)).cloned().unwrap_or_default() { w.mobys[i].timer = 0; }
            }
        }
        _ => {}
    }
    // The camera: `+0x34` the request + 1 (0 none).
    let m = &w.mobys[id];
    let held = m.pv_i(0x34) - 1;
    let want = m.state == 2 && ctx.level.in_cuboid(m.pv_i(0x38), ctx.hero.pos);
    if want && held < 0 {
        if let Some(slot) = ctx.game.cam_tweaks.request(5) {
            let t = &mut ctx.game.cam_tweaks.slots[slot];
            t.dir = [-1.0, 0.0, 0.0];
            t.firm = true;
            t.pivot_h = 6.0;
            t.no_stick = true;
            t.face_once = true;
            w.mobys[id].set_pv_i(0x34, slot as i32 + 1);
        }
    } else if !want && 0 <= held {
        ctx.game.cam_tweaks.release(held as usize);
        w.mobys[id].set_pv_i(0x34, 0);
    }
}

/// 0x0a1e (`0x3bd370`, Oozla's snapping flower): open (1, sequence 0) until Ratchet lands on it (his ground moby,
/// grounded), then (2, sequence 1) `+0x50` seconds (`+0x60`; not while its rest `+0x70` runs) before it snaps (3,
/// sequence 2 at 1.2 times). As its frame passes 4 it is a target (mode 0x1000); Ratchet still on it and under half a
/// unit above it is caught (4, `+0x68`, its collision off): held in 0x6f, pulled 1/15 a tick toward 2 over it, still.
/// As the frame passes 46 the caught one is bitten — under 2 health dead (`0x2b31f0`), else hit for `+0x34` (`0x31d128`
/// / `0x31d378`) — and let go, a rest of 120 ticks; its sequence over, open again (1). It is never hit itself (`+0xa8`
/// −1).
///
/// Not ported: the pad's rumbles (`0x2cc438`), the snap's sound, the hold's camera (`0x2c7c68`).
pub fn update_0a1e(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let class_scale = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    let frame = ctx.host.frame_time(&w.mobys[id]);
    let seq = super::props::seq(w, id, ctx);
    let on = ctx.hero.ground_moby == Some(id);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.set_state(1, -1);
            m.coll_disable = 3;
            m.mode &= !mode::TARGET;
            if seq != 0 { ctx.host.set_anim(&w.mobys[id], 0, 0, 2); }
        }
        1 => {
            if on && ctx.hero.grounded_ticks != 0 {
                let m = &mut w.mobys[id];
                m.set_state(2, -1);
                m.set_pv_i(0x60, (m.pv_f(0x50) * 60.0) as i32);
                if seq != 1 { ctx.host.set_anim(&w.mobys[id], 1, 0, 10); }
            }
        }
        2 => {
            let m = &mut w.mobys[id];
            let mut rest = m.pv_i(0x70);
            let rested = crate::moby::countdown(&mut rest);
            m.set_pv_i(0x70, rest);
            if rested {
                let mut t = m.pv_i(0x60);
                let snap = crate::moby::countdown(&mut t);
                m.set_pv_i(0x60, t);
                if snap {
                    m.set_state(3, -1);
                    if seq != 2 { ctx.host.set_anim(&w.mobys[id], 2, 0, 6); }
                    ctx.host.set_anim_speed(&w.mobys[id], 1.2);
                }
            }
        }
        3 => {
            let m = &mut w.mobys[id];
            if m.pv_f(0x74) < 4.0 && 4.0 < frame {
                m.mode |= mode::TARGET;
                m.set_pv_i(0x64, 600);
                if on && ctx.hero.height < 0.5 {
                    m.set_pv_i(0x68, 1);
                    m.coll_disable = u32::MAX;
                } else {
                    m.coll_disable = 0x8000_0000;
                }
                m.set_state(4, -1);
            }
        }
        4 => {
            let caught = w.mobys[id].pv_i(0x68) != 0;
            if w.mobys[id].pv_f(0x74) < 46.0 && 46.0 < frame {
                if caught {
                    if ctx.hero.hp < 2 {
                        ctx.hero.die();
                    } else if let Some(h) = ctx.hero_moby {
                        let dmg = w.mobys[id].pv_b(0x34) as f32;
                        let t = HitTemplate::new(dmg, Some(id), 1, [0.0, 0.0, 0.0, 5_627.987]);
                        let p = w.mobys[id].pos;
                        w.deliver_hit_any(h, &t, [p[0], p[1], p[2], 1.0]);
                    }
                    let m = &mut w.mobys[id];
                    m.set_pv_i(0x68, 0);
                    m.set_pv_i(0x70, 0x78);
                }
                let m = &mut w.mobys[id];
                m.coll_disable = 3;
                m.mode &= !mode::TARGET;
            }
            if super::props::wrapped(w, id, ctx) {
                w.mobys[id].set_state(1, -1);
                if seq != 0 { ctx.host.set_anim(&w.mobys[id], 0, 0, 10); }
            } else if w.mobys[id].pv_i(0x68) != 0 {
                if ctx.hero.state != 0x6f { ctx.hero.request_state(0x6f, true); }
                let p = w.mobys[id].pos;
                let to = [p[0], p[1], p[2] + 2.0];
                let h = &mut ctx.hero;
                h.pos = add(h.pos, scale(sub(to, h.pos), 0.066_666_67));
                (h.vel, h.disp, h.eff, h.eff_v) = ([0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]);
                let m = &mut w.mobys[id];
                m.set_pv_i(0x64, m.pv_i(0x64).min(0x3c));
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    m.hit_slot = -1;
    m.scale = class_scale;
    m.set_pv_f(0x74, frame);
}
/// 0x0ace (`0x3d42b0`): the Tractor Beam's seller at the end of the slide tube. The price is item 0x2e's record's
/// (`0x263820 + 0xe0·0x139596`, 1000 bolts). By state:
/// * **0**: the Tractor Beam had (`0x1a7b2e`) deletes it (`0x307440`); else 1, or with scene 0x27 seen (`0x13978c`)
///   3 when the bolts are under the price, else 4; its grid cells (`0x313ae0`) and its prop 0xd7e made (`0x3070d8`:
///   its update and draw distances, drawn).
/// * **1**: Ratchet in the cuboid `+0x120` queues the talk scene 0x27 (`0x2ea1f0` → `0x2f4ee8`) and starts it (`0x2ea338`
///   → `0x2f5030`): 2.
/// * **2** and **5**: hidden with its prop while the scene plays (scene mode, `0x1a8f40` = 2); after it (`0x367d78`) shown
///   again. 2: Ratchet put at the cuboid `+0x120` (`0x2b9b38(.., 0, 1)`), then 3 or 4 by the bolts. 5: its group's
///   timers set to 1 (`0x3127b8`) and, the Tractor Beam not had yet, the bolts paid, the bolt counter shown (`0x3032e8(0xb4)`),
///   the Tractor Beam his (`0x2e99e8` / `0x3186d0`: L00's `0x2f46e0` / `0x3227d8`), the message 0x1226 (`0x31d0e0`), the
///   help 0x9bc in slot 0x13 (`0x2ea578`); the prop and the seller gone.
/// * **3** (short of bolts; more than the price → 4) and **4** (enough; fewer → the counter shown, 3): while Ratchet can
///   talk to it (crate::moby::talk::can_talk, 2.5) the bolt counter shows and the second message box the price in the text 0x1300
///   (3) or 0x12fe (4) (`0x325830`); in 4 a △ press (`0x138324 & 0x10`) queues the sale's scene 0x28 and starts it: 5.
///
/// * **Every tick** (not deleted): its idle and look (crate::moby::talk::idle / look: looking in sequence 0, no
///   fidget, the pitch within ±10°, `0x3d4804..0x3d4bb8`; the aims `0x31a0e0`).
///
/// It marks its talk record (`0x3259b0`, crate::moby::talk::mark) once the scene 0x27 is queued and with the texts
/// 0x1300 / 0x12fe, holds the level's NPC busy word `0x1b22a8` (crate::moby::talk::busy) while its scenes play, and
/// asks for the autosave `0x303030(0, −1)` after the sale (crate::game::GameState::autosave).
///
/// Not ported: its prop's set-up and joint (`0x309b28`, `0x315f20`, `0x31a700(m, prop, 2, 0)`), the camera
/// `0x42d968` of `+0x12c`.
pub fn update_0ace(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::moby::talk::{self, Layout, Timer};
    const LOOK: Layout = Layout { look_seq: 0, fidget: None, idle: 0x11e, seen: Timer::Word(0x114), glance: Timer::Word(0x118), pitch: 0.174_532_95 };
    states_0ace(w, id, ctx);
    if 0x80 <= w.mobys[id].state { return; }
    talk::idle(w, id, ctx, &LOOK);
    talk::look(w, id, ctx, &LOOK);
}

fn states_0ace(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::items::TRACTOR;
    const ZONE: usize = 0x120;
    const PROP: usize = 0x128;
    const PROP_CLASS: i16 = 0x0d7e;
    let price = ctx.level.items.get(TRACTOR as usize).map_or(0, |r| r.price);
    let had = ctx.game.items.get(TRACTOR as usize).is_some_and(|&b| b != 0);
    let bolts = ctx.game.bolts as i32;
    let prop = |w: &MobyWorld| w.mobys[id].pv_link(PROP).filter(|&c| w.mobys.get(c).is_some_and(|m| m.state < 0x80));
    let show = |w: &mut MobyWorld, on: bool| {
        for i in std::iter::once(id).chain(prop(w)) {
            let m = &mut w.mobys[i];
            if on { m.drawn = 1; m.mode &= !1; } else { m.drawn = 0; m.mode |= 1; }
        }
    };
    match w.mobys[id].state {
        0 => {
            if had { return w.delete(id); }
            let next = if ctx.game.scenes_seen.get(0x27).copied().unwrap_or(false) { if bolts < price { 3 } else { 4 } } else { 1 };
            w.mobys[id].set_state(next, -1);
            w.rebuild(id, &*ctx.host);
            if w.class(PROP_CLASS).is_some() {
                let c = w.create(PROP_CLASS);
                let (pos, ud, dd) = (w.mobys[id].pos, w.mobys[id].update_dist, w.mobys[id].draw_dist);
                let m = &mut w.mobys[c];
                m.pos = pos;
                (m.update_dist, m.draw_dist, m.drawn) = (ud, dd, 1);
                w.mobys[id].set_pv_i(PROP, c as i32);
            }
        }
        1 => {
            if !ctx.level.in_cuboid(w.mobys[id].pv_i(ZONE), ctx.hero.pos) { return; }
            if ctx.game.scenes.queue.push(0x27) {
                crate::moby::talk::mark(w, id, ctx);
                ctx.game.scenes.start_queue(ctx.hero.hp);
                w.mobys[id].set_state(2, -1);
            }
        }
        2 | 5 => {
            let state = w.mobys[id].state;
            crate::moby::talk::busy(ctx, true);
            if ctx.game.scenes.mode == crate::scene::SCENE { show(w, false); }
            if ctx.game.scenes.in_scene() { return; }
            crate::moby::talk::busy(ctx, false);
            show(w, true);
            if state == 2 {
                if let Some((pos, rot)) = ctx.level.cuboid_place(w.mobys[id].pv_i(ZONE)) {
                    ctx.hero.teleport(pos, rot);
                    ctx.hero.request_state(0, true);
                }
                w.mobys[id].set_state(if bolts < price { 3 } else { 4 }, -1);
                return;
            }
            let group = w.mobys[id].group as i32;
            w.poke_group(group, 1);
            if had { return; }
            ctx.game.bolts = (bolts - price).max(0) as u32;
            ctx.game.show_bolts = Some(0xb4);
            ctx.game.get_item(TRACTOR);
            let held = ctx.game.held;
            ctx.hero.items.ask(held, TRACTOR);
            ctx.game.messages.push(crate::msgbox::Request::Text { text: 0x1226, ticks: None });
            ctx.game.help(0x9bc, 0x13);
            ctx.game.autosave(-1);
            if let Some(c) = prop(w) { w.delete(c); }
            w.delete(id);
        }
        3 | 4 => {
            let state = w.mobys[id].state;
            if state == 3 && price < bolts { return w.mobys[id].set_state(4, -1); }
            if state == 4 && bolts < price {
                ctx.game.show_bolts = Some(0xb4);
                return w.mobys[id].set_state(3, -1);
            }
            if !crate::moby::talk::can_talk(w, id, ctx, 2.5, 10) { return; }
            ctx.game.show_bolts = Some(0xb4);
            let text = if state == 3 { 0x1300 } else { 0x12fe };
            crate::moby::talk::say(ctx, text, &[price]);
            crate::moby::talk::mark(w, id, ctx);
            if state == 4 && ctx.hero.items.pressed & crate::pad::button::TRIANGLE != 0 && ctx.game.scenes.queue.push(0x28) {
                ctx.game.scenes.start_queue(ctx.hero.hp);
                w.mobys[id].set_state(5, -1);
            }
        }
        _ => {}
    }
}

/// 0x061c (`0x3a6fb8`, 22 placed): a rider on a path of the swamp (pvars: `+0x50` the path, `+0x54` its height a tick,
/// `+0x58` where it starts (a share of the points), `+0x5c` where it is, `+0x60` / `+0x68` its velocity when knocked off,
/// `+0x70` the path loops, `+0x74` its step a tick, `+0x78` its sinking ticks). By state:
/// * **0**: no path (−1) deletes it; else the hits counted (`gp+0x834`) cleared, the step 6 a second (`gp+0x82c`)
///   over the first segment's length, the path looped when that and the length from the first point to the last differ
///   by under 0.1 (as the game compares them), the start `+0x58` · the points; 1, updated at any distance, its scale
///   × 2 (`gp+0x830`).
/// * **1**: its pose on the path (crate::paths::pose: the place, the pitch halved, the yaw), raised by `+0x54`, the
///   step on (wrapping past the points); with its sequence having wrapped (`+0x60 & 2`) sequence 0 rising, else 1 (a
///   10-tick blend: the animation's trigger sounds go with them). A hit with the flags 0x10000 (`0x313d88`) knocks it
///   off: 0.05 a tick along its facing (`gp+0x82c` / 120 through its rows), 0.05 down; the fourth hit of the level on
///   Oozla gives skill point 0xd (`0x1a7a75`, `0x3a7260`: crate::skill_points); 2.
/// * **2**: its first tick plays class sound 0 (`0x320328` = L00 `0x32a7c8`, `0x356978`); it flies (the velocity falling 0.003 a
///   tick, slowing to 0.98 across, its pitch easing to π), its animation at half speed; within 0.5 of the ground
///   under it (`0x312c20` = L00 `0x31ce20`) it sinks for 30 ticks: 3.
/// * **3**: its first tick plays class sound 1; it sinks at its fall's speed; then it is gone.
///
/// Not ported: the splash (`0x317148`: the billows, the splash drops, the light), the break's debris and drops
/// (`0x3a7428`) and the drop `0x31d020(0, rider, 1)`, the half animation speed of state 2, and the hint flag's save.
pub fn update_061c(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const STEP: f32 = 6.0;
    const SCALE: f32 = 2.0;
    let path_of = |ctx: &Ctx, i: i32| usize::try_from(i).ok().and_then(|i| ctx.level.paths.get(i)).filter(|p| 2 <= p.len()).cloned();
    let state = w.mobys[id].state;
    match state {
        0 | 1 => {
            let Some(points) = path_of(ctx, w.mobys[id].pv_i(0x50)) else {
                if state == 0 { return w.delete(id); }
                return;
            };
            let n = points.len();
            if state == 0 {
                ctx.game.rider_hits = 0;
                let p3 = |k: usize| [points[k][0], points[k][1], points[k][2]];
                let first = crate::hero::physics::dist(p3(0), p3(1));
                let whole = crate::hero::physics::dist(p3(0), p3(n - 1));
                let class_scale = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
                let m = &mut w.mobys[id];
                m.set_pv_f(0x74, STEP * 0.016_666_668 / first);
                m.set_pv_i(0x70, ((first - whole).abs() < 0.1) as i32);
                m.set_pv_f(0x5c, m.pv_f(0x58) * n as f32);
                m.set_state(1, -1);
                m.update_dist = 0xff;
                m.scale = class_scale * SCALE;
            }
            let m = &mut w.mobys[id];
            let z0 = m.pos[2];
            let (pos, pitch, yaw, _) = crate::paths::pose(&points, m.pv_f(0x5c), m.pv_i(0x70) != 0);
            m.pos = pos;
            m.rot[1] = pitch * 0.5;
            m.rot[2] = yaw;
            m.pos[2] += m.pv_f(0x54);
            let mut t = m.pv_f(0x5c) + m.pv_f(0x74);
            if (n as f32) < t { t -= n as f32; }
            m.set_pv_f(0x5c, t);
            if let Some(a) = ctx.host.anim(&w.mobys[id]) {
                if a.flags & 2 != 0 {
                    let rising = z0 < w.mobys[id].pos[2];
                    if rising && a.seq_b != 0 { ctx.host.set_anim(&w.mobys[id], 0, 0, 10); }
                    if !rising && a.seq_b != 1 { ctx.host.set_anim(&w.mobys[id], 1, 0, 10); }
                }
            }
            // `0x313d88(rider, 0x10000, 0)`: a hit without those flags is dropped.
            let Some(h) = w.hit_message(id) else { return };
            if h.tmpl.flags & 0x0001_0000 == 0 { return w.clear_hit(id); }
            let m = &mut w.mobys[id];
            let push = [STEP * 0.008_333_334, m.pv_f(0x64), m.pv_f(0x68)];
            let v: V3 = std::array::from_fn(|k| push[0] * m.rows[0][k] + push[1] * m.rows[1][k] + push[2] * m.rows[2][k]);
            m.set_pv_v(0x60, [v[0], v[1], -0.05]);
            ctx.game.rider_hits += 1;
            if 3 < ctx.game.rider_hits && ctx.game.level == 1 {
                // Skill point 0xd (`0x3a7260`).
                ctx.game.award_skill_point(crate::skill_points::point::RIDERS);
            }
            w.mobys[id].set_state(2, -1);
        }
        2 => {
            if w.mobys[id].first() { ctx.host.play_sound(&w.mobys[id], 0, 0); }
            let m = &mut w.mobys[id];
            let v = m.pv_v(0x60);
            m.pos = add(m.pos, v);
            m.set_pv_v(0x60, [v[0] * 0.98, v[1] * 0.98, v[2] - 0.003]);
            m.rot[0] = add_rot(-PI, (m.rot[0] + PI) * 0.95);
            let pos = m.pos;
            if crate::moby::ground_under(ctx, pos).is_some_and(|g| (g - pos[2]).abs() < 0.5) {
                let m = &mut w.mobys[id];
                m.set_pv_i(0x78, 0x1e);
                m.set_state(3, -1);
            }
        }
        3 => {
            if w.mobys[id].first() { ctx.host.play_sound(&w.mobys[id], 1, 0); }
            let m = &mut w.mobys[id];
            m.pos[2] += m.pv_f(0x68);
            let mut t = m.pv_i(0x78);
            let out = crate::moby::countdown(&mut t);
            m.set_pv_i(0x78, t);
            if out { w.delete(id); }
        }
        _ => {}
    }
}

/// `0x2eb940(text, slot, kind, zone, off)`: a zone's help — while Ratchet is in `zone` (and not in `off`, which turns
/// the slot off for good) and the slot is not spent (kind 0: never shown; else not off): kind 0 once; kind 1 again,
/// but not within 0x439 ticks of its last showing (`+4`); kind 2 the first time only marked (shown once, here, this
/// level, `+4` now), then as kind 1; kind 3 once its levels' word has bit 31.
pub(crate) fn zone_help(ctx: &mut Ctx, text: i32, slot: i32, kind: i32, zone: i32, off: i32) {
    let k = slot.max(0) as usize;
    let count = ctx.game.help_counts.get(k).copied().unwrap_or(-1);
    let spent = if kind == 0 { count as u16 >= 1 } else { count == -1 };
    if spent { return; }
    if off != -1 && ctx.level.in_cuboid(off, ctx.hero.pos) {
        ctx.game.help_counts[k] = -1;
        return;
    }
    if zone == -1 || !ctx.level.in_cuboid(zone, ctx.hero.pos) { return; }
    let g = &mut *ctx.game;
    let now = g.play_time;
    match kind {
        0 => {}
        1 | 2 => {
            if kind == 2 && count == 0 {
                g.help_counts[k] = 1;
                g.help_last[k] = g.help_last[k].max(now);
                g.help_levels[k] |= 1u32.checked_shl(g.level.max(0) as u32).unwrap_or(0) | 0x8000_0000;
                return;
            }
            let last = g.help_last[k];
            if last != 0 && now.wrapping_sub(last) < 0x439 {
                if last < now { g.help_last[k] = now; }
                return;
            }
        }
        3 if g.help_levels[k] & 0x8000_0000 != 0 => {}
        _ => return,
    }
    g.help(text, slot);
}

/// The hint manager 0x0c23 (L01 `0x3ea3b0`, one on Oozla): the level's help texts by where Ratchet is, read from its
/// pvars (`+0x68`, words): the zones `[0]`..`[6]`, `[0xa]`, `[0xc]`, `[0xd]`, `[0x10]`, `[0x11]`, `[0x20]`, `[0x28]`,
/// `[0x29]`, `[0x2b]`; `[8]` a moby shown only with the Gravity Boots (item 0x13), and its `[0xc]`. Each tick:
/// * 0x9b5 (slot 0xc, the map) once a level (its levels' word);
/// * 0x9b6 (0xd, the wrench's throw) in `[0]`, 0x9b7 (0xe, interrupting messages) in `[1]`, 0x9b8 (0xf, weapons) in
///   `[3]`, 0x9ba (0x11, the camera) in `[5]`, 0x9bb (0x12, the jump attack) in `[6]`: while their slots are unshown;
/// * 0x9b9 (0x10, the Dynamo) with the Dynamo, after 180 ticks in `[0x10]` (the slot's `+2` counting, `+4` the stay's
///   start), till Ratchet reaches `[4]` (the slot off);
/// * 0x9bc (0x13, the Tractor Beam's columns) with the Tractor Beam in `[0x11]`, a minute after its last showing; off
///   once Ratchet is in `[0x28]` or `[0x29]` (the cliff's top: `0x139653` set);
/// * 0x9e3 (0x3a, strafing) in `[0xc]`, asked every 20 ticks (`[0xb]`), not while he strafes (state 0x39) or is held
///   (0x6f), not once he has passed `[0xa]` (`0x139633` bit 1), and only till shown (its levels' bit 31);
/// * 0x9e4 (0x3b, find new coordinates) while Maktar is locked, once Ratchet has left `[0x2b]`: [`zone_help`] kind 1
///   in `[0xd]`;
/// * the nanotech (slot 6 unshown, the panel idle): by a cluster (0x326) out of its crate within 10, 0x9af (6) while
///   short of health, else within 1 0x9e7 (0x3e, unshown);
/// * 0xa3c (0x93, the missions on the map), queued once (`0x13962d` bit 2) in `[0x20]` with mission 3 done and
///   mission 1 not (`0x307008`: the missions' states, 2 read here as done).
///
/// Not ported: the stats some ask (`0x18c7bc` the map's use, `0x18c75c` the throws, `0x18c8dc`, `0x18c8e8`, `0x18c750`:
/// G-HERO-005, read as none — each of those hints shows once even to a player past it), the voice lines (`[0x14..
/// 0x1f]`, `[0x22..0x26]`: the dialogue player), the start's move to `[0x2d]` with the Tractor Beam and not
/// `0x139653` (the flag is not saved: it would move him on every load), `[2]`'s close of the panel (its flag is never
/// set), `0x139633` bit 2 (`[0xc]` with `0x18a040`) and the strafe stat it resets.
pub fn update_0c23(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::items::DYNAMO;
    const GRAVITY_BOOTS: usize = 0x13;
    const TRACTOR: usize = 0x2e;
    let zone = |w: &MobyWorld, k: usize| w.mobys[id].pv_i(4 * k);
    if w.mobys[id].state == 0 {
        let m = &mut w.mobys[id];
        m.update_dist = 0xff;
        m.state = 1;
        m.set_pv_i(0xb * 4, 0x14);
        m.set_pv_i(0x2c * 4, 0);
    }
    let have = |g: &crate::game::GameState, item: usize| g.items.get(item).is_some_and(|&b| b != 0);
    let inside = |ctx: &Ctx, z: i32| z != -1 && ctx.level.in_cuboid(z, ctx.hero.pos);
    let count = |g: &crate::game::GameState, slot: usize| g.help_counts.get(slot).copied().unwrap_or(-1);
    // `[8]`: shown with the Gravity Boots (and its `[0xc]` with it).
    let by_index = |w: &MobyWorld, i: i32| usize::try_from(i).ok().and_then(|i| w.mobys.iter().position(|m| m.index == i && m.state < 0x80));
    if let Some(t) = by_index(w, zone(w, 8)) {
        let child = by_index(w, w.mobys[t].pv_i(0xc));
        let shown = have(ctx.game, GRAVITY_BOOTS);
        for i in std::iter::once(t).chain(child) {
            let m = &mut w.mobys[i];
            if shown { (m.mode, m.drawn) = (m.mode & !0x43, 1) } else { (m.mode, m.drawn) = (m.mode | 0x43, 0) }
        }
    }
    // 0x9b5: the map, once a level.
    let level_bit = 1u32.checked_shl(ctx.game.level.max(0) as u32).unwrap_or(0);
    if ctx.game.help_levels[0xc] & level_bit == 0 { ctx.game.help(0x9b5, 0xc); }
    for (z, text, slot) in [(0, 0x9b6, 0xd), (1, 0x9b7, 0xe), (3, 0x9b8, 0xf), (5, 0x9ba, 0x11), (6, 0x9bb, 0x12)] {
        if count(ctx.game, slot) == 0 && inside(ctx, zone(w, z)) { ctx.game.help(text, slot as i32); }
    }
    // The Dynamo: `[4]` reached turns its hint off; else 180 ticks in `[0x10]`.
    if inside(ctx, zone(w, 4)) { ctx.game.help_counts[0x10] = -1; }
    if have(ctx.game, DYNAMO as usize) && inside(ctx, zone(w, 0x10)) && count(ctx.game, 0x10) == 0 {
        let g = &mut *ctx.game;
        let now = g.frame;
        let (stay, since) = (g.help_aux[0x10] as i32, g.help_last[0x10]);
        if since + stay < now - 2 {
            if since < now { g.help_last[0x10] = now; }
            g.help_aux[0x10] = 0;
        } else {
            g.help_aux[0x10] = (stay + 1) as i16;
            if 0xb3 < stay + 1 {
                g.help(0x9b9, 0x10);
                g.help_aux[0x10] = 0;
            }
        }
    }
    // The Tractor Beam's columns, and the cliff's top.
    if have(ctx.game, TRACTOR) && inside(ctx, zone(w, 0x11)) && 0xe10 < ctx.game.play_time - ctx.game.help_last[0x13] {
        ctx.game.help(0x9bc, 0x13);
    }
    if inside(ctx, zone(w, 0x28)) || inside(ctx, zone(w, 0x29)) {
        ctx.game.hint_flags[2] = 1;
        ctx.game.help_counts[0x13] = -1;
    }
    // Strafing.
    let state = ctx.hero.state;
    if inside(ctx, zone(w, 0xc)) {
        let mut t = w.mobys[id].pv_i(0xb * 4);
        let due = crate::moby::countdown(&mut t);
        w.mobys[id].set_pv_i(0xb * 4, if due { 0x14 } else { t });
        let g = &mut *ctx.game;
        if due && state != 0x6f && state != 0x39 && g.hint_flags[1] & 1 == 0 && g.help_levels[0x3a] & 0x8000_0000 == 0 {
            g.help(0x9e3, 0x3a);
        }
    }
    if inside(ctx, zone(w, 0xa)) { ctx.game.hint_flags[1] |= 1; }
    // New coordinates.
    if !inside(ctx, zone(w, 0x2b)) { w.mobys[id].set_pv_i(0x2c * 4, 1); }
    if ctx.game.planets.get(2).is_some_and(|&b| b == 0) && w.mobys[id].pv_i(0x2c * 4) != 0 {
        let z = zone(w, 0xd);
        zone_help(ctx, 0x9e4, 0x3b, 1, z, -1);
    }
    // The nanotech.
    if count(ctx.game, 6) == 0 && ctx.game.help_state == 0 && ctx.game.help_req.is_none() {
        let hero = ctx.hero.pos;
        let near = w.mobys.iter()
            .filter(|m| m.o_class == super::nanotech::CLASS && m.state < 0x80 && m.state != 1)
            .map(|m| crate::hero::physics::dist(m.pos, hero))
            .fold(f32::MAX, f32::min);
        if near < 10.0 {
            if ctx.hero.hp < ctx.game.max_health {
                ctx.game.help(0x9af, 6);
            } else if near < 1.0 && count(ctx.game, 0x3e) == 0 {
                ctx.game.help(0x9e7, 0x3e);
            }
        }
    }
    // The missions on the map.
    let done = |g: &crate::game::GameState, k: usize| g.missions.get(g.level.max(0) as usize * 0x10 + k).is_some_and(|&b| b & 0x80 != 0);
    if done(ctx.game, 3) && !done(ctx.game, 1) && ctx.game.hint_flags[0] & 2 == 0 && inside(ctx, zone(w, 0x20)) {
        ctx.game.hint_flags[0] |= 2;
        ctx.game.help_later(0xa3c, 0x93);
    }
}

/// 0x0af0 (L01 `0x3d56d0`, a camera volume; two on Oozla): while Ratchet is in its cuboid `+0x68`[4] and one of its
/// groups `[0..3]` has a member alive (`0x312728`; none given: always), a camera tweak holds (`0x2ccbd8`, priority
/// byte `+0x33`; its slot + 1 kept in `[5]`): the distance `[6]`, the pitch `[7]` and field of view `[0xb]` (degrees;
/// −1 none), the pivot and look heights `[8]` / `[9]`, `[0xa]` (or −1 with `+0x45`), the stick off `+0x30`, facing its
/// direction once / after the stick rests `+0x31` / `+0x32`, the firm springs `+0x46`, the yaw rate `[0x10]`. The
/// direction (every tick): to the cuboid `[0xd]`'s place from Ratchet, or (`+0x49`) along its first row. The first
/// time that cuboid's place is on screen (`0x2e5388`, `+0x47` set): `[0xa]` taken (`+0x45`), the facing off (`+0x44`),
/// the firm springs on (`+0x48`). Out, or the groups dead: released (`0x2ccc78`).
///
/// Not ported: its look at a focus moby (`[0xe]` ≠ −1: the script camera `0x42bd08` / `0x42ba48`; −1 on both of
/// Oozla's).
pub fn update_0af0(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const DEG: f32 = 0.017_453_294;
    if w.mobys[id].state == 0 {
        let m = &mut w.mobys[id];
        m.set_pv_b(0x47, 0);
        m.set_pv_i(0x14, 0);
        m.set_pv_i(0x3c, 0);
        m.update_dist = 0xff;
        m.state = 1;
        return;
    }
    let m = &w.mobys[id];
    let inside = ctx.level.in_cuboid(m.pv_i(0x10), ctx.hero.pos);
    let groups: Vec<i32> = (0..4).map(|k| m.pv_i(4 * k)).filter(|&g| g != -1).collect();
    let open = groups.is_empty() || groups.iter().any(|&g| super::props::group_alive(w, g) != 0);
    let held = usize::try_from(m.pv_i(0x14) - 1).ok();
    let target = m.pv_i(0x34);
    let dir = |w: &MobyWorld, ctx: &Ctx| -> Option<V3> {
        let c = ctx.level.cuboids.get(usize::try_from(target).ok()?)?;
        Some(if w.mobys[id].pv_b(0x49) == 0 { sub([c.matrix[3][0], c.matrix[3][1], c.matrix[3][2]], ctx.hero.pos) } else { [c.matrix[0][0], c.matrix[0][1], c.matrix[0][2]] })
    };
    let slot = match held {
        None => {
            if !inside || !open { return; }
            let Some(slot) = ctx.game.cam_tweaks.request(m.pv_b(0x33)) else { return };
            let f = |o: usize| m.pv_f(o);
            let t = &mut ctx.game.cam_tweaks.slots[slot];
            t.dist = f(0x18);
            t.pitch = if f(0x1c) == -1.0 { -1.0 } else { f(0x1c) * DEG };
            t.pivot_h = f(0x20);
            t.look_h = f(0x24);
            t.g14 = if m.pv_b(0x45) == 0 { f(0x28) } else { -1.0 };
            t.fov = if f(0x2c) == -1.0 { -1.0 } else { f(0x2c) * DEG };
            t.no_stick = m.pv_b(0x30) != 0;
            t.face_once = m.pv_b(0x31) != 0;
            t.face_rest = m.pv_b(0x32) != 0;
            t.firm = m.pv_b(0x46) != 0;
            if m.pv_i(0x40) != -1 { t.rate_deg = m.pv_i(0x40); }
            if let Some(d) = dir(w, ctx) { ctx.game.cam_tweaks.slots[slot].dir = d; }
            w.mobys[id].set_pv_i(0x14, slot as i32 + 1);
            slot
        }
        Some(slot) => {
            if !inside || !open {
                ctx.game.cam_tweaks.release(slot);
                w.mobys[id].set_pv_i(0x14, 0);
                return;
            }
            if let Some(d) = dir(w, ctx) { ctx.game.cam_tweaks.slots[slot].dir = d; }
            slot
        }
    };
    // The first sight of the target.
    let m = &w.mobys[id];
    if m.pv_b(0x47) == 0 {
        if let Some(c) = usize::try_from(target).ok().and_then(|t| ctx.level.cuboids.get(t)) {
            if super::space::in_view(ctx, [c.matrix[3][0], c.matrix[3][1], c.matrix[3][2]], 1.0) {
                let (g14, unface, firm) = (m.pv_b(0x45) != 0, m.pv_b(0x44) != 0, m.pv_b(0x48) != 0);
                let g = m.pv_f(0x28);
                let t = &mut ctx.game.cam_tweaks.slots[slot];
                if g14 { t.g14 = g; }
                if unface { t.face_once = false; t.face_rest = false; }
                if firm { t.firm = true; }
                w.mobys[id].set_pv_b(0x47, 1);
            }
        }
    }
    let fov = w.mobys[id].pv_f(0x2c);
    ctx.game.cam_tweaks.slots[slot].fov = fov * DEG;
}
