//! Aranos's small objects (L00 class updates of a few lines each; the classes have no names in any reference, so
//! they go by o_class).
//!
//! * 0x12f5 (`0x383b90`): deletes itself on its first update (a placeholder the level does not use).
//! * 0x0c8b (`0x3ec838`): the level's death height by where Ratchet is — 30 inside its cuboid (`+0x68`[0]), else 95
//!   (`0x1b1a68`).
//! * 0x0ac3 (`0x3d00a0`): waits for Ratchet within 6 across, then plays its sequence 1 (sound 0), then 2 once that
//!   wraps (sound 1); its colour word `+0x78` changes with each.
//! * 0x0ac5 / 0x0ac6 (`0x3d0888` / `0x3d0980`): when Ratchet enters the cuboid `+0x68`[0] (sound 0), slides 0.417 a
//!   tick backward / forward along its yaw for 100 ticks, then is deleted.

use crate::hero::physics::{add, atan2, dist2, scale, set_len, sub};
use crate::moby::{Ctx, MobyWorld};

/// The seq the moby's animation shows (`+0x43`), 0xff without one.
pub fn seq(w: &MobyWorld, id: usize, ctx: &Ctx) -> u8 { ctx.host.anim(&w.mobys[id]).map_or(0xff, |a| a.seq_b) }

/// `+0x60 & 2`: its sequence wrapped this tick.
pub fn wrapped(w: &MobyWorld, id: usize, ctx: &Ctx) -> bool { ctx.host.anim(&w.mobys[id]).is_some_and(|a| a.flags & 2 != 0) }

/// `0x31b5f0(m, seq, frame, blend)` unless the sequence already plays.
pub fn set_seq(w: &MobyWorld, id: usize, ctx: &mut Ctx, s: u8, frame: u8, blend: u8) {
    if seq(w, id, ctx) != s { ctx.host.set_anim(&w.mobys[id], s, frame, blend); }
}

/// 0x12f5.
pub fn update_12f5(w: &mut MobyWorld, id: usize, _ctx: &mut Ctx) { w.delete(id); }

/// 0x0c8b.
pub fn update_0c8b(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let v = w.mobys[id].pv_i(0);
    ctx.game.death_z = Some(if ctx.level.in_cuboid(v, ctx.hero.pos) { 30.0 } else { 95.0 });
}

/// 0x0ac3.
pub fn update_0ac3(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &w.mobys[id];
    if m.state == 0 && crate::hero::physics::dist2(m.pos, ctx.hero.pos) < 6.0 {
        w.mobys[id].state = 1;
        set_seq(w, id, ctx, 1, 0, 0);
        ctx.host.play_sound(&w.mobys[id], 0, 0);
        w.mobys[id].has_collision = false;
    }
    if w.mobys[id].state == 1 && wrapped(w, id, ctx) {
        w.mobys[id].state = 2;
        set_seq(w, id, ctx, 2, 0, 0);
        ctx.host.play_sound(&w.mobys[id], 1, 0);
    }
}

/// 0x0ac5 (backward) / 0x0ac6 (forward).
pub fn update_0ac5(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) { slide(w, id, ctx, std::f32::consts::PI) }
pub fn update_0ac6(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) { slide(w, id, ctx, 0.0) }

fn slide(w: &mut MobyWorld, id: usize, ctx: &mut Ctx, turn: f32) {
    let m = &w.mobys[id];
    if m.state == 0 && ctx.level.in_cuboid(m.pv_i(0), ctx.hero.pos) {
        let m = &mut w.mobys[id];
        m.state = 1;
        m.set_pv_i(4, 0);
        ctx.host.play_sound(&w.mobys[id], 0, 0);
    }
    if w.mobys[id].state == 1 {
        let m = &mut w.mobys[id];
        let (s, c) = (m.rot[2] + turn).sin_cos();
        m.pos[0] += c * 0.416_666_7;
        m.pos[1] += s * 0.416_666_7;
        let n = m.pv_i(4) + 1;
        m.set_pv_i(4, n);
        w.changed = true;
        if 100 < n { w.delete(id); }
    }
}

/// 0x0c4c (`0x3eb888`, the mountains passing below the ship): drawn up to 2800 with the view's distance raised to 3000
/// (`0x2e5df8`), they slide 1.667 a tick down y from 3000 to −3000 and start over, the scale growing in from the ends
/// (1 − (|y| − 2250) / 750, clamped 0..3) of the class's.
pub fn update_0c4c(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let base = w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.draw_dist = 0xaf0;
        m.update_dist = 0xff;
        m.state = 1;
        ctx.game.set_view_far(3000.0);
    }
    if m.state == 1 {
        m.pos[1] -= 1.666_666_7;
        let f = (1.0 - (750.0 - (3000.0 - m.pos[1].abs())) * 0.001_333_333_3).clamp(0.0, 3.0);
        m.scale = base * f;
        if m.pos[1] <= -3000.0 { m.pos[1] = 3000.0; }
    }
}

/// 0x0c63 (`0x3ec378`): a mission area — Ratchet in its cuboid (`+0x68`[4]) marks the mission (`+0xb0`) the area's;
/// the first time (`+0x68`[8] = 0, its bits clear) the sub-mission (`+0xb1`) is done: its bits set to the mission's
/// rank (`0x2e4450`, crate::game::GameState::mission_rank) and its rewards (the spawn's tables `0x1c5400` XP, `0x1c54c0` bolts: not
/// read yet, none) banked.
pub fn update_0c63(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &w.mobys[id];
    if !ctx.level.in_cuboid(m.pv_i(4), ctx.hero.pos) { return; }
    ctx.game.mission_area = m.mission;
    if m.pv_i(8) != 0 || ctx.game.mission(m.mission, m.sub_index) != 0 { return; }
    let (mission, sub) = (m.mission, m.sub_index);
    w.mobys[id].set_pv_i(8, 1);
    let rank = ctx.game.mission_rank(mission);
    ctx.game.set_mission(mission, sub, rank);
}

/// 0x0340 (`0x3a2030`, on 18 levels): the remote's range. Its alpha 0xff every tick; with Ratchet steering a remote
/// (state 0x1c) it finds the remote moby (class 0xac), counts `+0x68`[0x50] up while the remote is outside every
/// region of its list (records `{area −1 / path index, low, high, cuboid}` from `[0]`: below `low`, or under `high`
/// inside the path `0x1fda00[i]` (`0x31cf68`), or inside the cuboid, is in range: the count back to 0), draws the
/// static over the screen while counting (`0x3a1e28`: texture 0x1e in 32-pixel tiles at random offsets, fading in
/// over 90 ticks) and at 91 gives the remote up (`0x392728`). Not ported: that branch — the port has no state 0x1c
/// and no remote on Aranos (G-HERO-008); here the count stays 0.
pub fn update_0340(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    m.alpha = 0xff;
    if ctx.hero.state == 0x1c { return; }
    m.set_pv_i(0x140, 0);
}

/// 0x0c5c (`0x3ec140`): drifting smoke in bursts. It waits (`+0x68`[0]: 50..120 ticks), then for `+0x68`[1] ticks
/// (20 the first time, then 10..25) sends two grey drift particles a tick (crate::particles::drift: 0.1..3, 300
/// ticks, 0x40808080) 0.417 a tick toward its yaw − 90° (`0x2ef448` / `0x2ef460`: the VU0 cosine and sine), from its
/// position up to 0.5 up or down, each turning 1..4 either way.
pub fn update_0c5c(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.alpha = 0x80;
        m.state = 1;
        m.set_pv_i(4, 0x14);
        m.set_pv_i(0, 0);
    }
    if m.state == 1 {
        let mut t = m.pv_i(0);
        let out = crate::moby::countdown(&mut t);
        m.set_pv_i(0, t);
        if out {
            m.state = 2;
            let t = ctx.game.rng.rand_range(0x32, 0x78);
            w.mobys[id].set_pv_i(0, t);
        }
    }
    let m = &mut w.mobys[id];
    if m.state != 2 { return; }
    let mut t = m.pv_i(4);
    let out = crate::moby::countdown(&mut t);
    m.set_pv_i(4, t);
    if out {
        m.state = 1;
        let t = ctx.game.rng.rand_range(10, 0x19);
        w.mobys[id].set_pv_i(4, t);
        return;
    }
    let (pos, yaw) = (m.pos, m.rot[2] - f32::from_bits(0x3fc9_0fdc));
    let Some(sys) = ctx.parts.as_deref_mut() else { return };
    let g = &mut ctx.game.rng;
    let (s, c) = rc_formats::moby_light::vu0_sin_cos(yaw.to_bits());
    let k = f32::from_bits(0x3ed5_5556);
    let vel = [f32::from_bits(c) * k, f32::from_bits(s) * k, 0.0];
    for _ in 0..2 {
        let mut p = pos;
        p[2] += g.randf_signed(0.0, 0.5);
        let size = g.randf(0.1, 3.0);
        let spin = g.randf_signed(1.0, 4.0) as i32;
        crate::particles::drift(sys, g, size, p, vel, 300, spin as i16, 0x4080_8080);
    }
}

/// 0x0cda (`0x3ef708`): three glow puffs a tick (crate::particles::puff, moving 0.5 a tick down y): two blue ones
/// (630000, jitter 0.1, grown 1..0.9, 0xdf204080, turning up to 16 either way) and a white one (315000, jitter 0.05,
/// grown 1..0.97, 0xdfffffff, turning 16), all in the timed fade (phase 2 at 0xdf) with its timer the first's 25: the
/// first lives 25 ticks, the white one 35 at a random angle. The game's slip, kept: the second puff's life and byte 9
/// are written to the first's record, so the second keeps the spawner's 10 ticks.
pub fn update_0cda(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::particles::rec;
    let pos = w.mobys[id].pos;
    let Some(sys) = ctx.parts.as_deref_mut() else { return };
    let g = &mut ctx.game.rng;
    let mut spin = g.randi(0x10);
    if g.randi(2) != 0 { spin = -spin; }
    let vel = [0.0, -0.5, 0.0];
    let fade = |sys: &mut crate::particles::Particles, i: usize, first: Option<usize>| {
        let n = first.map_or(0, |a| sys.pool.recs[a][0xa]);
        let r = &mut sys.pool.recs[i];
        rec::set_u32(r, 0x24, 2);
        r[0x2a] = 0xdf;
        r[0x2b] = n;
    };
    let first = crate::particles::puff(sys, g, 0.1, 1.0, 0.9, 630_000.0, pos, spin, vel, 0xdf20_4080, 0);
    if let Some(a) = first {
        rec::set_i16(&mut sys.pool.recs[a], 0xa, 0x19);
        sys.pool.recs[a][9] = 4 + 0x70;
        fade(sys, a, first);
    }
    if let Some(b) = crate::particles::puff(sys, g, 0.1, 1.0, 0.9, 630_000.0, pos, spin, vel, 0xdf20_4080, 0) {
        if let Some(a) = first {
            rec::set_i16(&mut sys.pool.recs[a], 0xa, 0x19);
            sys.pool.recs[a][9] = 4 + 0x70;
        }
        fade(sys, b, first);
    }
    if let Some(c) = crate::particles::puff(sys, g, 0.05, 1.0, 0.97, 315_000.0, pos, 0x10, vel, 0xdfff_ffff, 0) {
        rec::set_i16(&mut sys.pool.recs[c], 0xa, 0x23);
        sys.pool.recs[c][9] = 4 + 0x70;
        sys.pool.recs[c][8] = g.randi(0xff) as u8;
        fade(sys, c, first);
    }
}

/// 0x0ac8 (`0x3d0e00`): rocks back and forth — its pitch springs to a random 5..15° (k 0.00087, d 0.00087, at most
/// 0.00436), a new aim after 60..120 ticks or once there; the sound by the direction.
pub fn update_0ac8(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    if w.mobys[id].state == 0 {
        let a = ctx.game.rng.randf(5.0, 15.0);
        let t = ctx.game.rng.rand_range(0x3c, 0x78);
        let m = &mut w.mobys[id];
        m.set_pv_f(8, a);
        m.set_pv_i(0xc, t);
        m.state = 1;
        let s = if m.rot[0] < a * 0.017_453_294 { 0 } else { 1 };
        ctx.host.play_sound(&w.mobys[id], s, 0);
    }
    let m = &mut w.mobys[id];
    if m.state == 1 {
        let t = m.pv_f(8) * 0.017_453_294;
        let (mut x, mut v) = (m.rot[0], m.pv_f(0));
        crate::hero::physics::spring(t, 0.000_872_664_6, 0.000_872_664_6, 0.004_363_323, &mut x, &mut v);
        m.rot[0] = x;
        m.set_pv_f(0, v);
        let n = m.pv_i(0xc) - 1;
        m.set_pv_i(0xc, n.max(0));
        if n <= 0 || m.rot[0] == t { m.state = 0; }
    }
}

/// 0x0d1e (`0x3fa808`, the searchlights): its glow word red (0x150000ff) at the start; the pitch turning 0.0524 a
/// tick, and two red glows a tick out of its lamp (crate::particles::glow: 243600, at (0, 0.538, −0.379) and (0,
/// 0.512, 0.377) × its scale over its class's, pulled 0.1, 2 ticks, faded unless facing the camera).
pub fn update_0d1e(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    if w.mobys[id].state == 0 {
        w.mobys[id].glow = 0x1500_00ff;
        w.mobys[id].set_state(1, -1);
    }
    if w.mobys[id].state != 1 { return; }
    let k = w.mobys[id].scale / w.class(w.mobys[id].o_class).map_or(1.0, |c| c.scale);
    let m = &mut w.mobys[id];
    m.rot[1] = crate::hero::physics::add_rot(m.rot[1], 0.052_359_88);
    let (pos, far) = (m.pos, m.draw_dist);
    let Some(sys) = ctx.parts.as_deref_mut() else { return };
    for o in [[0.0, 0.537_874_2, -0.378_557_2], [0.0, 0.512_307_2, 0.377_115_2]] {
        crate::particles::glow(sys, &mut ctx.game.rng, 243_600.0, 0.1, o.map(|x| x * k), id, pos, far, true, 0x1500_00ff, 2);
    }
}

/// 0x12f9 (`0x383bb0`): a barrier held by two objects (the moby indices `+0x68`[4] / [8]): once either is gone (state
/// 0xfe / 0xfd) it breaks (debris `0x327498`: not drawn; sound 0) and is deleted.
pub fn update_12f9(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    match w.mobys[id].state {
        0 => w.mobys[id].set_state(1, -1),
        1 => {
            let (a, b) = (w.mobys[id].pv_i(4), w.mobys[id].pv_i(8));
            if a < 1 || b < 1 { return; }
            let alive = |i: i32| w.mobys.get(i as usize).is_some_and(|m| m.state != 0xfe && m.state != 0xfd);
            if alive(a) && alive(b) { return; }
            w.mobys[id].set_state(2, -1);
        }
        2 => {
            ctx.host.play_sound(&w.mobys[id], 0, 0);
            w.delete(id);
        }
        _ => {}
    }
}

/// The breakables (0x12fa the lamps `0x383ce0`, 0x1143 `0x414368`): a hit with the flags 0x4010000 (the wrench and
/// blasts) while `+0x68`[0] = 0 breaks them (state 2: the lamp's pieces, crate::moby::shards::throw_all `0x32b580`, and
/// its burst, crate::particles::staged_burst `0x2ecfb0`; 0x1143's pieces, whose ranges its set-up computes, are not
/// ported),
/// then they are deleted. The lamp at its start sheds its lasting glow (crate::particles::glow: grey 0x32608080 at (0,
/// 0, −23) × its scale, its size 5.25e6 and its pull 15 × its scale, far 0x60).
pub fn update_breakable(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    match w.mobys[id].state {
        0 => {
            if w.mobys[id].o_class == 0x12fa {
                let m = &w.mobys[id];
                let (s, pos) = (m.scale, m.pos);
                if let Some(sys) = ctx.parts.as_deref_mut() { crate::particles::glow(sys, &mut ctx.game.rng, s * 5.25e6, s * 15.0, [0.0, 0.0, -23.0 * s], id, pos, 0x60, false, 0x3260_8080, -1); }
            }
            w.mobys[id].set_state(1, -1);
        }
        1 => {
            if let Some(h) = w.hit_message(id) {
                if h.tmpl.flags & 0x0401_0000 != 0 && w.mobys[id].pv_i(0) == 0 { w.mobys[id].set_state(2, -1); }
            }
            w.clear_hit(id);
        }
        2 => {
            // The lamp's pieces (`0x32b580`, `$gp − 0x3b0` / `− 0x3b8` / `− 0x3c0`: −4..4 across, −3..0 up, 90..360°/s,
            // gravity 10..20; every piece, its class sound 0).
            if w.mobys[id].o_class == 0x12fa {
                crate::moby::shards::throw_all(w, id, ctx, [-4.0, -4.0, -3.0, 0.0, 4.0, 4.0, 0.0, 0.0], (90.0, 360.0), (10.0, 20.0), 0xffff, 0, -1, 0, 0xffff);
                // Its burst (`0x2ecfb0`): 40 puffs about (0, 0, −23) in its frame, 2 × its scale out, sinking 5 a
                // second.
                let m = &w.mobys[id];
                let (rows, pos, sc) = (m.rows, m.pos, m.scale);
                if let Some(sys) = ctx.parts.as_deref_mut() {
                    crate::particles::staged_burst(sys, &mut ctx.game.rng, sc * 2.0, 0.2, 1.0, 5.0, 1.0, &rows, pos, sc, [0.0, 0.0, -23.0], [0.0, 0.0, -0.083_333_336], 0x28, 0);
                }
            }
            w.delete(id);
        }
        _ => {}
    }
}

/// 0x132d (`0x383eb8`): the sun's lens flare (14 rings, `0x3842f8` drawn when the sun `+0x68` is on screen and not
/// hidden): not drawn yet; only its state.
pub fn update_132d(w: &mut MobyWorld, id: usize, _ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.state = 1;
        m.update_dist = 0xff;
    }
}

/// `0x31c8e0(group, -1)`: the group's members not dead (state < 0x80).
pub fn group_alive(w: &MobyWorld, group: i32) -> usize {
    if group < 0 { return 0; }
    w.groups.get(group as usize).map_or(0, |g| g.iter().filter(|&&i| w.mobys.get(i as usize).is_some_and(|m| m.state < 0x80)).count())
}

/// 0x0919 (`0x3b9868`, a camera volume): while Ratchet is in its cuboid (`+0x68`[0]) and its group (`[0x40]`) has a
/// member alive, a camera tweak of priority 5 holds (`0x2d7468`) with the fields its pvars give (`0x3b9618`: `[4..0x1c]`
/// distance, pivot height, look height, pitch, field of view, `[0x1c]` / `[0x1e]` the springs and the stick, `[0x20..
/// 0x23]` the bytes, `[0x24]` / `[0x26]` the rest timer, `[0x30]` the direction; −1 / 0 leave the default).
pub fn update_0919(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &w.mobys[id];
    let inside = ctx.level.in_cuboid(m.pv_i(0), ctx.hero.pos);
    let group = m.pv_i(0x40);
    let active = m.pv_i(0x28) != 0;
    if inside && !active {
        if group_alive(w, group) == 0 { return; }
        let Some(slot) = ctx.game.cam_tweaks.request(5) else { return };
        let m = &w.mobys[id];
        let t = &mut ctx.game.cam_tweaks.slots[slot];
        let f = |o: usize| m.pv_f(o);
        if f(4) != -1.0 { t.dist = f(4); }
        if f(8) != -1.0 { t.pivot_h = f(8); }
        if f(0xc) != -1.0 { t.look_h = f(0xc); }
        if f(0x10) != -1.0 { t.pitch = f(0x10); }
        if f(0x14) != -1.0 { t.fov = f(0x14); }
        if f(0x18) != -1.0 { t.g14 = f(0x18); }
        if m.pv_s(0x1c) != -1 { t.firm = m.pv_b(0x1c) != 0; }
        if m.pv_s(0x1e) != -1 { t.no_stick = m.pv_s(0x1e) != 0; }
        if m.pv_b(0x20) != 0 { t.priority = m.pv_b(0x20); }
        if m.pv_b(0x22) != 0 { t.face_once = true; }
        if m.pv_b(0x23) != 0 { t.face_rest = true; }
        if m.pv_s(0x24) != -1 { t.rest_t = m.pv_s(0x24); }
        if m.pv_s(0x26) != -1 { t.rest_len = m.pv_s(0x26); }
        if f(0x30) != -1.0 { t.dir = [f(0x30), f(0x34), f(0x38)]; }
        let m = &mut w.mobys[id];
        m.set_pv_i(0x2c, slot as i32);
        m.set_pv_i(0x28, 1);
        return;
    }
    if !active { return; }
    if !inside || group_alive(w, group) == 0 {
        ctx.game.cam_tweaks.release(w.mobys[id].pv_i(0x2c) as usize);
        w.mobys[id].set_pv_i(0x28, 0);
    }
}

/// 0x0c8c (`0x3ec880`): rooms swapped by where Ratchet is — entering its cuboid (`+0x68`[0x10]) hides the members of
/// its four groups (`[0..0x10]`, those with more than one member alive: mode |= 0x43, hidden and still), leaving it
/// shows them again.
pub fn update_0c8c(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let vol = w.mobys[id].pv_i(0x10);
    if w.mobys[id].state == 0 && ctx.level.in_cuboid(vol, ctx.hero.pos) { w.mobys[id].state = 1; }
    let swap = |w: &mut MobyWorld, hide: bool| {
        for k in 0..4 {
            let g = w.mobys[id].pv_i(4 * k);
            if group_alive(w, g) < 2 { continue; }
            let members = w.groups[g as usize].clone();
            for i in members {
                let m = &mut w.mobys[i];
                m.drive = true;
                if hide { m.mode |= 0x43 } else { m.mode &= !0x43 }
            }
        }
        w.changed = true;
    };
    if w.mobys[id].state == 1 {
        swap(w, true);
        w.mobys[id].state = 2;
    }
    if w.mobys[id].state == 2 && !ctx.level.in_cuboid(vol, ctx.hero.pos) { w.mobys[id].state = 3; }
    if w.mobys[id].state == 3 {
        swap(w, false);
        w.mobys[id].state = 0;
    }
}

/// 0x0c22 (`0x3e8be8`, the tutorial's help): Ratchet in its cuboids (`+0x68`[0..8]) asks for the help texts —
/// [0] 0x9ab (slot 2), [1] 0x9ac / 0x9ad by the weapon (slots 3 / 4), [3] with its group [5] alive 0x9b0 / 0x9b2 /
/// 0x9b1 (7 / 9 / 8), [2] 0x9ae (5), [4] 0x9b3 (10), each until its slot counts a dismissal (the player stats that
/// also stop some, `0x18c7b0` / `0x18c828` / `0x18c840`, are not kept: 0); near a crate stack
/// (class 0x326 within 10, not broken) 0x9af (6) with health missing, 0x9e7 (0x3e) right at it. In [6] or [7] the
/// items are kept away (`0x18c310`).
pub fn update_0c22(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &w.mobys[id];
    if m.state == 0 {
        let m = &mut w.mobys[id];
        m.state = 1;
        m.update_dist = 0xff;
        return;
    }
    let p = ctx.hero.pos;
    let g = &mut *ctx.game;
    let lv = ctx.level;
    let v = |k: usize| m.pv_i(4 * k);
    if g.help_count(6) == 0 && g.help_req.is_none() && g.help_state == 0 {
        for o in w.mobys.iter().filter(|o| o.o_class == 0x326 && o.state < 0x80) {
            let d = crate::hero::physics::dist(o.pos, p);
            if 10.0 <= d || o.state == 1 { continue; }
            if ctx.hero.hp < g.max_health {
                g.help(0x9af, 6);
            } else if d < 1.0 && g.help_count(0x3e) == 0 {
                g.help(0x9e7, 0x3e);
            }
        }
    }
    if lv.in_cuboid(v(0), p) && g.help_count(2) == 0 { g.help(0x9ab, 2); }
    if lv.in_cuboid(v(1), p) && g.help_count(3) == 0 && g.help_count(4) == 0 { g.help(0x9ac, 3); }
    if lv.in_cuboid(v(3), p) && g.help_count(7) == 0 && g.help_count(8) == 0 && g.help_count(9) == 0 && group_alive(w, v(5)) != 0 {
        // 0x9b0 (7) with the item 0x2a out, 0x9b1 (8) once the stat `0x18c840` counts: neither is kept here.
        g.help(0x9b2, 9);
    }
    if lv.in_cuboid(v(2), p) && g.help_count(5) == 0 { g.help(0x9ae, 5); }
    if lv.in_cuboid(v(4), p) && g.help_count(10) == 0 { g.help(0x9b3, 10); }
    g.no_item_area = lv.in_cuboid(v(6), p) || lv.in_cuboid(v(7), p);
}

/// 0x0ac0 (`0x3ce5b0`): raised 1.5 and its place kept (`+0x210`), it waits out `+0x208` ticks, then moves 1/12 a
/// tick along its yaw, back to the kept place every 0x208 ticks. With Ratchet in the cuboid `+0x220` it draws a ring
/// of 9 points 3 out (`0x3ceaa8`, the effects pass); in the cuboid `+0x20c` and touching the ground under it
/// (`0x2df8d8(0.5, Ratchet + 0.75 up, 2, Ratchet)`) it keeps the level's looped sound 0x18 past the split playing on
/// Ratchet (`0x3607e8(0x18, 4, Ratchet)` at `0x3ce83c`, its slot `+0x224`, while `0x3602a8` finds it gone) and throws
/// sparks; else the slot is stopped and −1. Not ported: the ring, the sparks (`0x33a6a0`) and their random draws, the
/// slot's owner test (the port's `sound_playing` tests the slot only, so the slot starts at −1 here).
pub fn update_0ac0(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.pos[2] += 1.5;
        m.set_pv_i(0x200, 0);
        m.set_pv_v(0x210, m.pos);
        m.set_pv_i(0x204, 0);
        // No slot yet: the port's stand-in for the game's owner test on `+0x224`'s first use.
        m.set_pv_i(0x224, -1);
        m.state = 1;
    }
    if m.state == 1 {
        let mut t = m.pv_i(0x208);
        if crate::moby::countdown(&mut t) { m.state = 2; }
        m.set_pv_i(0x208, t);
    }
    if m.state == 2 {
        let (s, c) = m.rot[2].sin_cos();
        m.pos[0] += c * 0.083_333_336;
        m.pos[1] += s * 0.083_333_336;
        let n = m.pv_i(0x204) + 1;
        m.set_pv_i(0x204, n);
        if 0x207 < n {
            m.set_pv_i(0x204, 0);
            m.pos = m.pv_v(0x210);
        }
        w.changed = true;
    }
    // Ratchet on the ground in the cuboid `+0x20c`: its looped sound on him.
    let hp = ctx.hero.pos;
    let touching = ctx.level.in_cuboid(w.mobys[id].pv_i(0x20c), hp)
        && ctx.coll.and_then(|c| crate::collision::coll_sphere_m(c, ctx.scene, [hp[0], hp[1], hp[2] + 0.75], 0.5, crate::collision::QueryFlags(2), ctx.hero_moby)).is_some();
    let slot = w.mobys[id].pv_i(0x224);
    if touching {
        if let Some(h) = ctx.hero_moby.filter(|_| !ctx.host.sound_playing(slot)) {
            let k = ctx.host.play_level_sound_after(w.mobys.get(h), 0x18, 4);
            w.mobys[id].set_pv_i(0x224, k);
        }
        return;
    }
    if slot != -1 && ctx.host.sound_playing(slot) { ctx.host.stop_sound(slot); }
    w.mobys[id].set_pv_i(0x224, -1);
}

/// `0x327898(m, o_class, update_dist)`: a moby of `o_class` in `m`'s place — its position and angles, its scale by
/// `m`'s share of its class's, drawn (`+0x31` = 1, draw distance 0xff), the mode cleared, rebuilt (`0x313dc0`).
pub fn spawn_in_place(w: &mut MobyWorld, src: usize, o_class: i16, update_dist: u8, host: &dyn crate::moby::MobyHost) -> usize {
    let base = w.class(w.mobys[src].o_class).map_or(1.0, |c| c.scale);
    let (pos, rot, s) = (w.mobys[src].pos, w.mobys[src].rot, w.mobys[src].scale);
    let id = w.create(o_class);
    let m = &mut w.mobys[id];
    m.draw_dist = 0xff;
    m.drawn = 1;
    if base != 0.0 { m.scale *= s / base; }
    m.pos = pos;
    m.rot = rot;
    m.update_dist = update_dist;
    m.mode = 0;
    w.rebuild(id, host);
    w.changed = true;
    id
}

/// The wrecks (`0x3d0f50`: 0x0ac9, 0x0c0a..0x0c0d, 0x0e01 / 0x0e02): a hit with the flags 0x10000 while `+0x68`[0x80]
/// = 0 breaks them — 14 debris chunks ([`wreck_chunks`]; 5 while the frame load is high), the sound 0xc0a, then
/// 0x0c0a..0x0c0d leave the wreck 0x0c10..0x0c13 in their place and are hidden without collision and deleted after 300
/// ticks, over which the chunks drift aside; 0x0ac9 (turned 45° at the start) and the 0x0e0x stay as they are (`+0x7c`
/// = 0x8001).
pub fn update_wreck(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let class = w.mobys[id].o_class;
    let keep = matches!(class, 0x0ac9 | 0x0e01 | 0x0e02);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            for k in 0..0x10 { m.set_pv_i(4 * k, 0); }
            if class == 0x0ac9 { m.rot[1] += std::f32::consts::FRAC_PI_4; }
            m.set_state(1, -1);
            w.changed = true;
        }
        1 => {
            if w.hit_message(id).is_some_and(|h| h.tmpl.flags & 0x10000 != 0) && w.mobys[id].pv_i(0x80) == 0 {
                w.mobys[id].set_state(2, -1);
            }
            w.clear_hit(id);
        }
        2 => {
            wreck_chunks(w, id, ctx);
            // The sound 0xc0a (`0x360698`, by its id, not the class's: the sound pass).
            let wreck = match class { 0x0c0a => Some(0x0c10), 0x0c0b => Some(0x0c11), 0x0c0c => Some(0x0c12), 0x0c0d => Some(0x0c13), _ => None };
            if let Some(c) = wreck { spawn_in_place(w, id, c, 0, &*ctx.host); }
            w.mobys[id].set_state(3, -1);
        }
        3 => {
            let m = &mut w.mobys[id];
            if m.first() {
                if !keep {
                    m.drawn = 0;
                    m.mode |= 1;
                    m.has_collision = false;
                }
                m.set_pv_i(0x84, 300);
            }
            let mut t = m.pv_i(0x84);
            let done = crate::moby::countdown(&mut t);
            m.set_pv_i(0x84, t);
            if done {
                if !keep { w.delete(id); }
                return;
            }
            // Its chunks drift aside (their velocity's y less the rate `+0x40..`).
            for k in 0..0x10 {
                let (slot, rate) = (w.mobys[id].pv_i(4 * k), w.mobys[id].pv_f(0x40 + 4 * k));
                let Some(c) = usize::try_from(slot - 1).ok().filter(|&c| w.mobys.get(c).is_some_and(|x| x.o_class == crate::moby::shards::CHUNK && x.state < 0x80)) else { continue };
                let x = &mut w.mobys[c];
                x.set_pv_f(4, x.pv_f(4) - rate);
            }
        }
        _ => {}
    }
}

/// The wreck's chunks (`0x3d0f50` state 2): each at a point of the wreck's collision (`0x31e100(1000, m, 1, …)`) plus
/// `rand_vec(0.85, 1.95)`, moving `randf(−6, 6)` across and `randf(0, 5)` up a second; one in four a pointed piece
/// (mode 2) `randf(2, 4)` forward with gravity 15..20, the rest balls (mode 1) `randf(−8, −4)` with gravity 5..10
/// that drift aside at `randf(20, 40)`/3600 a tick; piece `randi(4)` of 0x43e at the wreck's angles, spinning 180°/s,
/// `randf(0.75, 5)` of the class's scale, tinted (0x20, 0x60, 0x80), its glint update (crate::moby::shards::update_chunk).
fn wreck_chunks(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::moby::shards;
    let class_scale = w.class(shards::CHUNK).map_or(1.0, |c| c.scale);
    for k in 0..14 {
        let off = ctx.game.rng.rand_vec(0.85, 1.95);
        let at = shards::random_points(w, id, ctx, 1000.0, 1, 0xffff).first().copied().unwrap_or(w.mobys[id].pos);
        let pos = [off[0] + at[0], off[1] + at[1], off[2] + at[2]];
        let rng = &mut ctx.game.rng;
        let vz = rng.randf(0.0, 5.0) / 60.0;
        let vy = rng.randf(-6.0, 6.0) / 60.0;
        let pointed = rng.randi(4) == 0;
        let (rate, vx, g) = if pointed {
            let vx = rng.randf(2.0, 4.0) / 60.0;
            (0.0, vx, (15.0, 20.0))
        } else {
            let rate = rng.randf(20.0, 40.0) * 0.000_277_777_78;
            (rate, rng.randf(-8.0, -4.0) / 60.0, (5.0, 10.0))
        };
        let gravity = rng.randf(g.0, g.1);
        let piece = rng.randi(4) as u8;
        let rot = w.mobys[id].rot;
        let vel = [vx, vy, vz];
        let c = if pointed {
            shards::spawn_shard(w, ctx, shards::CHUNK, Some(id), pos, rot, None, 180.0, gravity, piece, vel, 0xff)
        } else {
            shards::spawn_ball(w, ctx, shards::CHUNK, Some(id), pos, rot, 180.0, gravity, piece, vel, 0xff)
        };
        w.mobys[id].set_pv_f(0x40 + 4 * k, rate);
        w.mobys[id].set_pv_i(4 * k, c.map_or(0, |c| c as i32 + 1));
        let Some(c) = c else { continue };
        let s = ctx.game.rng.randf(0.75, 5.0);
        let x = &mut w.mobys[c];
        x.update = Some(shards::update_chunk);
        // The class has an update in the game (`0x41af90`, not ported), so its init never sets mode 2.
        x.mode &= !crate::moby::mode::NO_UPDATE;
        x.scale = class_scale * s;
        x.ambient = [0x20, 0x60, 0x80];
        x.alpha = 0x80;
        x.set_pv_i(0x50, 0x0180_6020);
    }
}

/// 0x0f13 (`0x40eb48`, a scene's props): at the start, once its uid is dead or counted, the mobys `+0x68`[0x40] /
/// [0x44] go; then, outside a scene (`0x1a8f00` ≠ 2), the moby [0x20] is a target with its class's collision. In the
/// level's scene 1 (record, `0x1bca70`): at its first tick the moby [0x20] hidden, [0x40] / [0x44] gone, its uid
/// counted, two spinning parts made on the scene's actor 2 ([0x24] / [0x28], `0x3dbed0`); held until tick 0x7b8,
/// then turning 25° a tick ([0x2c]); at tick 0xdf the mobys [0] / [4] woken (state 1, their sound 0). In scene 2: at
/// its first tick [0x10] and [0x14..0x1c] hidden, parts on the actors 2 and 3 ([0x24], [0x30]), turning 15° a tick
/// to tick 0x30c, then 5°. Outside a scene the parts go.
pub fn update_0f13(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use super::enemies::{delete_parts, has_parts, make_parts, spin_parts};
    let m = &mut w.mobys[id];
    if m.state == 0 {
        for k in [0x24, 0x28, 0x30, 0x34] { m.set_pv_i(k, 0); }
        m.update_dist = 0xff;
        m.state = 1;
        let uid = m.uid;
        let dead = ctx.game.uid_dead.get(uid.max(0) as usize).copied().unwrap_or(0) != 0;
        if !dead && ctx.game.uid_count(uid) == 0 { return; }
        for k in [0x44, 0x40] {
            let i = w.mobys[id].pv_i(k);
            if i != -1 && (i as usize) < w.mobys.len() { w.delete(i as usize); }
        }
        return;
    }
    if m.state != 1 { return; }
    let in_scene = ctx.game.scenes.mode == crate::scene::SCENE;
    let t = m.pv_i(0x20);
    if !in_scene && t != -1 && (t as usize) < w.mobys.len() {
        let coll = w.class(w.mobys[t as usize].o_class).is_some_and(|c| c.has_collision);
        let o = &mut w.mobys[t as usize];
        o.mode = (o.mode & 0xffbe) | crate::moby::mode::TARGET;
        o.has_collision = coll;
        w.changed = true;
    }
    let hide = |w: &mut MobyWorld, i: i32| {
        if let Some(o) = usize::try_from(i).ok().and_then(|i| w.mobys.get_mut(i)) {
            o.has_collision = false;
            o.mode = (o.mode & 0xefff) | 0x41;
        }
    };
    let player = ctx.game.scenes.player.as_ref().filter(|_| in_scene);
    let record = player.map_or(-1, |p| rc_formats::disc::scene::record_of(p.id));
    let tick = player.map_or(0, |p| p.tick);
    let actor = |k: usize| player.and_then(|p| p.actors.get(k)).map(|a| a.0).filter(|&a| a < w.mobys.len());
    let (a2, a3) = (actor(2), actor(3));
    if record == 1 {
        if tick == 0 {
            hide(w, w.mobys[id].pv_i(0x20));
            for k in [0x44, 0x40] {
                let i = w.mobys[id].pv_i(k);
                if i != -1 && (i as usize) < w.mobys.len() { w.delete(i as usize); }
            }
            let uid = w.mobys[id].uid;
            ctx.game.count_uid(uid);
            if let Some(a) = a2 { make_parts(w, a, id, 0x24, ctx); }
        } else if let Some(a) = a2 {
            let mut angle = w.mobys[id].pv_f(0x2c);
            if 0x7b8 <= tick {
                angle = crate::hero::physics::add_rot(angle, 0.436_332_3);
                w.mobys[id].set_pv_f(0x2c, angle);
            }
            spin_parts(w, a, id, 0x24, ctx, angle);
        }
        if tick == 0xdf {
            for k in [0, 4] {
                let i = w.mobys[id].pv_i(k);
                if let Some(o) = usize::try_from(i).ok().filter(|&i| i < w.mobys.len()) {
                    if w.mobys[o].state < 0xfd {
                        ctx.host.play_sound(&w.mobys[o], 0, 0);
                        w.mobys[o].state = 1;
                    }
                }
            }
        }
    } else if !in_scene {
        for at in [0x24, 0x30] {
            if has_parts(w, id, at) { delete_parts(w, id, at); }
        }
    }
    if record == 2 {
        if tick == 0 {
            for k in [0x10, 0x14, 0x18, 0x1c] { hide(w, w.mobys[id].pv_i(k)); }
            if let Some(a) = a2 { make_parts(w, a, id, 0x24, ctx); }
            if let Some(a) = a3 { make_parts(w, a, id, 0x30, ctx); }
        } else {
            let step = if tick < 0x30c { 0.261_799_4 } else { 0.087_266_47 };
            for (a, at, o) in [(a2, 0x24, 0x2c), (a3, 0x30, 0x38)] {
                let angle = crate::hero::physics::add_rot(w.mobys[id].pv_f(o), step);
                w.mobys[id].set_pv_f(o, angle);
                if let Some(a) = a { spin_parts(w, a, id, at, ctx, angle); }
            }
        }
    }
}

/// 0x1330 (`0x3846d0`, the level's arrival): at the start Ratchet is put at the cuboid `+0x68`[1] (`0x2b9e68`: its
/// place and angles, the idle; not on a restart from a checkpoint, the port's restart keeps the checkpoint's place),
/// Ratchet's ship (0x0d54, [6]) made at the start of the path [5] facing its second point, with its parts
/// (`0x360d28`). On a first visit (the scene 0x21 not seen; Ratchet alive, not in the ship, in play, in the cuboid
/// [0] when set) the scene 0x21 plays (state 1); after it Ratchet is put at [1] again, the parts made again, the
/// fly-by camera [2] armed and the screen black (1.5): the ship flies the path [5] at [7] a second (the next point
/// within 0.75), its parts on it (`0x384d28`), until after 10 ticks the fly-by is over (`0x42a508`): the ship hidden,
/// Ratchet walked 2 out of [1] along its yaw (state 4); once he is not walking, state 5. Else state 4 at once. In
/// the states 4 and 5 the parts are hidden. State 2's first tick plays the level's sound 0x17 past the split
/// (`0x3607e8(0x17, 0, 0)` at `0x384984`, the fly-by's tune). Into state 5 the save is forced (`0x30d658(1, −1)`,
/// crate::game::GameState::save_forced). Not ported: the item 0x18 (`0x2f51a0`), the ship's engine glow and draw
/// callback. The placed view [4] is reset (`0x42b9f0`) at the
/// fly-by's end and on state 4's first tick.
pub fn update_1330(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let ship = |w: &MobyWorld| ai_link(w, id, 0x18);
    let state = w.mobys[id].state;
    match state {
        0 => {
            let m = &mut w.mobys[id];
            m.set_pv_i(0x20, 0);
            let at = m.pv_i(4);
            if ctx.game.checkpoint.is_none() {
                if let Some((p, r)) = ctx.level.cuboid_place(at) {
                    ctx.hero.teleport(p, r);
                    ctx.hero.request_state(0, true);
                }
            }
            // The ship made on it (`0x32a748`, its angles and light), at the path's start, facing its second point
            // from here.
            let path = usize::try_from(w.mobys[id].pv_i(0x14)).ok().and_then(|p| ctx.level.paths.get(p)).cloned().unwrap_or_default();
            let pos = w.mobys[id].pos;
            let s = w.create(SHIP);
            w.adopt(s, Some(id), &*ctx.host);
            let sm = &mut w.mobys[s];
            sm.pos = path.first().map_or(pos, |q| [q[0], q[1], q[2]]);
            if let Some(q) = path.get(1) { sm.rot[2] = atan2(q[0] - pos[0], q[1] - pos[1]); }
            sm.draw_dist = 0x28f;
            w.rebuild(s, &*ctx.host);
            crate::moby::ai::set_link(&mut w.mobys[id], 0x18, Some(s));
            ship_parts(w, s, ctx);
            let m = &mut w.mobys[id];
            m.update_dist = 0xff;
            let g = &*ctx.game;
            let first = !g.scenes_seen.get(0x21).copied().unwrap_or(true);
            let inside = m.pv_i(0) == -1 || ctx.level.in_cuboid(m.pv_i(0), ctx.hero.pos);
            if first && ctx.hero.state != 0x1c && 0 < ctx.hero.hp && g.scenes.mode == crate::scene::PLAY && inside {
                let g = &mut *ctx.game;
                g.scenes.queue.push(0x21);
                g.scenes.start_queue(ctx.hero.hp);
                // `0x371b60`: in the level's first frames straight in.
                if g.frame < 5 { g.scenes.zoom = 1.2; }
                w.mobys[id].set_state(1, -1);
            } else {
                w.mobys[id].set_state(4, -1);
            }
        }
        1 => {
            if !ctx.game.scenes.in_scene() {
                let m = &w.mobys[id];
                if let Some((p, r)) = ctx.level.cuboid_place(m.pv_i(4)) { ctx.hero.teleport(p, r); }
                if let Some(s) = ship(w) { ship_parts(w, s, ctx); }
                let cam = w.mobys[id].pv_i(8);
                ctx.game.cameras.arm(cam);
                // The occlusion off for the fly-by (`0x1b19d0` = 0; state 2's first tick again).
                ctx.game.occlusion = 0;
                ctx.game.scenes.fade = 1.5;
                w.mobys[id].set_state(2, -1);
            }
        }
        2 => {
            // `0x32a7c8`: the first tick, the level's sound 0x17 past the split.
            if w.mobys[id].first() { ctx.host.play_level_sound_after(None, 0x17, 0); }
            let m = &mut w.mobys[id];
            m.state_ticks = m.state_ticks.wrapping_add(1);
            if 10 < m.state_ticks && ctx.game.cameras.flyby_over(ctx.game.scenes.fade) {
                if let Some(s) = ship(w) {
                    let sm = &mut w.mobys[s];
                    sm.mode = (sm.mode | 0x41) & !crate::moby::mode::TARGET;
                    sm.has_collision = false;
                }
                let at = w.mobys[id].pv_i(4);
                if let Some((p, r)) = ctx.level.cuboid_place(at) {
                    let yaw = r[2];
                    let to = [p[0] + yaw.cos() * 2.0, p[1] + yaw.sin() * 2.0, p[2]];
                    ctx.hero.script_walk_to(yaw, to, true);
                }
                // The occlusion's grid on again (`0x1b19d0` = 2; off since the scene).
                ctx.game.occlusion = 2;
                ctx.game.cameras.reset_placed(w.mobys[id].pv_i(0x10));
                w.mobys[id].set_state(4, -1);
            }
            // The ship along the path.
            if let Some(s) = ship(w) {
                let path = usize::try_from(w.mobys[id].pv_i(0x14)).ok().and_then(|p| ctx.level.paths.get(p)).cloned().unwrap_or_default();
                if !path.is_empty() {
                    let m = &w.mobys[id];
                    let mut k = m.pv_i(0x20).max(0) as usize;
                    let speed = m.pv_f(0x1c) * 0.016_666_668;
                    let q = |k: usize| { let q = path[k.min(path.len() - 1)]; [q[0], q[1], q[2]] };
                    if dist2(w.mobys[s].pos, q(k)) < 0.75 { k += 1; }
                    k = k.min(path.len() - 1);
                    w.mobys[id].set_pv_i(0x20, k as i32);
                    let sm = &mut w.mobys[s];
                    sm.pos = add(sm.pos, set_len(sub(q(k), sm.pos), speed));
                }
            }
        }
        4 => {
            if w.mobys[id].first() {
                ctx.game.occlusion = 2;
                ctx.game.cameras.reset_placed(w.mobys[id].pv_i(0x10));
            }
            if !(0x62..=0x64).contains(&ctx.hero.state) {
                // `0x30d658(1, −1)`: the save forced (crate::game::GameState::save_forced).
                ctx.game.save_forced(-1);
                w.mobys[id].set_state(5, -1);
            }
        }
        _ => {}
    }
    let state = w.mobys[id].state;
    if state == 4 || state == 5 {
        for &p in &ctx.game.ship_parts {
            if let Some(pm) = w.mobys.get_mut(p) {
                pm.mode = (pm.mode | 0x41) & !crate::moby::mode::TARGET;
                pm.has_collision = false;
            }
        }
    } else if let Some(s) = ship(w) {
        let path = usize::try_from(w.mobys[id].pv_i(0x14)).ok().and_then(|p| ctx.level.paths.get(p)).cloned().unwrap_or_default();
        place_ship_parts(w, s, ctx);
        if let Some(q) = path.get(1) {
            let sm = &mut w.mobys[s];
            sm.rot[2] = atan2(q[0] - sm.pos[0], q[1] - sm.pos[1]);
        }
        w.rebuild(s, &*ctx.host);
        w.changed = true;
    }
}

/// The arrival's ship.
const SHIP: i16 = 0x0d54;

/// `0x360d28` with no upgrades (`0x1a7af8` = 0): the ship's parts by the tables `0x1a8f78..` (the second of each pair
/// mirrored), out of the moby loop with their own rows, drawn far.
const SHIP_PARTS: [(i16, bool); 9] = [(0x10d4, false), (0x10d4, true), (0x10d7, false), (0x10da, false), (0x10da, true), (0x10de, false), (0x10de, true), (0x10e5, false), (0x10e5, true)];

fn ai_link(w: &MobyWorld, id: usize, off: usize) -> Option<usize> {
    crate::moby::ai::link(&w.mobys[id], off).filter(|&s| w.mobys.get(s).is_some_and(|m| m.state < 0x80))
}

/// `0x360d28(ship)`: the old parts deleted (`0x360cd0`), the new ones made (their callers place them).
pub(crate) fn ship_parts(w: &mut MobyWorld, ship: usize, ctx: &mut Ctx) {
    for p in std::mem::take(&mut ctx.game.ship_parts) {
        if w.mobys.get(p).is_some_and(|m| m.state < 0x80) { w.delete(p); }
    }
    for (class, mirror) in SHIP_PARTS {
        if w.class(class).is_none() { continue; }
        let p = w.create(class);
        let pm = &mut w.mobys[p];
        pm.mode |= crate::moby::mode::NO_UPDATE | crate::moby::mode::NO_MATRIX | crate::moby::mode::KEEP_ROWS;
        if mirror { pm.mode |= crate::moby::mode::MIRROR; }
        (pm.draw_dist, pm.drawn, pm.update_dist) = (0x1ff, 1, 0xff);
        // Their shine distance (`+0x63`) 8.
        if pm.shine != 0 { pm.shine = 8; }
        ctx.game.ship_parts.push(p);
    }
    w.mobys[ship].mode |= 0x20;
}

/// The rows of the ship's joint list `j` (unit length), else its own.
fn ship_rows(w: &MobyWorld, ship: usize, ctx: &Ctx, j: usize) -> [crate::hero::physics::V3; 3] {
    let (rows, _) = ctx.host.joint_matrix(&w.mobys[ship], j).unwrap_or((w.mobys[ship].rows, w.mobys[ship].pos));
    rows.map(|r| set_len(r, 1.0))
}

/// A part at `pos` with `rows` (the mirrored ones' second row turned).
fn put_part(w: &mut MobyWorld, p: usize, pos: crate::hero::physics::V3, rows: [crate::hero::physics::V3; 3]) {
    let pm = &mut w.mobys[p];
    pm.pos = pos;
    pm.rows = rows;
    if pm.mode & crate::moby::mode::MIRROR != 0 { pm.rows[1] = scale(pm.rows[1], -1.0); }
}

/// `p + rows·o`.
fn through(p: crate::hero::physics::V3, rows: &[crate::hero::physics::V3; 3], o: [f32; 3]) -> crate::hero::physics::V3 {
    add(p, add(add(scale(rows[0], o[0]), scale(rows[1], o[1])), scale(rows[2], o[2])))
}

/// `0x384d28(ship)` (the arrival's own ship, class 0x1330's): each part shown, at the ship with the rows of its joint
/// list 0; in a scene at its joint 1 less (4.192, 0, 1.355) through them; with the ship's collision in play.
pub(crate) fn place_ship_parts(w: &mut MobyWorld, ship: usize, ctx: &mut Ctx) {
    let rows = ship_rows(w, ship, ctx, 0);
    let mut pos = w.mobys[ship].pos;
    let in_scene = ctx.game.scenes.mode == crate::scene::SCENE;
    if in_scene {
        if let Some(j) = ctx.host.joint(&w.mobys[ship], 1) { pos = through(j, &rows, [-4.192_877, 0.0, -1.355]); }
    }
    let ship_coll = w.mobys[ship].has_collision;
    for p in ctx.game.ship_parts.clone() {
        let Some(class) = w.mobys.get(p).map(|m| m.o_class) else { continue };
        let coll = !in_scene && ship_coll && w.class(class).is_some_and(|c| c.has_collision);
        let pm = &mut w.mobys[p];
        pm.mode = (pm.mode & 0xffbe) | crate::moby::mode::TARGET;
        pm.has_collision = coll;
        put_part(w, p, pos, rows);
        w.rebuild(p, &*ctx.host);
    }
}

/// `0x361050`'s parts, on the parked ship and on every scene's ship actor (`0x2fd818`, the take-off and landing
/// `0x364260`, the flight `0x363360`): made when there are none (`0x360d28`); each at the ship with the rows of its
/// joint list 1, the hull (list 0 is the canopy, which opens: `0x367b68` draws the glass on it); in a scene on level 5
/// at its joint 1 moved by (−0.3372, −0.5364, −1.7949) through them. Hidden with the ship (mode bit 0: `| 0x41`, no
/// collision), else shown (`& 0xffbe`) with the class's collision, none outside play.
pub fn ride_ship_parts(w: &mut MobyWorld, ship: usize, ctx: &mut Ctx) {
    if ctx.game.ship_parts.is_empty() { ship_parts(w, ship, ctx); }
    let rows = ship_rows(w, ship, ctx, 1);
    let mut pos = w.mobys[ship].pos;
    let in_scene = ctx.game.scenes.mode == crate::scene::SCENE;
    if in_scene && ctx.game.level == 5 {
        if let Some(j) = ctx.host.joint(&w.mobys[ship], 1) { pos = through(j, &rows, [-0.337_2, -0.536_4, -1.794_89]); }
    }
    let hidden = w.mobys[ship].mode & 1 != 0;
    let play = ctx.game.scenes.mode == crate::scene::PLAY;
    for p in ctx.game.ship_parts.clone() {
        let Some(class) = w.mobys.get(p).map(|m| m.o_class) else { continue };
        let coll = !hidden && play && w.class(class).is_some_and(|c| c.has_collision);
        let pm = &mut w.mobys[p];
        pm.mode = if hidden { pm.mode | 0x41 } else { pm.mode & 0xffbe };
        pm.has_collision = coll;
        let (old, old_yaw) = (pm.pos, pm.rot[2]);
        put_part(w, p, pos, rows);
        // Its angles from its rows (`0x320000`) and, in play, Ratchet carried by its move (its platform block
        // `+0x20`, `0x322668`): the ship rocks under him (crate::travel).
        let pm = &mut w.mobys[p];
        pm.rot = crate::moby::attach::angles_of(&pm.rows);
        let (new, yaw) = (pm.pos, pm.rot[2]);
        w.rebuild(p, &*ctx.host);
        if play && !hidden { crate::moby::carry_hero(ctx, p, old, old_yaw, new, yaw); }
    }
}

/// Shows or hides the members of a group (more than one alive): hidden is mode |= 0x43 without collision, shown
/// mode &= !0x43 with the class's collision.
fn show_group(w: &mut MobyWorld, group: i32, show: bool) {
    if group_alive(w, group) < 2 { return; }
    for i in w.groups[group as usize].clone() {
        let coll = w.class(w.mobys[i].o_class).is_some_and(|c| c.has_collision);
        let m = &mut w.mobys[i];
        m.drive = true;
        if show {
            m.mode &= 0xffbc;
            m.has_collision = coll;
        } else {
            m.mode |= 0x43;
            m.has_collision = false;
        }
    }
    w.changed = true;
}

/// 0x0ac4 (`0x3d01a0`, a gate): shut (state 0) it keeps the group `+0x68`[0x1c] hidden; Ratchet within 6 and in
/// neither cuboid [0x14] / [0x18] opens it (1: sequence 1, no collision, the group shown), in [0x14] leaves it open
/// for good (5); one of the four mobys [0..0xc] gone or set off (its sub-state) opens it too — or, with [0x10] ≠ 0,
/// blows it up (the sound 2, the explosion 1 up (crate::moby::blast::explode: flashes, 10 embers, 3 billows, 16
/// flares, 9 debris) and its pieces 0.3 a tick to its right (`0x327498`); deleted). Opened it shows
/// the sequence 2 (3); Ratchet through into [0x14] shuts it (4: sequence 3, then 5: its collision back, sequence 0).
/// Its light, the glow word `+0x78` (the class's until then): green ([`DOOR_OPENING`]) when Ratchet's nearness
/// opens it, red-orange ([`DOOR_OPEN`]) once open (3). The state 2 (a slide 0.3 a tick to its right until it
/// touches, set by nothing here) is not ported.
pub fn update_0ac4(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    /// `0x3d02d0`: the light as Ratchet's nearness opens the door.
    const DOOR_OPENING: u32 = 0x0024_c102;
    /// `0x3d0444`: the light once it is open.
    const DOOR_OPEN: u32 = 0x0002_24c1;
    let p = ctx.hero.pos;
    if w.mobys[id].state == 0 {
        let m = &w.mobys[id];
        let (a, b, group) = (m.pv_i(0x14), m.pv_i(0x18), m.pv_i(0x1c));
        show_group(w, group, false);
        let near = crate::hero::physics::dist2(w.mobys[id].pos, p) < 6.0;
        if near && !ctx.level.in_cuboid(a, p) && !ctx.level.in_cuboid(b, p) {
            w.mobys[id].state = 1;
            w.mobys[id].glow = DOOR_OPENING;
            set_seq(w, id, ctx, 1, 0, 0);
            w.mobys[id].has_collision = false;
            show_group(w, group, true);
        } else if ctx.level.in_cuboid(a, p) {
            w.mobys[id].state = 5;
        }
        for k in 0..4 {
            let o = w.mobys[id].pv_i(4 * k);
            if o == -1 { continue; }
            let Some(om) = w.mobys.get(o as usize) else { continue };
            if om.sub_state == 0 && om.state < 0x80 { continue; }
            if w.mobys[id].pv_i(0x10) != 0 {
                ctx.host.play_sound(&w.mobys[id], 2, 0);
                let m = &w.mobys[id];
                let (p, yaw) = (m.pos, m.rot[2] - std::f32::consts::FRAC_PI_2);
                let e = crate::moby::blast::Explosion { flash: 4.0, flash2: 2.0, near: 9.0, size: 1.0, light: 15.0, embers: 10, billows: 3, flares: 0x10, sound: -1, debris: 9, lod: -1, flags: 0x81_0001, ..Default::default() };
                crate::moby::blast::explode(w, ctx, Some(id), Some([p[0], p[1], p[2] + 1.0]), &e);
                crate::moby::shards::break_into(w, id, ctx, (3.0, 6.0), (3.0, 6.0), 0xff, [yaw.cos() * 0.3, yaw.sin() * 0.3, 0.0], 0xff);
                w.delete(id);
                return;
            }
            w.mobys[id].state = 1;
            set_seq(w, id, ctx, 1, 0, 0);
            w.mobys[id].has_collision = false;
        }
    }
    if w.mobys[id].state == 1 && wrapped(w, id, ctx) {
        w.mobys[id].state = 3;
        w.mobys[id].glow = DOOR_OPEN;
        set_seq(w, id, ctx, 2, 0, 0);
    }
    if w.mobys[id].state == 3 && ctx.level.in_cuboid(w.mobys[id].pv_i(0x14), p) {
        w.mobys[id].state = 4;
        set_seq(w, id, ctx, 3, 0, 0);
    }
    if w.mobys[id].state == 4 && wrapped(w, id, ctx) {
        w.mobys[id].state = 5;
        w.mobys[id].has_collision = w.class(w.mobys[id].o_class).is_some_and(|c| c.has_collision);
        set_seq(w, id, ctx, 0, 0, 0);
    }
}

/// `0x324430(amp, step, base, m, &phase, &last)`: the height bobs — `base + sin(phase)·amp` (base ≤ 0: by the
/// change from the last tick's offset), the phase stepped.
pub(super) fn bob(m: &mut crate::moby::Moby, amp: f32, step: f32, base: f32, phase: usize, last: usize) {
    let ph = crate::hero::physics::add_rot(m.pv_f(phase), step);
    m.set_pv_f(phase, ph);
    if 0.0 < base {
        m.pos[2] = ph.sin() * amp + base;
    } else {
        m.pos[2] -= m.pv_f(last);
        let d = ph.sin() * amp;
        m.set_pv_f(last, d);
        m.pos[2] += d;
    }
}

/// `0x3244e8(tilt, step_a, step_b, m, &a, &b)`: the pitch / roll sway (`tilt·sin a·sin b`, `tilt·sin a·cos b`), the
/// phases stepped.
pub(super) fn sway(m: &mut crate::moby::Moby, tilt: f32, step_a: f32, step_b: f32, a: usize, b: usize) {
    let (pa, pb) = (m.pv_f(a), m.pv_f(b));
    m.rot[0] = tilt * pa.sin() * pb.sin();
    m.rot[1] = tilt * pa.sin() * pb.cos();
    m.set_pv_f(a, crate::hero::physics::add_rot(pa, step_a));
    m.set_pv_f(b, crate::hero::physics::add_rot(pb, step_b));
}

/// 0x0adb (`0x3d1d60`, the craft hovering outside): after a random 0..39 ticks it bobs 1.5 about its height (100°/s)
/// and sways 9° (10°/s, 50°/s: the tunables `$gp+0x1128..0x1138`); every tick its two thrusters' exhaust ([`thrusters`]).
pub fn update_0adb(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    const DEG_S: f32 = 0.000_290_888_25;
    if w.mobys[id].state == 0 {
        let t = ctx.game.rng.randi(0x28);
        let m = &mut w.mobys[id];
        m.set_pv_i(0x10, t);
        m.update_dist = 100;
        m.state = 1;
        m.set_pv_i(0x18, 0);
        m.set_pv_f(0x28, m.pos[2]);
    }
    let m = &mut w.mobys[id];
    if m.state == 1 {
        let mut t = m.pv_i(0x10);
        if crate::moby::countdown(&mut t) { m.state = 2; }
        m.set_pv_i(0x10, t);
        thrusters(w, id, ctx);
    } else if m.state == 2 {
        let base = m.pv_f(0x28);
        bob(m, 1.5, 100.0 * DEG_S, base, 0xc, 0);
        sway(m, 9.0 * 0.017_453_294, 10.0 * DEG_S, 50.0 * DEG_S, 4, 8);
        w.changed = true;
        thrusters(w, id, ctx);
    }
}

/// 0x0adb's exhaust (`0x3d1d60`, states 1 and 2): from 2.3 behind it and 0.75 up, at 0.25 to either side (rows 0, 2,
/// 1), each side two orange glow puffs (`0x335bb8` = crate::particles::puff: 0xdf204080, 100000, jitter 0.1, growing
/// ×1.0..0.9, a random spin ±0..15) and a white one (0xdfffffff, 60000, jitter 0.05, ×1.0..0.97, spin 16, a random
/// roll), all drifting 0.15 a tick backwards and fading from alpha 0xdf over 20 ticks (phase 2). The game patches the
/// first orange puff's life twice and leaves the second's at 10: so here.
fn thrusters(w: &MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::particles::puff;
    use crate::particles::rec;
    let m = &w.mobys[id];
    let Some(sys) = ctx.parts.as_deref_mut() else { return };
    let g = &mut ctx.game.rng;
    let r = m.rows;
    let vel = r[0].map(|x| x * -0.15);
    let mut pos: [f32; 3] = std::array::from_fn(|k| m.pos[k] + r[0][k] * -2.3 + r[2][k] * 0.75);
    let timed = |sys: &mut crate::particles::Particles, i: usize, life_of: usize| {
        let life = rec::i16(&sys.pool.recs[life_of], 0xa) as u8;
        let rr = &mut sys.pool.recs[i];
        rec::set_u32(rr, 0x24, 2);
        rr[0x2a] = 0xdf;
        rr[0x2b] = life;
    };
    let life20 = |sys: &mut crate::particles::Particles, i: usize| {
        rec::set_i16(&mut sys.pool.recs[i], 0xa, 0x14);
        sys.pool.recs[i][9] = 0x70 + 4;
    };
    for side in [0.25, -0.5] {
        pos = std::array::from_fn(|k| pos[k] + r[1][k] * side);
        let mut spin = g.randi(0x10);
        if g.randi(2) != 0 { spin = -spin; }
        let a = puff(sys, g, 0.1, 1.0, 0.9, 100_000.0, pos, spin, vel, 0xdf20_4080, 0);
        if let Some(a) = a {
            life20(sys, a);
            timed(sys, a, a);
        }
        if let Some(b) = puff(sys, g, 0.1, 1.0, 0.9, 100_000.0, pos, spin, vel, 0xdf20_4080, 0) {
            if let Some(a) = a { life20(sys, a); }
            timed(sys, b, a.unwrap_or(b));
        }
        if let Some(c) = puff(sys, g, 0.05, 1.0, 0.97, 60_000.0, pos, 0x10, vel, 0xdfff_ffff, 0) {
            life20(sys, c);
            sys.pool.recs[c][8] = g.randi(0xff) as u8;
            timed(sys, c, a.unwrap_or(c));
        }
    }
}

/// The lifts 0x0ac2 (`0x3cf6c8`) and 0x0aca (`0x3d1458`): each runs between its height and `+0x68`[0x8c] (`[0x90]`
/// ≠ 0: starting at the other end; `[0x94]` / `[0x98]` the ends of the states 2 / 3, `[0x80]` the end it is at),
/// with a pad (0x0c16; 0x0ac2's 0.2 above it, 0x0aca's 0.25 above and 1 ahead; its light pulsing grey by `[0xa0]`,
/// green while pressed: [`pad_pulse`], [`pad_set`]) that starts it when Ratchet stands on it — or, with him far off
/// at the first end (0x0ac2: more than 14
/// below; 0x0aca: more than 6 off and within 25), or more than 6 off at the other (0x0ac2: above), it comes to him —
/// the pad's collision off, the looped sound 0, the sound 0x8a1 (`0x360698`, the sound pass), 0x0ac2's sequence 2.
/// It springs there (up: k 0.02, d 0.3, at most 0.1; down: 1/600 and 1/300, the fast spring with Ratchet just under
/// it, held while he is in the cuboid — 0x0ac2's `[0xa8]`, 0x0aca's `[0xa4]`, the other word the spring's velocity),
/// its platform block at `+0x20` written (crate::moby::platform, `0x322668`), carrying Ratchet. There (0x0ac2:
/// within 0.14; 0x0aca: 0.25) it waits — 0x0ac2 while he is within 1.2, 0x0aca while he stands on the pad or is within
/// 2 and not below it — the sound 1 on arriving, then the pad comes back (0x0ac2's sequence 1).
struct Lift {
    aca: bool,
}

pub fn update_0ac2(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) { lift(w, id, ctx, Lift { aca: false }) }
pub fn update_0aca(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) { lift(w, id, ctx, Lift { aca: true }) }

fn lift(w: &mut MobyWorld, id: usize, ctx: &mut Ctx, l: Lift) {
    use crate::hero::physics::{dist, dist2, spring};
    let (old, old_yaw, old_rot) = (w.mobys[id].pos, w.mobys[id].rot[2], w.mobys[id].rot);
    let hp = ctx.hero.pos;
    let (vel, vol) = if l.aca { (0xa8, 0xa4) } else { (0xa4, 0xa8) };
    let pad = |w: &MobyWorld| usize::try_from(w.mobys[id].pv_i(0x9c)).ok().filter(|&i| i < w.mobys.len());
    // `0x325398(pad)`.
    let on_pad = |w: &MobyWorld, ctx: &Ctx| pad(w).is_some_and(|p| crate::moby::ai::stands_on(ctx, p));
    let pad_at = |m: &crate::moby::Moby, up: f32| {
        if l.aca {
            let (s, c) = m.rot[2].sin_cos();
            add3(m.pos, [c, s, 0.25])
        } else {
            add3(m.pos, [0.0, 0.0, up])
        }
    };
    // The trip's start (the states 2 / 3): the pad off, the loop on.
    let start = |w: &mut MobyWorld, ctx: &mut Ctx, state: u8| {
        if !ctx.host.sound_playing(w.mobys[id].pv_i(0x88)) {
            let h = ctx.host.play_sound(&w.mobys[id], 0, 4);
            w.mobys[id].set_pv_i(0x88, h);
        }
        w.mobys[id].set_state(state, -1);
        if !l.aca { set_seq(w, id, ctx, 2, 0, 6); }
        pad_set(w, pad(w), false);
    };
    // There: waits while Ratchet is near, then the pad back at the end `at`.
    let arrive = |w: &mut MobyWorld, ctx: &mut Ctx, at: i32| {
        let h = w.mobys[id].pv_i(0x88);
        let d = dist2(w.mobys[id].pos, hp);
        let wait = if l.aca { on_pad(w, ctx) || (d <= 2.0 && w.mobys[id].pos[2] <= hp[2]) } else { d <= 1.2 };
        if h != -1 { ctx.host.stop_sound(h); }
        w.mobys[id].set_pv_i(0x88, -1);
        if wait {
            if 0 < w.mobys[id].pv_i(0x84) {
                ctx.host.play_sound(&w.mobys[id], 1, 0);
                w.mobys[id].set_pv_i(0x84, 0);
            }
            if !l.aca { set_seq(w, id, ctx, 1, 0, 6); }
            return;
        }
        w.mobys[id].set_pv_i(0x80, at);
        w.mobys[id].set_state(1, -1);
        if !l.aca { set_seq(w, id, ctx, 1, 0, 6); }
        if l.aca && at == 1 { w.mobys[id].set_pv_i(0x84, 0); }
        pad_set(w, pad(w), true);
    };
    let step = |m: &mut crate::moby::Moby, t: f32, k: f32, d: f32| {
        let (mut z, mut v) = (m.pos[2], m.pv_f(vel));
        spring(t, k, d, 0.1, &mut z, &mut v);
        m.pos[2] = z;
        m.set_pv_f(vel, v);
        m.set_pv_i(0x84, m.pv_i(0x84) + 1);
    };
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.set_pv_i(0x5c, m.pv_i(0x5c) | 1);
            m.set_pv_v(0x60, m.pos);
            m.state = 1;
            let (z, other) = (m.pos[2], m.pv_f(0x8c));
            let flip = m.pv_i(0x90) != 0;
            m.set_pv_f(0x94, if flip { other } else { z });
            m.set_pv_f(0x98, if flip { z } else { other });
            m.set_pv_i(0x80, flip as i32);
            m.set_pv_i(0x84, 0);
            m.set_pv_i(0x88, -1);
            let (at, ud, dd, light, ambient) = (pad_at(m, 0.15), m.update_dist, m.draw_dist, m.light, m.ambient);
            let p = w.create(0x0c16);
            let pm = &mut w.mobys[p];
            pm.update_dist = ud;
            pm.draw_dist = dd;
            pm.drawn = 1;
            pm.pos = at;
            // Lit as the lift (`+0x38` / `+0x3c`).
            (pm.light, pm.ambient) = (light, ambient);
            w.mobys[id].set_pv_i(0x9c, p as i32);
            if !l.aca { set_seq(w, id, ctx, 2, 0, 0); }
            let ph = ctx.game.rng.rand_angle();
            w.mobys[id].set_pv_f(0xa0, ph);
        }
        1 => {
            let m = &mut w.mobys[id];
            m.set_pv_f(0xa0, crate::hero::physics::add_rot(m.pv_f(0xa0), 0.104_719_76));
            let ph = m.pv_f(0xa0);
            let p = pad(w);
            pad_pulse(w, p, ph);
            if !l.aca && dist2(w.mobys[id].pos, hp) < 6.0 && seq(w, id, ctx) == 2 { ctx.host.set_anim(&w.mobys[id], 1, 0, 6); }
            let at = w.mobys[id].pv_i(0x80);
            let z = w.mobys[id].pos[2];
            let dz = (z - hp[2]).abs();
            if on_pad(w, ctx) {
                start(w, ctx, if at == 0 { 3 } else { 2 });
            } else if l.aca {
                if 6.0 < dz && at == 0 && dist2(w.mobys[id].pos, hp) < 25.0 {
                    start(w, ctx, 3);
                } else if 6.0 < dz && at == 1 {
                    start(w, ctx, 2);
                }
            } else if 14.0 < dz && at == 0 && hp[2] < z {
                start(w, ctx, 3);
            } else if 6.0 < dz && at == 1 && z < hp[2] {
                start(w, ctx, 2);
            }
        }
        2 => {
            let m = &mut w.mobys[id];
            let t = m.pv_f(0x94);
            if (if l.aca { 0.25 } else { 0.14 }) < dist(m.pos, [m.pos[0], m.pos[1], t]) {
                step(m, t, 0.02, 0.3);
            } else {
                arrive(w, ctx, 0);
            }
        }
        3 => {
            let t = w.mobys[id].pv_f(0x98);
            let z = w.mobys[id].pos[2];
            if t < z {
                let under = z - hp[2] < 1.8 && hp[2] < z;
                if !(under && ctx.level.in_cuboid(w.mobys[id].pv_i(vol), hp)) {
                    let (k, d) = if under { (0.02, 0.3) } else { (0.001_666_667, 0.003_333_333) };
                    step(&mut w.mobys[id], t, k, d);
                }
            } else {
                arrive(w, ctx, 1);
            }
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    let (pos, rot) = (m.pos, m.rot);
    crate::moby::platform::write(m, 0x20, crate::hero::physics::sub(pos, old), old_rot, rot);
    let (yaw, at) = (rot[2], pad_at(m, 0.2));
    crate::moby::carry_hero(ctx, id, old, old_yaw, pos, yaw);
    if let Some(p) = pad(w) {
        crate::moby::carry_hero(ctx, p, w.mobys[p].pos, yaw, at, yaw);
        w.mobys[p].pos = at;
        // The pad has no update of its own: its sphere and grid place follow here (`0x313dc0`), so it can be stood on.
        w.rebuild(p, &*ctx.host);
    }
    w.changed = true;
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }

/// The lifts' pad light (its glow word `+0x78`, crate::moby::Moby::glow): waiting, a grey pulse — `(sin(phase)·4 −
/// 3)·208` (truncated, `0x2effb8`) held to 0x50..0xd0, the phase 6° a tick; pressed (its collision off) green
/// `0x8000df2a`; back (its collision on) grey `0x808c8c8c`.
fn pad_pulse(w: &mut MobyWorld, pad: Option<usize>, phase: f32) {
    let v = (((phase.sin() * 4.0 - 3.0) * 208.0) as i32).clamp(0x50, 0xd0) as u32;
    if let Some(p) = pad { w.mobys[p].glow = 0x8000_0000 | v << 16 | v << 8 | v; }
}

/// The pad pressed (off: green, no collision) or back (grey, its class's collision).
fn pad_set(w: &mut MobyWorld, pad: Option<usize>, on: bool) {
    let coll = on && w.class(0x0c16).is_some_and(|c| c.has_collision);
    if let Some(p) = pad {
        w.mobys[p].has_collision = coll;
        w.mobys[p].glow = if on { 0x808c_8c8c } else { 0x8000_df2a };
    }
}

/// 0x0ac1 (`0x3ced30`, the big lift): as the lifts above (the ends `+0x68`[0x94] / [0x98], [0x80] the end it is at,
/// its pad 0x0c16 0.25 above), but its pad only starts it at the other end (state 2, up), with a camera tweak of
/// priority 5 (distance 2, pivot 1.5; `[0x9c]`, `[0xa4]` held) and (unless the debug toggle `0x1a790c` is on) the
/// script camera's ride view: cut in where the view is, moved over 120 ticks to (246.85, 198.19, Ratchet + 1.5) looking
/// along +y, its spot following his height every tick and released with its pose kept (`0x4289f0(1)`) once within 0.5
/// of it in xy (crate::script_camera). More than 12 off it comes to Ratchet (the looped sound 0 at the first end, 1 at
/// the other). Up (2) it eases (`0x31ed78`: 1/514, 1/600, at most 0.1) and turns back down (3) with Ratchet more than
/// 3 below; down it drops 0.08 a tick, slowing (k 0.02, d 0.3) and held over Ratchet once he is in the cuboid [0xb0].
/// It waits at the top while he is within 1.2, at the bottom within 1 (the sound 1, the tweak released).
pub fn update_0ac1(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    use crate::hero::physics::{dist, dist2, ease, spring};
    let (old, old_yaw, old_rot) = (w.mobys[id].pos, w.mobys[id].rot[2], w.mobys[id].rot);
    let hp = ctx.hero.pos;
    let pad = |w: &MobyWorld| usize::try_from(w.mobys[id].pv_i(0xa0)).ok().filter(|&i| i < w.mobys.len());
    let stop_loop = |w: &mut MobyWorld, ctx: &mut Ctx| {
        let h = w.mobys[id].pv_i(0x88);
        if h != -1 { ctx.host.stop_sound(h); }
        w.mobys[id].set_pv_i(0x88, -1);
    };
    let loop_on = |w: &mut MobyWorld, ctx: &mut Ctx, s: i32| {
        if !ctx.host.sound_playing(w.mobys[id].pv_i(0x88)) {
            let h = ctx.host.play_sound(&w.mobys[id], s, 4);
            w.mobys[id].set_pv_i(0x88, h);
        }
    };
    let release = |w: &mut MobyWorld, ctx: &mut Ctx| {
        if w.mobys[id].pv_i(0xa4) != 0 {
            ctx.game.cam_tweaks.release(w.mobys[id].pv_i(0x9c) as usize);
            w.mobys[id].set_pv_i(0xa4, 0);
        }
    };
    let pad_on = |w: &mut MobyWorld, on: bool| pad_set(w, pad(w), on);
    match w.mobys[id].state {
        0 => {
            let m = &mut w.mobys[id];
            m.mode |= 0x800;
            m.set_pv_i(0x5c, m.pv_i(0x5c) | 1);
            m.set_pv_v(0x60, m.pos);
            m.set_pv_i(0xac, 0);
            m.state = 1;
            let (z, other) = (m.pos[2], m.pv_f(0x8c));
            let flip = m.pv_i(0x90) != 0;
            m.set_pv_f(0x94, if flip { other } else { z });
            m.set_pv_f(0x98, if flip { z } else { other });
            m.set_pv_i(0x80, flip as i32);
            m.set_pv_i(0x84, 0);
            m.set_pv_i(0x88, -1);
            let (pos, ud, dd, light, ambient) = (m.pos, m.update_dist, m.draw_dist, m.light, m.ambient);
            let p = w.create(0x0c16);
            let pm = &mut w.mobys[p];
            pm.update_dist = ud;
            pm.draw_dist = dd;
            pm.drawn = 1;
            pm.pos = add3(pos, [0.0, 0.0, 0.25]);
            (pm.light, pm.ambient) = (light, ambient);
            w.mobys[id].set_pv_i(0xa0, p as i32);
            let ph = ctx.game.rng.rand_angle();
            w.mobys[id].set_pv_f(0xa8, ph);
        }
        1 => {
            let m = &mut w.mobys[id];
            m.set_pv_f(0xa8, crate::hero::physics::add_rot(m.pv_f(0xa8), 0.104_719_76));
            let ph = m.pv_f(0xa8);
            let p = pad(w);
            pad_pulse(w, p, ph);
            let on = pad(w).is_some_and(|p| crate::moby::ai::stands_on(ctx, p));
            if on && w.mobys[id].pv_i(0x80) != 0 {
                w.mobys[id].set_state(2, -1);
                w.mobys[id].set_pv_i(0xac, 0);
                pad_on(w, false);
                // The ride's view (`0x1a790c` = 0: a debug toggle, always on the disc): the script camera cut in where
                // the view is and moved over 120 ticks to its spot, looking along +y (crate::script_camera).
                let (vp, ve) = ctx.game.cameras.view_euler();
                ctx.game.cameras.camera_script(vp, ve, crate::script_camera::MODE_MOVE, 0x78, false, ctx.hero);
                ctx.game.cameras.camera_script_targets(Some(lift_view(hp)), Some([0.0, 0.0, f32::from_bits(0x3fc90fdc)]));
                loop_on(w, ctx, 0);
                if let Some(slot) = ctx.game.cam_tweaks.request(5) {
                    let t = &mut ctx.game.cam_tweaks.slots[slot];
                    t.dist = 2.0;
                    t.pivot_h = 1.5;
                    w.mobys[id].set_pv_i(0x9c, slot as i32);
                    w.mobys[id].set_pv_i(0xa4, 1);
                }
            }
            let dz = (w.mobys[id].pos[2] - hp[2]).abs();
            let at = w.mobys[id].pv_i(0x80);
            if 12.0 < dz && at == 0 {
                loop_on(w, ctx, 0);
                w.mobys[id].set_state(3, -1);
                pad_on(w, false);
            } else if 12.0 < dz && at == 1 {
                loop_on(w, ctx, 1);
                w.mobys[id].set_state(2, -1);
                w.mobys[id].set_pv_i(0xac, 0);
                pad_on(w, false);
            }
        }
        2 => {
            let m = &mut w.mobys[id];
            let t = m.pv_f(0x94);
            if 0.14 < dist(m.pos, [m.pos[0], m.pos[1], t]) {
                let (mut z, mut v) = (m.pos[2], m.pv_f(0xac));
                ease(t, 0.001_944_444, 0.001_666_667, 0.1, &mut z, &mut v);
                m.pos[2] = z;
                m.set_pv_f(0xac, v);
                m.set_pv_i(0x84, m.pv_i(0x84) + 1);
            } else if 1.2 < dist2(m.pos, hp) {
                release(w, ctx);
                w.mobys[id].set_pv_i(0x80, 0);
                stop_loop(w, ctx);
                w.mobys[id].set_state(1, -1);
                pad_on(w, true);
            } else {
                if 0 < w.mobys[id].pv_i(0x84) {
                    ctx.host.play_sound(&w.mobys[id], 1, 0);
                    w.mobys[id].set_pv_i(0x84, 0);
                }
                release(w, ctx);
                stop_loop(w, ctx);
            }
            let z = w.mobys[id].pos[2];
            if 3.0 < (z - hp[2]).abs() && hp[2] < z { w.mobys[id].set_state(3, -1); }
        }
        3 => {
            let m = &mut w.mobys[id];
            let t = m.pv_f(0x98);
            if t < m.pos[2] {
                if !ctx.level.in_cuboid(m.pv_i(0xb0), hp) {
                    m.pos[2] -= 0.08;
                    m.set_pv_i(0x84, m.pv_i(0x84) + 1);
                } else if !(m.pos[2] - hp[2] < 1.8 && hp[2] < m.pos[2]) {
                    let (mut z, mut v) = (m.pos[2], m.pv_f(0xac));
                    spring(t, 0.02, 0.3, 0.1, &mut z, &mut v);
                    m.pos[2] = z;
                    m.set_pv_f(0xac, v);
                    m.set_pv_i(0x84, m.pv_i(0x84) + 1);
                }
            } else if dist2(m.pos, hp) <= 1.0 {
                release(w, ctx);
                stop_loop(w, ctx);
            } else {
                ctx.host.play_sound(&w.mobys[id], 1, 0);
                release(w, ctx);
                w.mobys[id].set_pv_i(0x80, 1);
                stop_loop(w, ctx);
                w.mobys[id].set_state(1, -1);
                pad_on(w, true);
                w.mobys[id].set_pv_i(0x84, 0);
            }
        }
        _ => {}
    }
    let (pos, rot) = (w.mobys[id].pos, w.mobys[id].rot);
    crate::moby::platform::write(&mut w.mobys[id], 0x20, crate::hero::physics::sub(pos, old), old_rot, rot);
    let yaw = rot[2];
    crate::moby::carry_hero(ctx, id, old, old_yaw, pos, yaw);
    if let Some(p) = pad(w) {
        let at = add3(pos, [0.0, 0.0, 0.25]);
        crate::moby::carry_hero(ctx, p, w.mobys[p].pos, yaw, at, yaw);
        w.mobys[p].pos = at;
        w.rebuild(p, &*ctx.host);
    }
    // While the script camera is current its spot follows Ratchet's height; within 0.5 (in xy) of it the camera is
    // released with its pose kept (`0x4289f0(1)`).
    if ctx.game.cameras.script_current() {
        let at = lift_view(hp);
        ctx.game.cameras.camera_script_targets(Some(at), None);
        if dist2(ctx.game.cameras.script.pos, at) < 0.5 { ctx.game.cameras.camera_script2(crate::script_camera::RELEASE_KEEP, ctx.hero); }
    }
    w.changed = true;
}

/// The big lift's camera spot: (246.85, 198.19), 1.5 above Ratchet.
fn lift_view(hero: crate::hero::physics::V3) -> crate::hero::physics::V3 { [f32::from_bits(0x4376d99a), f32::from_bits(0x434630a4), hero[2] + 1.5] }

/// 0x0ddf (`0x3fefc0`, a view volume): while the camera (`0x1b8d40`) is in its cuboid `+0x68`[0x38] or its area
/// [0x3c] (both −1: it is deleted), the ties of its 14 tie groups [0..0x34] are hidden (`+0x1e` |= 4); leaving
/// shows them again.
pub fn update_0ddf(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    let (vol, area) = (m.pv_i(0x38), m.pv_i(0x3c));
    if m.state == 0 {
        if vol == -1 && area == -1 {
            w.delete(id);
            return;
        }
        m.update_dist = 0xff;
        m.state = 1;
        m.state_ticks = m.state_ticks.wrapping_add(1);
        return;
    }
    let cam = ctx.host.camera_pos();
    let inside = (vol != -1 && ctx.level.in_cuboid(vol, cam)) || (area != -1 && ctx.level.in_area(area, cam));
    let groups: Vec<i32> = (0..14).map(|k| m.pv_i(4 * k)).collect();
    let hide = |w: &mut MobyWorld, on: bool| {
        for g in &groups {
            let Some(list) = usize::try_from(*g).ok().and_then(|g| w.tie_groups.get(g)) else { continue };
            for &t in list {
                if on { w.hidden_ties.insert(t as usize); } else { w.hidden_ties.remove(&(t as usize)); }
            }
        }
    };
    match w.mobys[id].state {
        1 if inside => {
            hide(w, true);
            w.mobys[id].state = 2;
        }
        2 if inside => hide(w, true),
        2 => {
            hide(w, false);
            w.mobys[id].state = 1;
        }
        _ => {}
    }
    let m = &mut w.mobys[id];
    m.state_ticks = m.state_ticks.wrapping_add(1);
}

/// The stubs 0x0b41 / 0x0b42 / 0x0b45 / 0x0b4d / 0x0b51 / 0x0b52 / 0x0b53 / 0x0c02 / 0x0c3f (`0x41b058` .. `0x41b170`,
/// one body each) and level 13's 0x0dd1 / 0x0da3 / 0x0da1 (L13 `0x42d390` / `0x42d368` / `0x42d340`, the same code):
/// on the first update, state 1 and mode |= 0x800.
pub fn update_stub(w: &mut MobyWorld, id: usize, _ctx: &mut Ctx) {
    let m = &mut w.mobys[id];
    if m.state == 0 {
        m.state = 1;
        m.mode |= 0x800;
    }
}

/// An update that does nothing (`jr ra`: L00 `0x3e7760` and its copies, one function in every level's overlay): the
/// moby stays in the run list. The classes that run it: 0x094e (L03 `0x3c9dd0`), 0x0969 / 0x0e1b (L04 `0x3e9a40` /
/// `0x43cb58`), 0x0a29 (L01 `0x3be550`, the plant's stump), 0x0afc (L02 `0x3f0618`; 0x0873 makes one), 0x0b18 (L14),
/// 0x0ccb (L09), 0x0d40 (L03 `0x4063d0`), 0x0d54 (L26), 0x0e1c (L11 `0x459b98`), 0x0f78 (L16), 0x1101 (L13), 0x11ed
/// (L20), 0x1354 (L12). Level 21's 0x0b84 (`0x3da5d8`, L00 `0x4450c0`) runs it too: its own update is only a debug
/// print (`0x2a48f0`).
pub fn update_empty(_w: &mut MobyWorld, _id: usize, _ctx: &mut Ctx) {}

/// `0x29fc20[level]` (Oozla's copy `0x2a1820`, read live): the scene lists of the level's scene triggers (0x0f6e's
/// `+0x68`[8]; scenes 0x20 and up, movies below).
fn scene_lists(level: i32) -> &'static [&'static [i32]] {
    match level {
        0 => &[&[0x21], &[0x23], &[0x22], &[0x16]],
        1 => &[&[0x29, 0x02, 0x2a]],
        2 => &[&[0x2b], &[0x2c]],
        5 => &[&[0x44], &[0x45, 0x06, 0x46], &[0x47, 0x18, 0x48]],
        6 => &[&[0x49], &[0x4e, 0x00, 0x4d]],
        10 => &[&[0x68], &[0x69, 0x0c, 0x6a]],
        11 => &[&[0x6d], &[0x6e], &[0x6f]],
        12 => &[&[0x72, 0x0d, 0x73], &[0x74]],
        13 => &[&[0x1b], &[0x77, 0x0e, 0x78], &[0x79]],
        14 => &[&[0x7a], &[0x7b], &[0x7c, 0x0f, 0x7d], &[0x80]],
        15 => &[&[0x81], &[0x82, 0x10, 0x83]],
        17 => &[&[0x8d, 0x13, 0x8e], &[0x8c]],
        18 => &[&[0xa4]],
        20 => &[&[0x9d, 0x1d, 0x9e], &[0x9f], &[0xa0]],
        22 | 23 => &[&[0x8f]],
        _ => &[],
    }
}

/// 0x0f6e's reward (`0x40ffa0`, states 3 and 4): the planet [9] unlocked (`0x322730`, `GameState::unlock_planet`;
/// its "new planet" banner `0x325270` (`crate::travel::new_planet_banner`, not for 0x18)), the
/// mission done (`0x3132a8`), with [0xb] set (≥ 1; in the scenes' tick ≠ 0) and the word [0xc]'s top half the
/// checkpoint at the cuboid [4] (else where Ratchet is; in the scenes' tick where it is), then with [0xc]'s low byte
/// ≠ −1 the level change to it (`0x2f50f8(level, 1)`: Aranos's last trigger sends Ratchet to Oozla, level 1); else,
/// with the planet unlocked or the mission done now, or [0xf] set (outside the scenes' tick also [0xb] ≠ −1), the
/// autosave (`0x30d658(0, −1)`, crate::game::GameState::autosave).
fn reward_0f6e(w: &mut MobyWorld, id: usize, ctx: &mut Ctx, in_scene_tick: bool) {
    let m = &w.mobys[id];
    let item = m.pv_b(9) as i8 as i32;
    let g = &mut *ctx.game;
    let mut changed = false;
    if item != -1 {
        changed = true;
        g.unlock_planet(item);
        if item != 0x18 { crate::travel::new_planet_banner(g, item); }
    }
    if m.mission != 0xff && g.missions.get(g.level.max(0) as usize * 0x10 + m.mission as usize).is_some_and(|b| b & 0x80 == 0) {
        changed = true;
        g.mission_done(m.mission);
    }
    let b = m.pv_b(0xb) as i8;
    let set = if in_scene_tick { b != 0 } else { 1 <= b };
    if set && m.pv_i(0xc) as u32 & 0xffff_0000 != 0 {
        match ctx.level.cuboid_place(m.pv_i(4)) {
            Some((p, r)) => g.save_checkpoint(p, r),
            None if in_scene_tick => g.save_checkpoint(m.pos, m.rot),
            None => g.save_checkpoint(ctx.hero.pos, ctx.hero.rot),
        }
    }
    let to = m.pv_i(0xc) as u8 as i8;
    if to != -1 {
        g.go_to_level(to as i32, true);
    } else if (changed || m.pv_b(0xf) != 0) && (in_scene_tick || b != -1) {
        g.autosave(-1);
    }
}

/// 0x0f6e (`0x40ffa0`, a scene trigger with a reward): gone at the start when its planet `+0x68`[9] is unlocked
/// (`0x1a7bd0`) or its mission (`+0xb0`) done. Set off ([0xa], once-flag 2 `0x32a838`, or the timer byte `+0xbc`) with Ratchet in its
/// cuboid [0] (and not in the ship, alive, the game not paused), it queues its scenes ([8] into `0x29fc20`; one not
/// seen yet, or any with [0xd]; the first refused, it tries again) and starts them (crate::scene); after the scenes
/// Ratchet is put at the cuboid [4] (`0x2b9e68`) and it gives its reward ([`reward_0f6e`]; on level 0 with an item,
/// in the tick the scenes end too), then is deleted.
pub fn update_0f6e(w: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let m = &w.mobys[id];
    let item = m.pv_b(9) as i8 as i32;
    let g = &mut *ctx.game;
    let done = |g: &crate::game::GameState, mission: u8| mission != 0xff && g.missions.get(g.level.max(0) as usize * 0x10 + mission as usize).is_some_and(|b| b & 0x80 != 0);
    match m.state {
        0 => {
            if (item != -1 && g.planets.get(item as usize).is_some_and(|&b| b != 0)) || done(g, m.mission) {
                w.delete(id);
                return;
            }
            w.mobys[id].set_state(1, -1);
        }
        1 => {
            if m.pv_b(0xa) != 0 || m.once & 4 != 0 || m.timer != 0 {
                let m = &mut w.mobys[id];
                m.set_pv_b(0xa, 1);
                m.set_state(2, -1);
            }
        }
        2 => {
            if m.pv_b(0xa) == 0 {
                w.mobys[id].set_state(1, -1);
                return;
            }
            if ctx.hero.hp < 1 { return; }
            let vol = m.pv_i(0);
            if vol != -1 && !ctx.level.in_cuboid(vol, ctx.hero.pos) { return; }
            if ctx.hero.state == 0x1c || g.scenes.mode != crate::scene::PLAY { return; }
            let force = m.pv_b(0xd) != 0;
            let list = scene_lists(g.level).get(m.pv_b(8) as usize).copied().unwrap_or(&[]);
            let mut played = false;
            for (i, &sc) in list.iter().enumerate() {
                if force || !g.scenes_seen.get(sc as usize).copied().unwrap_or(true) {
                    // `0x2f4ee8`: the first refused, it tries again next tick.
                    if !g.scenes.queue.push(sc) && i == 0 { return; }
                    played = true;
                }
            }
            if played {
                g.scenes.start_queue(ctx.hero.hp);
                // `0x371b60`: in the level's first frames straight in.
                if g.frame < 5 { g.scenes.zoom = 1.2; }
            }
            let m = &mut w.mobys[id];
            m.set_pv_b(0xf, played as u8);
            m.set_state(if played { 3 } else { 4 }, -1);
        }
        3 => {
            // `0x371ba8`: until the scenes are over.
            if !g.scenes.in_scene() {
                if let Some((p, r)) = ctx.level.cuboid_place(m.pv_i(4)) {
                    ctx.hero.teleport(p, r);
                    ctx.hero.request_state(0, true);
                }
                w.mobys[id].set_state(4, -1);
            }
            if ctx.game.level != 0 || item == -1 || ctx.game.scenes.in_scene() { return; }
            reward_0f6e(w, id, ctx, true);
        }
        4 => {
            reward_0f6e(w, id, ctx, false);
            w.delete(id);
        }
        _ => {}
    }
}
