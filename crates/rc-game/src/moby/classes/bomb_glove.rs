//! Barlow's Bomb Glove. Its hand model streams from the gadget archive and its
//! projectile is in each level's class table.

use super::gravity_bomb::launch_with;
use crate::hero::items::BOMB_GLOVE;
use crate::hero::physics::{add, add_rot, len, scale, sub};
use crate::moby::{aim, blast, mode, Ctx, MobyWorld};

pub const HAND: i16 = 0xc0;
pub const BOMB: i16 = 0x79;

const GRAVITY: f32 = 11.0 / 3600.0;
const RANGE: f32 = 8.5;
const THROW_DELAY: i32 = 17;
const FUSE: i32 = 300;
const BLAST_TICKS: i32 = 15;
const VELOCITY: usize = 0;
const TIMER: usize = 0x10;
const DAMAGE: usize = 0x14;
const THROW_TIMER: usize = 0x18;
const AIM: aim::Cone = aim::Cone {
    yaw: std::f32::consts::FRAC_PI_4,
    pitch: std::f32::consts::FRAC_PI_4,
    range: 15.0,
    near_pitch: 0.0,
    near_yaw: 0.0,
};

pub fn update_hand(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    if let Some(damage) = crate::hero::items::row(ctx.game, BOMB_GLOVE).map(|row| row.damage) {
        update_throw(world, id, ctx, BOMB, |world, id, ctx| throw(world, id, ctx, damage));
    }
}

/// Tick the draw and release shared by the Bomb Glove and the Decoy Glove.
pub(super) fn update_throw(
    world: &mut MobyWorld,
    id: usize,
    ctx: &mut Ctx,
    projectile: i16,
    release: impl FnOnce(&mut MobyWorld, usize, &mut Ctx),
) {
    let timer = world.mobys[id].pv_i(THROW_TIMER);
    if timer > 0 {
        world.mobys[id].set_pv_i(THROW_TIMER, timer - 1);
        if timer == 1 {
            release(world, id, ctx);
        }
    }
    if ctx.hero.items.use_ticks >= 37 {
        let idle = ctx.hero.idle_seq();
        ctx.hero.items.use_end(ctx.hero.state, ctx.hero_view.seq_b, idle);
    }
    let it = &ctx.hero.items;
    if timer > 0 || it.using || it.no_use != 0 || it.item_ticks < 3 || it.pressed & it.trigger == 0 {
        return;
    }
    if world.class(projectile).is_some() && ctx.hero.items.has_ammo(ctx.game) {
        ctx.hero.items.use_start(ctx.hero.group);
        world.mobys[id].set_pv_i(THROW_TIMER, THROW_DELAY);
    }
}

fn throw(world: &mut MobyWorld, hand: usize, ctx: &mut Ctx, damage: f32) {
    if ctx.hero.items.no_use != 0 || !ctx.hero.items.take_ammo(ctx.game, 1) { return; }
    let forward = ctx.hero.rows[0];
    let feet = ctx.hero.pos;
    let arm = [feet[0], feet[1], feet[2] + 0.9];
    let start = add(arm, scale(forward, 0.5));
    let target = if ctx.hero.items.held & crate::pad::button::L1 == 0 {
        aim::search(world, ctx, AIM, start, forward, false).map(|id| {
            let offset = sub(world.mobys[id].pos, start);
            add(start, scale(offset, RANGE / len(offset).max(RANGE)))
        })
    } else {
        None
    };
    let mut velocity = launch_with(ctx, 0.01, RANGE, RANGE / 60.0, GRAVITY, start, target);
    velocity[2] = velocity[2].min(GRAVITY * 30.0);
    let contact = world.coll_line(ctx, arm, start, 0x10, ctx.hero_moby);
    let id = world.create(BOMB);
    let bomb = &mut world.mobys[id];
    bomb.mode &= !mode::NO_UPDATE;
    bomb.update_dist = 0xff;
    bomb.draw_dist = 0x20;
    bomb.drawn = 1;
    bomb.state = 1;
    bomb.parent = Some(hand);
    bomb.pos = contact.as_ref().map_or(start, |hit| hit.point);
    bomb.set_pv_v(VELOCITY, velocity);
    bomb.set_pv_f(DAMAGE, damage);
    bomb.set_pv_i(TIMER, if contact.is_some() { 1 } else { FUSE });
}

pub fn update_bomb(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let bomb = &world.mobys[id];
    let at = bomb.pos;
    let remaining = bomb.pv_i(TIMER) - 1;
    if bomb.state == 2 {
        if remaining <= 0 {
            world.delete(id);
            return;
        }
        let damage = bomb.pv_f(DAMAGE);
        let radius = 0.5 + 2.0 * (BLAST_TICKS - remaining) as f32 / (BLAST_TICKS - 1) as f32;
        let targets = world.sphere_hit_list(ctx.scene, at, radius, 0x10, Some(id), None);
        world.knock_hits(damage, 1.0, 1.0, id, at, &targets, ctx.hero_moby, 0x83_0000, 2, 1);
        world.mobys[id].set_pv_i(TIMER, remaining);
        return;
    }
    let mut velocity = bomb.pv_v(VELOCITY);
    velocity[2] -= GRAVITY;
    let next = add(at, velocity);
    let hit = world.coll_line(ctx, at, next, 0x10, Some(id))
        .filter(|h| h.moby.is_none() || h.moby != ctx.hero_moby);
    if let Some(point) = hit.map(|h| h.point).or_else(|| (remaining <= 0).then_some(at)) {
        let bomb = &mut world.mobys[id];
        bomb.pos = point;
        bomb.state = 2;
        bomb.mode |= 1;
        bomb.set_pv_i(TIMER, BLAST_TICKS + 1);
        blast::smoke_burst(world, ctx, 0.7, 9.0, Some(id), point, 0);
        return;
    }
    let bomb = &mut world.mobys[id];
    bomb.pos = next;
    bomb.rot[0] = add_rot(bomb.rot[0], 2.0_f32.to_radians());
    bomb.rot[1] = add_rot(bomb.rot[1], 7.5_f32.to_radians());
    bomb.set_pv_v(VELOCITY, velocity);
    bomb.set_pv_i(TIMER, remaining);
}
