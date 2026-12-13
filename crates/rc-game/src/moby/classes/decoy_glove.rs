//! The Decoy Glove and its inflatable target. Enemy searches recognise the
//! launched decoy once it has settled in state 3.

use super::{bomb_glove, gravity_bomb::launch_with};
use crate::hero::items::row;
use crate::hero::physics::{add, dot, len, scale, sub, unit};
use crate::moby::{blast, mode, Ctx, MobyWorld};

pub const ITEM: i32 = 0x11;
pub const HAND: i16 = 0x232;
pub const DECOY: i16 = 0xcb;

const VELOCITY: usize = 0x10;
const HEALTH: usize = 0x48;
const DAMAGE: usize = 0x4c;
const AGE: usize = 0x54;
const LIFE: i32 = 600;
const GRAVITY: f32 = 9.0 / 3600.0;

pub fn update_hand(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    bomb_glove::update_throw(world, id, ctx, DECOY, throw);
}

fn throw(world: &mut MobyWorld, hand: usize, ctx: &mut Ctx) {
    let Some(damage) = row(ctx.game, ITEM).map(|row| row.damage) else { return };
    if ctx.hero.items.no_use != 0 || !ctx.hero.items.take_ammo(ctx.game, 1) { return; }

    let forward = ctx.hero.rows[0];
    let up = ctx.hero.rows[2];
    let origin = add(ctx.hero.pos, scale(up, 0.39));
    let launch = add(origin, scale(forward, 0.86));
    let range = if ctx.hero.items.held & (crate::pad::button::L1 | crate::pad::button::L2) != 0 { 3.5 } else { 2.5 };
    let target = add(ctx.hero.pos, scale(forward, range));
    let velocity = launch_with(ctx, 0.01, range, range / 60.0, GRAVITY, launch, Some(target));
    let obstruction = world.coll_line(ctx, origin, launch, 0x10, ctx.hero_moby);

    let mut decoys: Vec<_> = world.mobys.iter().filter(|m| m.o_class == DECOY && matches!(m.state, 2 | 3))
        .map(|m| (m.index, m.pv_i(AGE))).collect();
    if decoys.len() >= 6 {
        decoys.sort_unstable_by_key(|&(_, age)| age);
        for &(id, _) in &decoys[5..] { world.delete(id); }
    }
    let id = world.create(DECOY);
    let decoy = &mut world.mobys[id];
    decoy.parent = Some(hand);
    decoy.draw_dist = 0x40;
    decoy.update_dist = 0xff;
    decoy.drawn = 1;
    decoy.mode &= !mode::NO_UPDATE;
    decoy.has_collision = false;
    decoy.pos = obstruction.as_ref().map_or(launch, |hit| hit.point);
    decoy.rot[2] = ctx.game.rng.randf(-std::f32::consts::PI, std::f32::consts::PI);
    decoy.state = if obstruction.is_some() { 4 } else { 2 };
    decoy.set_pv_v(VELOCITY, velocity);
    decoy.set_pv_f(HEALTH, if damage > 0.0 { 8.0 } else { 4.0 });
    decoy.set_pv_f(DAMAGE, damage);
    world.rebuild(id, ctx.host);
}

pub fn update_decoy(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let decoy = &mut world.mobys[id];
    let age = decoy.pv_i(AGE) + 1;
    decoy.set_pv_i(AGE, age);
    if age >= LIFE || decoy.pos.iter().any(|&n| !(2.0..=1021.0).contains(&n)) {
        world.delete(id);
        return;
    }

    match decoy.state {
        2 => fall(world, id, ctx),
        3 => {
            let Some(hit) = world.hit_message(id) else { return };
            world.clear_hit(id);
            if hit.tmpl.flags & 0x30001 != 0 {
                let decoy = &mut world.mobys[id];
                let health = decoy.pv_f(HEALTH) - hit.tmpl.damage;
                decoy.set_pv_f(HEALTH, health);
                if health <= 0.0 { pop(world, id, ctx); }
            }
        }
        4 if age >= 30 => pop(world, id, ctx),
        _ => {}
    }
}

fn fall(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let decoy = &world.mobys[id];
    let from = decoy.pos;
    let mut velocity = decoy.pv_v(VELOCITY);
    velocity[2] -= GRAVITY;
    let to = add(from, velocity);
    if let Some(hit) = world.coll_line(ctx, from, to, 0x10, Some(id))
        .filter(|hit| hit.moby.is_none() || hit.moby != ctx.hero_moby)
    {
        let normal = unit(hit.normal);
        world.mobys[id].pos = add(hit.point, scale(normal, 0.01));
        if matches!(hit.surface_id(), 0 | 1 | 3 | 8 | 0xb | 0xc | 0xd) {
            pop(world, id, ctx);
            return;
        }
        velocity = scale(sub(velocity, scale(normal, 2.0 * dot(velocity, normal))), 0.2);
        if normal[2] >= 35.0_f32.to_radians().cos() && len(velocity) <= 0.034 {
            let collision = world.class(DECOY).is_some_and(|class| class.has_collision);
            let decoy = &mut world.mobys[id];
            decoy.state = 3;
            decoy.has_collision = collision;
            ctx.host.set_anim(&world.mobys[id], 1, 0, 0);
            world.rebuild(id, ctx.host);
            return;
        }
    } else {
        world.mobys[id].pos = to;
    }
    world.mobys[id].set_pv_v(VELOCITY, velocity);
    world.rebuild(id, ctx.host);
}

fn pop(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let decoy = &world.mobys[id];
    let at = decoy.pos;
    let damage = decoy.pv_f(DAMAGE);
    ctx.host.play_sound(decoy, 2, 0);
    if damage > 0.0 {
        let targets = world.sphere_hit_list(ctx.scene, at, 3.0, 0x10, Some(id), None);
        world.knock_hits(damage, 1.0, 1.0, id, at, &targets, ctx.hero_moby, 0x83_0000, 2, 1);
    }
    blast::smoke_burst(world, ctx, 0.5, 6.0, Some(id), at, 0);
    world.delete(id);
}
