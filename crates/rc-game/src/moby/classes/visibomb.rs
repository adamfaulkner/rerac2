//! The Visibomb Gun and its player-guided missile. The left stick steers, Cross
//! accelerates it, and a second press of Circle detonates it after launch.

use crate::hero::items::row;
use crate::hero::physics::{add, add_rot, euler_rows, scale};
use crate::moby::{blast, keep_loop, mode, stop_loop, Ctx, MobyWorld};
use crate::pad::button;

pub const ITEM: i32 = 0x0e;
pub const HAND: i16 = 0xa3;
pub const MISSILE: i16 = 0xac;

const FLIGHT_STATE: i32 = 0x1e;
const COOLDOWN: usize = 0x0;
const SPEED: usize = 0x04;
const AGE: usize = 0x10;
const STEER_X: usize = 0x14;
const STEER_Y: usize = 0x18;
const VOICE: usize = 0x2c;
const DAMAGE: usize = 0x60;
const HERO_WARPS: usize = 0x64;

pub fn update_hand(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let hand = &mut world.mobys[id];
    let cooldown = hand.pv_i(COOLDOWN).saturating_sub(1).max(0);
    hand.set_pv_i(COOLDOWN, cooldown);
    let weapon = ctx.hero.items;
    if cooldown != 0 || weapon.no_use != 0 || weapon.item_ticks < 23
        || weapon.pressed & weapon.trigger == 0 || ctx.game.cameras.visibomb.is_some()
        || !ctx.hero.grounded() || ctx.hero.mode != 0 || !matches!(ctx.hero.group, 0 | 1 | 0xc)
    {
        return;
    }
    if !weapon.has_ammo(ctx.game) {
        ctx.host.play_sound(hand, 0, 0);
        return;
    }
    let Some(damage) = row(ctx.game, ITEM).map(|row| row.damage) else { return };
    if world.class(MISSILE).is_none() || !weapon.take_ammo(ctx.game, 1) { return; }

    let rows = if weapon.fp.on { ctx.host.camera_rows() } else { ctx.hero.rows };
    let hero = ctx.hero.pos;
    let origin = add(hero, scale(ctx.hero.rows[2], 0.95));
    let launch = add(origin, scale(rows[0], 0.9));
    let collision = world.coll_line(ctx, origin, launch, 0, ctx.hero_moby);
    let missile = world.create(MISSILE);
    let actor = &mut world.mobys[missile];
    actor.parent = ctx.hero_moby;
    actor.pos = collision.as_ref().map_or(launch, |hit| hit.point);
    actor.rot = crate::moby::attach::angles_of(&rows);
    actor.rows = rows;
    // The view sits at the missile, so its own hull must not cover it.
    actor.mode |= mode::KEEP_ROWS | 1;
    actor.mode &= !mode::NO_UPDATE;
    actor.draw_dist = 0xff;
    actor.update_dist = 0xff;
    actor.drawn = 1;
    actor.state = 1;
    actor.set_pv_i(VOICE, -1);
    actor.set_pv_f(DAMAGE, damage);
    actor.set_pv_f(SPEED, 0.4);
    actor.set_pv_i(HERO_WARPS, ctx.hero.warps as i32);
    world.rebuild(missile, ctx.host);
    world.mobys[id].set_pv_i(COOLDOWN, 60);
    ctx.host.set_anim(&world.mobys[id], 2, 0, 0);
    if collision.is_some() {
        end(world, missile, ctx, true);
    } else {
        ctx.hero.items.flying = 2;
        ctx.hero.request_state(FLIGHT_STATE, true);
        camera(world, missile, ctx);
    }
}

pub fn update_missile(world: &mut MobyWorld, id: usize, ctx: &mut Ctx) {
    let missile = &mut world.mobys[id];
    let age = missile.pv_i(AGE) + 1;
    missile.set_pv_i(AGE, age);
    let interrupted = missile.pv_i(HERO_WARPS) as u32 != ctx.hero.warps
        || age > 2 && (ctx.hero.state != FLIGHT_STATE || !ctx.hero.grounded());
    if interrupted || age >= 3000 || ctx.game.scenes.mode != crate::scene::PLAY {
        end(world, id, ctx, false);
        return;
    }
    if age > 60 && ctx.hero.items.pressed & button::CIRCLE != 0 {
        end(world, id, ctx, true);
        return;
    }

    let [x, y] = ctx.hero.pad_stick;
    let x = missile.pv_f(STEER_X) * 0.9 + x * 0.1;
    let y = missile.pv_f(STEER_Y) * 0.9 + y * 0.1;
    let turn = 0.7_f32.to_radians();
    missile.set_pv_f(STEER_X, x);
    missile.set_pv_f(STEER_Y, y);
    missile.rot[0] += (x * 0.25 - missile.rot[0]) * 0.06;
    missile.rot[1] = (missile.rot[1] - y * turn).clamp(-1.56, 1.56);
    missile.rot[2] = add_rot(missile.rot[2], -x * turn);
    missile.rows = euler_rows(missile.rot);
    let target_speed = if ctx.hero.items.held & button::CROSS != 0 { 34.0 / 60.0 } else { 0.4 };
    let speed = missile.pv_f(SPEED) * 0.95 + target_speed * 0.05;
    missile.set_pv_f(SPEED, speed);
    let from = missile.pos;
    let at = add(from, scale(missile.rows[0], speed));
    let hit = world.coll_line(ctx, from, at, 0, Some(id))
        .filter(|hit| hit.moby.is_none() || hit.moby != ctx.hero_moby);
    if let Some(hit) = hit {
        world.mobys[id].pos = hit.point;
        end(world, id, ctx, true);
    } else if at.iter().any(|&n| !(4.5..=1018.5).contains(&n)) {
        end(world, id, ctx, false);
    } else {
        world.mobys[id].pos = at;
        world.rebuild(id, ctx.host);
        keep_loop(world, id, ctx, VOICE, 0);
        camera(world, id, ctx);
    }
}

fn camera(world: &MobyWorld, id: usize, ctx: &mut Ctx) {
    let missile = &world.mobys[id];
    ctx.game.cameras.visibomb = Some((add(missile.pos, scale(missile.rows[0], 0.2)), missile.rows));
}

fn end(world: &mut MobyWorld, id: usize, ctx: &mut Ctx, explode: bool) {
    stop_loop(world, id, ctx, VOICE);
    if ctx.game.cameras.visibomb.take().is_some() {
        ctx.hero.items.flying = 0;
        if ctx.hero.state == FLIGHT_STATE { ctx.hero.request_state(0, true); }
        ctx.game.cameras.reset_pending = true;
    }
    if explode {
        let missile = &world.mobys[id];
        let at = missile.pos;
        let damage = missile.pv_f(DAMAGE);
        ctx.host.play_sound(missile, 1, 0);
        let targets = world.sphere_hit_list(ctx.scene, at, 4.0, 0x10, Some(id), None);
        world.knock_hits(damage, 2.0, 1.0, id, at, &targets, ctx.hero_moby, 0x83_0000, 2, 3);
        blast::smoke_burst(world, ctx, 1.2, 9.0, Some(id), at, 0);
    }
    world.delete(id);
}
