//! Barlow's Tesla Claw, including the Mega row. Holding fire warms up the
//! claw before it sustains an electrical arc.

use crate::fx::FxQuad;
use crate::hero::items::row;
use crate::hero::physics::{add, len, scale, sub, unit, V3};
use crate::moby::hits::HitTemplate;
use crate::moby::{aim, keep_loop, stop_loop, Ctx, MobyWorld};

pub const ITEM: i32 = 0x12;
pub const HAND: i16 = 0xb1;

const HUM: usize = 0x04;
const LENGTH: usize = 0x10;
const BEAM_START: usize = 0x20;
const BEAM_END: usize = 0x30;
const PHASE: usize = 0x40;
const WARMUP: i32 = 16;
const POINTS: usize = 20;
const REACH: f32 = 12.0;
const AIM: aim::Cone = aim::Cone { yaw: 0.56, pitch: 0.56, range: 15.0, near_pitch: 0.0, near_yaw: 0.0 };

pub fn update(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    if world.mobys[id].state == 0 {
        world.mobys[id].state = 1;
        world.mobys[id].set_pv_i(HUM, -1);
    }
    let weapon = ctx.hero.items;
    let active = weapon.ready == 2 && weapon.no_use == 0 && weapon.item_ticks >= 16
        && weapon.held & weapon.trigger != 0 && weapon.has_ammo(ctx.game);
    if !active {
        stop_loop(world, id, ctx, HUM);
        world.mobys[id].set_pv_f(LENGTH, 0.0);
        if ctx.hero.items.using {
            let idle = ctx.hero.idle_seq();
            ctx.hero.items.use_end(ctx.hero.state, ctx.hero_view.seq_b, idle);
        }
        if weapon.pressed & weapon.trigger != 0 && !weapon.has_ammo(ctx.game) && weapon.no_use == 0 {
            ctx.host.play_sound(&world.mobys[id], 0, 0);
        }
        return;
    }
    if !weapon.using { ctx.hero.items.use_start(ctx.hero.group); }
    if weapon.use_ticks < WARMUP { return; }
    let time = weapon.use_ticks - WARMUP;
    if time % 10 == 0 && !weapon.take_ammo(ctx.game, 1) { return; }

    let hand = &world.mobys[id];
    let muzzle = ctx.host.joint(hand, 0).unwrap_or(hand.pos);
    let rows = if weapon.fp.on { ctx.host.camera_rows() } else { ctx.hero.rows };
    let direction = rows[0];
    let max = hand.pv_f(LENGTH);
    let reach = max + (REACH - max) * 0.07;
    let target = aim::search(world, ctx, AIM, muzzle, direction, true);
    let target_at = target.map(|actor| {
        let mut at = world.mobys[actor].pos;
        if let Some((_, height)) = aim::health(world, actor) { at[2] += height; }
        at
    });
    let direction = target_at.map_or(direction, |at| unit(sub(at, muzzle)));
    let distance = target_at.map_or(reach, |at| reach.min(len(sub(at, muzzle))));
    let end = add(muzzle, scale(direction, distance));
    // The muzzle may be close to the world. Ignore Ratchet's body when clipping.
    let hit = world.coll_line(ctx, muzzle, end, 0, ctx.hero_moby);
    let (end, victim) = hit.as_ref().map_or_else(
        || (end, target.filter(|_| target_at.is_some_and(|at| len(sub(at, muzzle)) <= reach))),
        |hit| (hit.point, hit.moby),
    );
    if let Some(target) = victim.filter(|_| time % 5 == 0) {
        let damage = row(ctx.game, ITEM).map_or(0.0, |row| row.damage);
        let mut hit = HitTemplate::new(damage, ctx.hero_moby, 0x21_0000, [0.0, 0.0, 0.0, 5627.925]);
        hit.kind = (HAND as u32) << 16 | 0x0105;
        world.deliver_hit_any(target, &hit, [end[0], end[1], end[2], 1.0]);
    }
    let hand = &mut world.mobys[id];
    hand.set_pv_f(LENGTH, reach);
    hand.set_pv_v(BEAM_START, muzzle);
    hand.set_pv_v(BEAM_END, end);
    hand.set_pv_f(PHASE, time as f32 * 0.23);
    keep_loop(world, id, ctx, HUM, 4);
    world.register_draw(id);
}

pub fn draw(world: &MobyWorld, id: usize, camera: V3, out: &mut Vec<FxQuad>) {
    let hand = &world.mobys[id];
    let start = hand.pv_v(BEAM_START);
    let ray = sub(hand.pv_v(BEAM_END), start);
    let phase = hand.pv_f(PHASE);
    for strand in 0..2 {
        let points: [V3; POINTS] = std::array::from_fn(|index| {
            let along = index as f32 / (POINTS - 1) as f32;
            let width = (std::f32::consts::PI * along).sin() * 0.26;
            let angle = phase + along * 12.0 + strand as f32 * std::f32::consts::PI;
            add(add(start, scale(ray, along)), add(scale(hand.rows[1], angle.sin() * width),
                scale(hand.rows[2], angle.cos() * width)))
        });
        super::zapper::strip(&points, 0.05, 0.33, 0.2, 0x60, 0x40, 0xff_ffff, 0xff_6540, camera, out);
    }
}
