//! The class updates the port has, by o_class: the level's update table (L00 `0x2a2e80`, records `{o_class,
//! update, 0x2a3978}` up to o_class −1, written to the slot table `0x1da240` by `0x32e1f8`) as Rust ports.

pub mod arena;
pub mod level04;
pub mod level05;
pub mod level06;
pub mod level07;
pub mod level08;
pub mod level09;
pub mod level10;
pub mod level11;
pub mod level12;
pub mod level13;
pub mod level14;
pub mod level15;
pub mod level16;
pub mod level17;
pub mod level18;
pub mod level19;
pub mod level20;
pub mod level21;
pub mod level22;
pub mod level23;
pub mod level26;
pub mod beam;
pub mod area_switch;
pub mod beast;
pub mod blitz;
pub mod blitz_mega;
pub mod bomb_glove;
pub mod decoy_glove;
pub mod tesla_claw;
pub mod visibomb;
pub mod bouncer;
pub mod bolt;
pub mod button;
pub mod strands;
pub mod bosses;
pub mod carriers;
pub mod chopper;
pub mod chute;
pub mod crate_;
pub mod critter;
pub mod dropship;
pub mod dynamo;
pub mod electrolyzer;
pub mod flower;
pub mod flyer;
pub mod debris;
pub mod enemies;
pub mod explosion;
pub mod ferry;
pub mod fighters;
pub mod flash;
pub mod flock;
pub mod gate;
pub mod gravity_bomb;
pub mod hoverbomb;
pub mod hypnomatic;
pub mod keeper;
pub mod lancer;
pub mod heavy_shot;
pub mod lava_gun;
pub mod meteor;
pub mod pulse_rifle;
pub mod ray;
pub mod seeker;
pub mod leaper;
pub mod oozla;
pub mod light;
pub mod look_targets;
pub mod nanotech;
pub mod pickup;
pub mod platinum;
pub mod death_fade;
pub mod props;
pub mod race;
pub mod space;
pub mod spitter;
pub mod shield;
pub mod shot;
pub mod smash;
pub mod spawn_point;
pub mod spiderbot;
pub mod spiderbot_plus;
pub mod swimmer;
pub mod swingshot;
pub mod synthenoid;
pub mod teleport;
pub mod trooper;
pub mod thermanator;
pub mod tie_lights;
pub mod telepad;
pub mod museum_pad;
pub mod maktar;
pub mod maktar_hints;
pub mod maktar_pads;
pub mod minirocket;
pub mod megarocket;
pub mod ryno;
pub mod plasma_coil;
pub mod plasma_storm;
pub mod synthenoid_bomb;
pub mod shield_zap;
pub mod zapper;
pub mod black_sheep;
pub mod mini_nuke;
pub mod swamp_monster;
pub mod tractor;
pub mod thugs;
pub mod bounce_pad;
pub mod barrier;
pub mod vaporizer;
pub mod turret;
pub mod vendor;
pub mod weather;
pub mod wrench;
pub mod zodiac;
// The class updates several levels share (out of the level modules).
pub mod beacon;
pub mod blaster_shot;
pub mod breakables;
pub mod capturable;
pub mod field_gate;
pub mod fireball;
pub mod gem_counter;
pub mod giant_body;
pub mod glider;
pub mod glow_pulse;
pub mod gunship;
pub mod gunship_bolt;
pub mod hit_targets;
pub mod hue_light;
pub mod kill_zone;
pub mod launcher;
pub mod lobber;
pub mod opponent_pointer;
pub mod orbit_shot;
pub mod pads;
pub mod pieces;
pub mod sinking_pit;
pub mod splash;
pub mod tex_scroll;
pub mod updraft;
pub mod arc_glow;
pub mod breeder;
pub mod fading_field;
pub mod floe;
pub mod glider_pad;
pub mod guide;
pub mod hover_pad;
pub mod hovership;
pub mod endako_a;
pub mod endako_a_enemies;
pub mod endako_b;
pub mod endako_clank;
pub mod endako_c;
pub mod endako_crane;
pub mod endako_d;
pub mod endako_boss;
pub mod mod_vendor;
pub mod ship_vendor;
pub mod hacker_panel;
pub mod sheep;
pub mod sheepinator;
// More class updates several levels share (out of levels 4, 11, 16, 17, 22).
pub mod asteroid_cluster;
pub mod electric_fence;
pub mod mortar;
pub mod orbit_debris;
pub mod orbit_pickups;
pub mod planetoid;
pub mod thrown_rock;
pub mod tie_wave;
#[cfg(test)]
mod update_audit;

use super::UpdateFn;

/// The port of `o_class`'s update (`None`: not ported, the moby gets mode 2 like a class without one).
/// The ported classes without a model that are only created at run time (the space fights' laser, the teleport-in
/// carrier: its model-less update, `0x315530`'s table `0x1ddfa0`, is in 18 overlays from level 2 to 21, not Aranos's,
/// where none of its callers runs; the big explosion 0x0d4e, L02's record `0x2a69ec`), added to every level's class table
/// as the overlay's table holds them.
/// The Spiderbot 0x0b58 is listed for the levels whose class list lacks it (`0x315530` creates it without a model, hidden).
/// Endako's boss's shots (crate::moby::classes::endako_boss: the laser 0x09df, the tracer 0x0a72, the rocket 0x0b1b;
/// L03's update table `0x2a9604` holds them) are listed so too, for when the level's class list lacks their models.
/// The Blitz Gun's tracer 0x0d5e (L00 `lvl.vtbl` `0x2a360c`) has no model. The Mini-Nuke's bomb 0x0c07 and blast 0x0c06
/// (L00 `0x2a3450` / `0x2a3444`) are listed for the levels whose class list lacks them. The Pulse Rifle's shot 0x05d6
/// (L00 `lvl.vtbl`) has no model: its smoke and beams are its draw's.
/// The upgraded Spiderbot 0x0e79 and its shot 0x0eaa and shell 0x0eab (L00 `lvl.vtbl`) are listed for the levels whose
/// class list lacks them. The upgraded Blitz's tracer 0x0d9c and the beam 0x0dc1 have no model. The Synthenoids' shot
/// 0x0cbb (L00 `lvl.vtbl`) is listed for the levels whose class list lacks it. The upgraded Mini-Turret's plasma shot
/// 0x0a82 (L00 `lvl.vtbl` `0x3cadc0`) is listed so too. The Vaporizer's shot 0x0cf7 has no model: its trail, beam and smoke
/// are its draw's.
/// The Plasma Coil's ball 0x0a9b (L00 `lvl.vtbl` `0x3cbb78`) is listed for the levels whose class list lacks it: its look
/// is its draw's. The Shield Charger's shield 0x0a5c (`0x3c51d8`) has no model (`GADGET.WAD` has none): its look is its
/// draw's. The Zodiac's lightning 0x139e (L00 `lvl.vtbl` `0x4185a8`) has no model: its arcs are its draw's. The Plasma
/// Storm's storm 0x09a9 (`0x3bc078`) is listed for the levels whose class list lacks it: its look is its draw's. The
/// upgraded Synthenoids' drone 0x0b02 and bomb 0x0cf3 (L00 `lvl.vtbl` `0x3d5e70` / `0x3f56b0`) are listed so too. The
/// upgraded Shield Charger's shield 0x1192 (`0x3c51d8`) and its zap 0x1195 (`0x414628`) have no model: their looks are
/// their draws'. The Thermanator's shots 0x0bd8 / 0x0bd7 (L00 `lvl.vtbl` `0x3e2c28` / `0x3e16c0`) are listed for the
/// levels whose class list lacks them: their looks are their particles.
pub const CREATED_LOGIC: &[i16] = &[crate::ship::LASER_CLASS, teleport::CLASS, explosion::CLASS, spiderbot::BOT_CLASS, endako_boss::BEAM, endako_boss::TRACER, endako_boss::ROCKET, blitz::TRACER, gravity_bomb::MINI_BOMB, gravity_bomb::MINI_BLAST, pulse_rifle::SHOT, spiderbot::PLUS_BOT, spiderbot_plus::SHOT, spiderbot_plus::LOB, blitz::MEGA_TRACER, beam::CLASS, synthenoid::SHOT, turret::PLASMA, vaporizer::SHOT, plasma_coil::BALL, plasma_storm::BALL, synthenoid::PLUS_DRONE, synthenoid_bomb::CLASS, zodiac::EFFECT, shield::CLASS, shield::PLUS_CLASS, shield_zap::CLASS, level07::laser::CLASS, level07::boss::GLOW, level07::boss::BODY, thermanator::COLD, thermanator::HOT];

pub fn update_for(o_class: i16) -> Option<UpdateFn> {
    match o_class {
        0x47 => Some(wrench::update),
        // The trooper family (crate::moby::classes::trooper): Dobbo's and Yeedil's trooper (L09 `0x3fb510` = L20
        // `0x420938`) and the turrets' own update `func_L09_003F7158` — 0x0d0e (L09, L20), 0x114b (L12; in L22's and
        // L23's class tables too) and L18's stalker body 0x0f0b.
        trooper::CLASS => Some(trooper::update_0d0f),
        trooper::TURRET_CLASS | level12::trooper::TURRET_CLASS | level18::stalker::BODY => Some(trooper::update_turret),
        // The floor button (L00 `0x3b8de0`; placed on levels 6, 13 and 17).
        button::CLASS => Some(button::update_08a1),
        // The strand curtains (L06 `0x401b40` / `0x3e7268`; placed on levels 6, 13 and 17).
        strands::BARRIER => Some(strands::update_barrier),
        strands::FIELD => Some(strands::update_field),
        swimmer::CLASS => Some(swimmer::update),
        ray::CLASS => Some(ray::update),
        0x5d2 => Some(lancer::update),
        // The Heavy Lancer's hand (`0x3e5dc8` calls the Lancer's `0x3a8060`; crate::upgrades).
        lancer::HEAVY_CLASS => Some(lancer::update),
        bomb_glove::HAND => Some(bomb_glove::update_hand),
        bomb_glove::BOMB => Some(bomb_glove::update_bomb),
        decoy_glove::HAND => Some(decoy_glove::update_hand),
        decoy_glove::DECOY => Some(decoy_glove::update_decoy),
        tesla_claw::HAND => Some(tesla_claw::update),
        visibomb::HAND => Some(visibomb::update_hand),
        visibomb::MISSILE => Some(visibomb::update_missile),
        gravity_bomb::MINI_HAND => Some(gravity_bomb::update),
        gravity_bomb::MINI_BOMB => Some(gravity_bomb::update_bomb),
        gravity_bomb::MINI_BLAST => Some(gravity_bomb::update_mini_blast),
        gravity_bomb::HAND_CLASS => Some(gravity_bomb::update),
        gravity_bomb::BOMB_CLASS => Some(gravity_bomb::update_bomb),
        gravity_bomb::BLAST_CLASS => Some(gravity_bomb::update_blast),
        spiderbot::HAND_CLASS => Some(spiderbot::update_hand),
        spiderbot::BOT_CLASS => Some(spiderbot::update_bot),
        // The upgraded glove (`0x403ec8`) and its bot (`0x4010a0`): the same machines (crate::moby::classes::spiderbot).
        spiderbot::PLUS_HAND => Some(spiderbot::update_hand),
        spiderbot::PLUS_BOT => Some(spiderbot::update_bot),
        spiderbot_plus::SHOT => Some(spiderbot_plus::update_shot),
        spiderbot_plus::LOB => Some(spiderbot_plus::update_lob),
        chopper::HAND_CLASS | chopper::MEGA_CLASS => Some(chopper::update),
        chopper::BLADE => Some(chopper::update_blade),
        blitz::HAND_CLASS => Some(blitz::update),
        blitz::TRACER | blitz::MEGA_TRACER => Some(blitz::update_tracer),
        // The upgraded Blitz Gun (`0x3d3178`, rows 0x44 / 0x5b / 0x5c).
        blitz_mega::HAND_CLASS => Some(blitz_mega::update),
        beam::CLASS => Some(beam::update),
        pulse_rifle::HAND_CLASS => Some(pulse_rifle::update),
        pulse_rifle::SHOT => Some(pulse_rifle::update_shot),
        // The Vaporizer (`0x3e4e98`, rows 0x42 / 0x57 / 0x58) and its shot (`0x3f6368`).
        vaporizer::HAND_CLASS => Some(vaporizer::update),
        vaporizer::SHOT => Some(vaporizer::update_shot),
        seeker::HAND_CLASS => Some(seeker::update),
        // The upgraded Seeker Gun (`0x3f51f0`, rows 0x43 / 0x55 / 0x56).
        seeker::PLUS_CLASS => Some(seeker::update_plus),
        // 0x05d9: the record's shot class, which `lvl.vtbl` maps to the missile's update too (`0x3abb40`).
        seeker::MISSILE | 0x05d9 => Some(seeker::update_missile),
        minirocket::HAND_CLASS => Some(minirocket::update),
        // The Megarocket Cannon (`0x410ba0`, rows 0x45 / 0x63 / 0x64).
        megarocket::HAND_CLASS => Some(megarocket::update),
        minirocket::ROCKET => Some(minirocket::update_rocket),
        // The RYNO II (`0x3c9ed8`) and its missile (`0x40b9b0`).
        ryno::HAND_CLASS => Some(ryno::update),
        ryno::MISSILE => Some(ryno::update_missile),
        // The Zodiac (`0x40a358`) and its lightning (`0x4185a8`).
        zodiac::HAND_CLASS => Some(zodiac::update),
        zodiac::EFFECT => Some(zodiac::update_effect),
        // The Sheepinator (`0x3c76e0`; the challenge mode's row 0x6d too) and its sheep (`0x404338`).
        sheepinator::HAND_CLASS => Some(sheepinator::update),
        // The Hypnomatic (`0x3ba758`, every level): its beam hooks the capture's creatures (capturable).
        hypnomatic::HAND_CLASS => Some(hypnomatic::update),
        sheep::CLASS => Some(sheep::update),
        // The Plasma Coil (`0x3e9608`) and its ball (`0x3cbb78`).
        plasma_coil::HAND_CLASS => Some(plasma_coil::update),
        plasma_coil::BALL => Some(plasma_coil::update_ball),
        // The Plasma Storm (`0x3a2360`, rows 0x3e / 0x65 / 0x66) and its storm (`0x3bc078`).
        plasma_storm::HAND_CLASS => Some(plasma_storm::update),
        plasma_storm::BALL => Some(plasma_storm::update_ball),
        // The Hoverbomb Gun (`0x3c4860`) and its bomb (`0x3ab088`).
        hoverbomb::HAND_CLASS => Some(hoverbomb::update),
        // The Tetrabomb Gun (`0x3ff9c8`, rows 0x46 / 0x67 / 0x68).
        hoverbomb::TETRA_HAND => Some(hoverbomb::update_tetra),
        hoverbomb::BOMB => Some(hoverbomb::update_bomb),
        // The Shield Charger's shield (`0x3c51d8`).
        // The upgraded shield 0x1192 runs the same update (rows 0x4d / 0x6b / 0x6c), its zaps `0x414628`.
        shield::CLASS | shield::PLUS_CLASS => Some(shield::update),
        shield_zap::CLASS => Some(shield_zap::update),
        zapper::ZAP => Some(zapper::update),
        sheepinator::BLACK_CLASS => Some(sheepinator::update),
        black_sheep::CLASS => Some(black_sheep::update),
        lava_gun::HAND_CLASS => Some(lava_gun::update),
        // The Thermanator (`0x4105a8`) and its cold and hot shots (`0x3e2c28` / `0x3e16c0`).
        thermanator::HAND_CLASS => Some(thermanator::update),
        thermanator::COLD => Some(thermanator::update_cold),
        thermanator::HOT => Some(thermanator::update_hot),
        // The Meteor Gun (`0x3eb9c0`, rows 0x3f / 0x5f / 0x60) and its meteor (`0x3dc568`).
        meteor::HAND_CLASS => Some(meteor::update_hand),
        meteor::METEOR => Some(meteor::update),
        bouncer::HAND_CLASS | bouncer::UPGRADED_HAND => Some(bouncer::update),
        bouncer::BOMB => Some(bouncer::update_bomb),
        bouncer::BOMBLET => Some(bouncer::update_bomblet),
        // The upgraded Synthenoids' drone (`0x3d5e70`, rows 0x3d / 0x5d / 0x5e) and its bomb (`0x3f56b0`).
        synthenoid::DRONE | synthenoid::PLUS_DRONE => Some(synthenoid::update),
        synthenoid_bomb::CLASS => Some(synthenoid_bomb::update),
        synthenoid::SHOT => Some(synthenoid::update_shot),
        turret::HAND_CLASS | turret::UP_HAND => Some(turret::update_hand),
        turret::TURRET | turret::UP_TURRET => Some(turret::update),
        turret::PLASMA => Some(turret::update_plasma),
        swingshot::HAND_CLASS => Some(swingshot::update),
        swingshot::HOOK_CLASS => Some(swingshot::update_hook),
        0xbfe => Some(shot::update),
        // The Heavy Lancer's shot (`0x420358`).
        heavy_shot::CLASS => Some(heavy_shot::update),
        flash::CLASS | flash::BOMB_CLASS => Some(flash::update),
        // The crates: bolt 500, nanotech 501 (0x1f5) and 512 (0x200), TNT 505, ammo 511 (one update, L00 `0x39c870`).
        500 | 501 | 505 | 511 | 512 => Some(crate_::update),
        13..=19 => Some(bolt::update),
        0x12f5 => Some(props::update_12f5),
        0x0c8b => Some(props::update_0c8b),
        0x0ac0 => Some(props::update_0ac0),
        0x099c => Some(enemies::update_099c),
        0x0b0a => Some(enemies::update_0b0a),
        0x0b0b => Some(enemies::update_0b0b),
        0x0b41 | 0x0b42 | 0x0b45 | 0x0b4d | 0x0b51 | 0x0b52 | 0x0b53 | 0x0c02 | 0x0c3f | 0x0dd1 | 0x0da3 | 0x0da1 => Some(props::update_stub),
        // The empty update (L00 `0x3e7760`, one function on every level).
        0x094e | 0x0969 | 0x0a29 | 0x0afc | 0x0b18 | 0x0b84 | 0x0ccb | 0x0d40 | 0x0d54 | 0x0e1b | 0x0e1c | 0x0f78 | 0x1101 | 0x11ed
        | 0x1354 => Some(props::update_empty),
        0x0f6e => Some(props::update_0f6e),
        0x0ddf => Some(props::update_0ddf),
        0x0a38 => Some(carriers::update_0a38),
        0x09c7 => Some(carriers::update_09c7),
        0x0c66 => Some(carriers::update_0c66),
        0x0ac1 => Some(props::update_0ac1),
        0x0ac2 => Some(props::update_0ac2),
        0x0aca => Some(props::update_0aca),
        0x0adb => Some(props::update_0adb),
        0x0ac4 => Some(props::update_0ac4),
        0x1330 => Some(props::update_1330),
        0x0f13 => Some(props::update_0f13),
        0x0ac9 | 0x0c0a..=0x0c0d | 0x0e01 | 0x0e02 => Some(props::update_wreck),
        0x0ac3 => Some(props::update_0ac3),
        0x0ac5 => Some(props::update_0ac5),
        0x0ac6 => Some(props::update_0ac6),
        0x0c4c => Some(props::update_0c4c),
        0x0c63 => Some(props::update_0c63),
        0x0c5c => Some(props::update_0c5c),
        0x0cda => Some(props::update_0cda),
        0x0ce9 => Some(tie_lights::update),
        0x0340 => Some(props::update_0340),
        0x0ac8 => Some(props::update_0ac8),
        0x0d1e => Some(props::update_0d1e),
        0x12f9 => Some(props::update_12f9),
        0x12fa | 0x1143 => Some(props::update_breakable),
        arena::SPAWNER => Some(arena::update_spawner),
        arena::PLATE => Some(arena::update_plate),
        arena::COLUMN => Some(arena::update_column),
        arena::LIFT => Some(arena::update_lift),
        arena::CROWD => Some(arena::update_crowd),
        arena::PROPS => Some(arena::update_props),
        fighters::MASTER => Some(arena::update_master),
        fighters::C3E => Some(fighters::update_0c3e),
        fighters::C3B => Some(fighters::update_0c3b),
        fighters::C9CA => Some(fighters::update_09ca),
        fighters::B22 => Some(fighters::update_0b22),
        fighters::SHIELD => Some(fighters::update_shield),
        bosses::C9F8 => Some(bosses::update_09f8),
        bosses::CA44 => Some(bosses::update_0a44),
        bosses::SHOT => Some(bosses::update_shot),
        0x0e93 => Some(maktar::update_0e93),
        maktar::NODE => Some(maktar::update_0c82),
        0x0c81 => Some(maktar::update_0c81),
        0x0ab0 => Some(maktar::update_0ab0),
        maktar::BOMB => Some(maktar::update_09c8),
        0x0c1b => Some(maktar::update_0c1b),
        0x0aa6 => Some(maktar::update_0aa6),
        0x0aa4 => Some(maktar::update_0aa4),
        0x12cf => Some(maktar::update_12cf),
        0x1259 => Some(maktar::update_1259),
        0x0a9c => Some(maktar::update_0a9c),
        keeper::CLASS => Some(keeper::update),
        keeper::SHOT | keeper::ROCKET => Some(keeper::update_shot),
        0x132d => Some(props::update_132d),
        0x0919 => Some(props::update_0919),
        0x0c8c => Some(props::update_0c8c),
        0x0325 => Some(spawn_point::update),
        0x02a7 => Some(chute::update),
        0x0ac7 => Some(gate::update),
        0x0c22 => Some(props::update_0c22),
        0x0102 => Some(area_switch::update),
        0x08fb => Some(oozla::update_08fb),
        0x0f14 => Some(oozla::update_0f14),
        0x0a6a | 0x0a6b | 0x0aa0 | 0x0aa1 => Some(oozla::update_mover),
        0x0c58 => Some(oozla::update_0c58),
        0x0e89 => Some(oozla::update_0e89),
        0x0578 => Some(weather::update),
        teleport::CLASS => Some(teleport::update),
        critter::CLASS | critter::TODANO => Some(critter::update),
        dropship::CLASS => Some(dropship::update),
        explosion::CLASS => Some(explosion::update),
        // Damosel's traffic (L18 `0x3fcb78`): 0x0d5c is in the flocks' class switches, but its update is the traffic's.
        level18::traffic::CAR | level18::traffic::RAM | 0x11cc | 0x0d5c => Some(level18::traffic::update_11cf),
        c if flock::CLASSES.contains(&c) => Some(flock::update),
        // The flock kills' skill point (L02 `0x38b3c0`, on levels 2, 3, 9, 13, 16, 18 and 20).
        0x12ca => Some(flock::update_12ca),
        0x0ca0 => Some(oozla::update_0ca0),
        0x046f => Some(oozla::update_046f),
        // The water surfaces (crate::water): the ocean about the camera and the liquid lids.
        c if crate::water::ocean::CLASSES.contains(&c) => Some(crate::water::ocean::update),
        c if crate::water::lid::CLASSES.contains(&c) => Some(crate::water::lid::update),
        c if crate::water::grid::CLASSES.contains(&c) => Some(crate::water::grid::update),
        c if crate::water::mesh::CLASSES.contains(&c) => crate::water::mesh::update_for(c),
        c if crate::water::ripple::CLASSES.contains(&c) => crate::water::ripple::update_for(c),
        crate::fx::fountain::CLASS | crate::fx::fountain::CLOCK => crate::fx::fountain::update_for(o_class),
        0x0a92 | 0x0a93 => Some(oozla::update_float),
        0x09a2 => Some(leaper::update),
        0x0b2b => Some(spitter::update),
        0x0a49 => Some(flyer::update),
        swamp_monster::CLASS => Some(swamp_monster::update),
        swamp_monster::TRANSPORTER => Some(swamp_monster::update_0e38),
        swamp_monster::BALL => Some(swamp_monster::update_ball),
        swamp_monster::REWARD => Some(swamp_monster::update_reward),
        0x09fc => Some(beast::update),
        0x0a53 => Some(oozla::update_0a53),
        0x0a56 => Some(oozla::update_0a56),
        0x0a8d => Some(flower::update_arm),
        0x0a8e => Some(flower::update_core),
        0x0b1a => Some(flower::update_0b1a),
        0x0cb5 => Some(oozla::update_0cb5),
        0x0936 | 0x08fa | 0x0a00 => Some(oozla::update_dynamo_platform),
        0x0aae => Some(oozla::update_0aae),
        0x0a1e => Some(oozla::update_0a1e),
        0x0a9d | 0x0aa7 => Some(oozla::update_gate),
        0x0a9e | 0x0a9f => Some(oozla::update_sent),
        0x0a95 => Some(oozla::update_0a95),
        0x0ace => Some(oozla::update_0ace),
        0x061c => Some(oozla::update_061c),
        0x0a7b => Some(oozla::update_0a7b),
        0x0f02 | 0x0f08 | 0x0f2e | 0x0f33 => Some(smash::update),
        0x0f32 => Some(smash::update_0f32),
        0x0af7 => Some(smash::update_0af7),
        0x10ef => Some(smash::update_10ef),
        0x10fa => Some(smash::update_10fa),
        0x12dc => Some(smash::update_12dc),
        0x0a26 => Some(smash::update_0a26),
        0x0a27 | 0x0a28 => Some(smash::update_plant_piece),
        0x0fa0 => Some(oozla::update_0fa0),
        0x0ab3 => Some(oozla::update_0ab3),
        0x0b07 => Some(oozla::update_0b07),
        0x0b21 => Some(oozla::update_0b21),
        0x02e1 => Some(oozla::update_02e1),
        0x0c23 => Some(oozla::update_0c23),
        0x0af0 => Some(oozla::update_0af0),
        platinum::CLASS => Some(platinum::update),
        death_fade::CLASS => Some(death_fade::update),
        0x0825 => Some(dynamo::update),
        0x00bc => Some(tractor::update),
        0x0acb | 0x0acc | 0x0e2a => Some(tractor::update_box),
        0x0af3 => Some(maktar::update_0af3),
        0x0e9c => Some(maktar::update_0e9c),
        0x0c24 => Some(maktar_hints::update_0c24),
        maktar_pads::CRITTER => Some(maktar_pads::update_critter),
        maktar_pads::PAD => Some(maktar_pads::update_pad),
        0x0b25 => Some(maktar::update_0b25),
        0x0aaf => Some(maktar::update_0aaf),
        0x0873 => Some(maktar::update_0873),
        0x0a24 => Some(maktar::update_0a24),
        0x0a55 => Some(maktar::update_0a55),
        electrolyzer::CLASS => Some(electrolyzer::update),
        hacker_panel::CLASS => Some(hacker_panel::update),
        0x0a4b => Some(maktar::update_0a4b),
        0x0adf => Some(maktar::update_0adf),
        0x0aab | 0x0aac => Some(maktar::update_0aab),
        0x0d0d => Some(maktar::update_0d0d),
        0x0c51 => Some(maktar::update_0c51),
        0x0bf6 => Some(maktar::update_0bf6),
        0x0c8f => Some(maktar::update_0c8f),
        0x0a57 => Some(maktar::update_0a57),
        telepad::CLASS => Some(telepad::update),
        museum_pad::CLASS => Some(museum_pad::update),
        crate::ship::LASER_CLASS => Some(crate::ship::update_laser),
        space::FIGHTER | space::GUNSHIP => Some(space::update_fighter),
        crate::ship::MISSION_CLASS => Some(crate::ship::update_mission),
        space::FIELD => Some(space::update_field),
        0x0953..=0x0956 | 0x0971 => Some(space::update_asteroid),
        // 0x1161: the upgraded missile, the same update (`0x3caae8`'s class with the upgrade; the port makes none).
        crate::ship::MISSILE_CLASS | 0x1161 => Some(crate::ship::update_missile),
        space::SHIELD_PICKUP | space::BOLT_PICKUP => Some(space::update_pickup),
        // The space levels' gate race (5, 10, 15): its gates (`0x426508`) and platinum bolt (`0x42db38`).
        space::gate::CLASS => Some(space::gate::update),
        space::platinum::CLASS => Some(space::platinum::update),
        // The escort (L05, L10, L15) and Hrugis's wingman, Gorn's too (L10, L15; its numbers level10::ships's).
        space::escort::CLASS => Some(space::escort::update),
        level10::ships::WINGMAN => Some(space::update_fighter),
        // 0x0ae0: a placed pickup (L25 `0x3da5f8`, 1 placed), the same update.
        pickup::CLASS | 0x0ae0 => Some(pickup::update),
        nanotech::CLASS => Some(nanotech::update),
        crate::vendor::CLASS => Some(vendor::update),
        // Endako (endakoA).
        0x09b2 => Some(endako_a::update_09b2),
        // Level 21's 0x1345 (L21 `0x4191d8`) is the same code.
        0x09a3 | 0x09a4 | 0x09a6 | 0x1345 => Some(endako_a::update_barrier),
        0x02f6 | endako_a::HOOK_NODE => Some(endako_a::update_swing_node),
        0x09b6 => Some(endako_a::update_09b6),
        0x0979 => Some(endako_a::update_0979),
        0x0994 => Some(endako_a::update_0994),
        0x09ff => Some(endako_a::update_09ff),
        0x09b1 => Some(endako_a::update_09b1),
        0x0985 => Some(endako_a::update_0985),
        0x0995 => Some(endako_a::update_0995),
        endako_a_enemies::CLASS => Some(endako_a_enemies::update),
        // Endako (endakoB).
        0x0c25 => Some(endako_b::update_0c25),
        0x0a08 => Some(endako_clank::update_0a08),
        endako_clank::CLANK_CLASS => Some(endako_clank::update_0057),
        0x0982 | 0x0983 | 0x0bf5 => Some(endako_b::update_lift),
        0x0e87 | 0x0961 => Some(endako_b::update_0e87),
        0x097a => Some(endako_b::update_097a),
        0x097b => Some(endako_b::update_097b),
        0x0f16 => Some(endako_b::update_0f16),
        0x0944 => Some(endako_c::update_0944),
        0x1304 => Some(endako_b::update_1304),
        0x0ef9 => Some(endako_b::update_0ef9),
        0x099d => Some(endako_b::update_099d),
        0x0a0a => Some(endako_b::update_0a0a),
        0x0a0b => Some(endako_b::update_0a0b),
        0x11e7 => Some(endako_b::update_11e7),
        0x11c4 => Some(endako_b::update_11c4),
        0x12ea => Some(endako_b::update_12ea),
        mod_vendor::CLASS => Some(mod_vendor::update),
        mod_vendor::MACHINE => Some(mod_vendor::update_machine),
        // The ship shack's (L24 `0x37ae10`).
        ship_vendor::CLASS => Some(ship_vendor::update_1309),
        // Endako (endakoC).
        endako_c::SENTRY => Some(endako_c::update_0ffd),
        endako_c::FLAMER => Some(endako_c::update_0ffc),
        endako_c::MINE => Some(endako_c::update_0b23),
        endako_crane::PANEL => Some(endako_crane::update_0949),
        endako_crane::CRANE => Some(endako_crane::update_094a),
        endako_crane::BOX | endako_crane::BOMB | endako_crane::BOX_094C => Some(endako_crane::update_box),
        endako_crane::WALL => Some(endako_crane::update_10f6),
        // Endako's boss.
        endako_boss::CLASS => Some(endako_boss::update),
        endako_boss::TRACER => Some(endako_boss::update_tracer),
        endako_boss::BEAM => Some(endako_boss::update_beam),
        // Endako (endakoD).
        0x0f37 => Some(endako_d::update_0f37),
        0x0f3e => Some(endako_d::update_0f3e),
        0x0f38 => Some(endako_d::update_0f38),
        endako_d::ROBOT_93C | endako_d::ROBOT_940 | endako_d::ROBOT_964 | endako_d::ROBOT_A59 => Some(endako_d::update_robot),
        endako_d::CAGE => Some(endako_d::update_cage),
        0x0972 => Some(endako_d::update_0972),
        endako_d::NETWORK => Some(endako_d::update_0f2d),
        // The Thugs-4-Less trooper (L13 `0x408480`, L16 `0x3f6f50`) and its shot (L13 `0x40edb0`, L16 `0x3fd880`).
        thugs::CLASS => Some(thugs::update_0ea3),
        thugs::SHOT => Some(thugs::update_0ea7),
        // The heavy trooper (L13 `0x40bc88`, L16 `0x3fa758`).
        thugs::HEAVY => Some(thugs::update_0ea4),
        // The bounce pads: Snivelak's (L16 `0x40d2f8`, L17 `0x417c30`) and the planets' (L22 `0x3cacc8`, L26 `0x3bc9f0`).
        bounce_pad::PAD => Some(bounce_pad::update_0f05),
        bounce_pad::PLANET_PAD => Some(bounce_pad::update_09b9),
        // The barrier (L13 `0x420d98`, L16 `0x41a6e0`).
        barrier::CLASS => Some(barrier::update_112e),
        // The ferry (L06 `0x3e5460`, L09 `0x3a0038`, L11 `0x3b7340`, L13 `0x3ac360`, L18 `0x3c00f8`).
        ferry::CLASS => Some(ferry::update),
        // The camera's look target on Tabora's hovership levels (L08 `0x3d4e48`, L19 `0x3c1660`, museum `0x3c09d0`).
        look_targets::CLASS => Some(look_targets::update_0970),
        // The launcher (L04 `0x3ef548`; L06 `0x40a4c8`, where 0x0a50 runs it) and its carrier (L04, L06, L07, L12).
        launcher::CLASS | 0x0a50 => Some(launcher::update_0a58),
        launcher::CARRIER => Some(launcher::update_0e44),
        // The breakables several levels share (L04 / L20, L09 / L12, L13 / the museum).
        0x1293 => Some(breakables::update_1293),
        0x0852 | 0x0884 => Some(breakables::update_0852),
        0x130b => Some(breakables::update_130b),
        0x130f => Some(breakables::update_130f),
        // The beacons (L04, L11) and the colour-cycling light (L04, L06, L07, L12, L13).
        0x0a99 => Some(beacon::update_0a99),
        0x0ab8 => Some(beacon::update_0ab8),
        0x0cfd => Some(hue_light::update_0cfd),
        // The splash (L00 `0x39f9e0`, every level's table but level 1's) and the field gate (L06, L13, L17).
        splash::CLASS => Some(splash::update),
        field_gate::CLASS => Some(field_gate::update_031a),
        // The area switch by areas (L06 `0x4462a8` and nine more levels).
        0x0dda => Some(area_switch::update_0dda),
        // The fireball (L00 `0x3e0b90`; levels 6, 7, 11 and 14 make it).
        fireball::SHOT => Some(fireball::update_0b7f),
        // Ratchet's glider (L08, L09, L19) and the crystals' / moonstones' counter (L08, L19).
        glider::CLASS => Some(glider::update_0905),
        gem_counter::CLASS => Some(gem_counter::update_09f3),
        // The gunship and its bolt (L09, L20).
        gunship::CLASS => Some(gunship::update_0cbc),
        gunship_bolt::CLASS => Some(gunship_bolt::update_05de),
        // The pads (L09, L13; L09, L18, L22) and the texture scroller (L09, L16).
        pads::PAD => Some(pads::update_0efc),
        pads::LAUNCH_PAD => Some(pads::update_0e80),
        tex_scroll::CLASS => Some(tex_scroll::update_0d06),
        // The updraft pad (L11, L13, L14, L17) and its drain (L11, L13).
        0x08e2 => Some(updraft::update_08e2),
        0x123a => Some(updraft::update_123a),
        // The glow pulser (L12, the museum).
        0x115f => Some(glow_pulse::update_115f),
        // The thrown pieces (L00 `0x3de708`, twelve levels) and the blaster shot (L09, L12, L20, L22, L23).
        c if pieces::CLASSES.contains(&c) => Some(pieces::update_0d66),
        blaster_shot::CLASS => Some(blaster_shot::update_03a6),
        // The kill cuboids (L13, L14, L20) and the targets (L13, L14, L16).
        0x040f => Some(kill_zone::update_040f),
        0x0c86 => Some(hit_targets::update_0c86),
        0x0c87 => Some(hit_targets::update_0c87),
        // The sinking pit and its corners (L14, L19).
        sinking_pit::CLASS => Some(sinking_pit::update_135f),
        sinking_pit::CORNER => Some(sinking_pit::update_1130),
        // The lobber (L12, L17) and its glob (L12, L13, L16, L17).
        lobber::CLASS => Some(lobber::update_0bbf),
        lobber::SHOT => Some(lobber::update_0ea5),
        // The Hypnomatic's creatures and their shot (L18, L19, L20).
        capturable::BITER | capturable::GUNNER => Some(capturable::update),
        capturable::SHOT => Some(capturable::update_1263),
        // The orbits' (L22, L23): Giant Clank's body, the opponent's pointer, the drones' / turret's shot.
        giant_body::BODY => Some(giant_body::update_027d),
        opponent_pointer::CLASS => Some(opponent_pointer::update_0d55),
        level22::drone::SHOT | level23::shots::TURRET => Some(orbit_shot::update_0f5d),
        // The orbits' debris (0x0aa9 / 0x1213 one update; 0x0dce, 0x0cb6 Dobbo orbit's), asteroid clusters and pickups.
        orbit_debris::ROCK | orbit_debris::ROCK_B | orbit_debris::ICE => Some(orbit_debris::update_rock),
        orbit_debris::DUST => Some(orbit_debris::update_0cb6),
        asteroid_cluster::CLUSTER => Some(asteroid_cluster::update),
        orbit_pickups::HEALTH | orbit_pickups::GUN | orbit_pickups::SPECIAL => Some(orbit_pickups::update),
        // The thrown rocks (L16, L22, L23), the tie wave (L04, L06, L09, L12, L13, L14, L16, L17), the electric fence
        // (L11, L13) and the mortar (L08, L17).
        thrown_rock::CLASS => Some(thrown_rock::update_0a80),
        tie_wave::CLASS => Some(tie_wave::update),
        electric_fence::CLASS => Some(electric_fence::update),
        mortar::CLASS => Some(mortar::update_0c1a),
        // The hovership and its raritanium (L08, L19), the glider's launch pad (L08, L09, L19).
        hovership::HOVERSHIP => Some(hovership::update_0eef),
        hovership::RARITANIUM => Some(hovership::update_099a),
        glider_pad::CLASS => Some(glider_pad::update_0988),
        // The hover pad (L09, L12) and the launcher's guide (L12, L13).
        hover_pad::CLASS => Some(hover_pad::update_0e84),
        guide::CLASS => Some(guide::update_0fec),
        // The breeding critter and the step pad (L18, L19, L20); the arc glow (L18, L20).
        breeder::CLASS => Some(breeder::update_0b69),
        pads::STEP_PAD => Some(pads::update_0ed0),
        arc_glow::CLASS => Some(arc_glow::update_1212),
        // The movers: the floating platform (L19 0x0f4b, L20 0x1257) and the scenery (L19 0x0edb / 0x1146, L18 0x10ed).
        floe::CLASS | 0x1257 => Some(floe::update_0f4b),
        floe::MOVER | floe::MOVER_B | floe::SOUNDED => Some(floe::update_0edb),
        // The fading field (L20 0x119b, L19 0x1204).
        fading_field::FIELD | fading_field::FIELD_L19 => Some(fading_field::update_119b),
        // The levels' own (their modules' lists).
        _ => race::update_for(o_class).or_else(|| level04::update_for(o_class)).or_else(|| level06::update_for(o_class)).or_else(|| level07::update_for(o_class)).or_else(|| level08::update_for(o_class)).or_else(|| level09::update_for(o_class)).or_else(|| level10::update_for(o_class)).or_else(|| level11::update_for(o_class)).or_else(|| level13::update_for(o_class)).or_else(|| level14::update_for(o_class)).or_else(|| level16::update_for(o_class)).or_else(|| level12::update_for(o_class)).or_else(|| level17::update_for(o_class)).or_else(|| level18::update_for(o_class)).or_else(|| level19::update_for(o_class)).or_else(|| level20::update_for(o_class)).or_else(|| level21::update_for(o_class)).or_else(|| level22::update_for(o_class)).or_else(|| level26::update_for(o_class)).or_else(|| level05::update_for(o_class)).or_else(|| level15::update_for(o_class)).or_else(|| level23::update_for(o_class)),
    }
}

/// The Swingshot's targets for the hero's searches: the nodes (class 0x2f6, `0x2c4098`: shown ones, mode 0x1000), the
/// hook nodes (0x323, `0x2c3e30`) and the pull targets (0x99d, `0x2c4340`), with their pvars `+0x68`.
pub(crate) fn swing_targets(w: &super::MobyWorld) -> [Vec<crate::hero::swing::Node>; 3] {
    let mut targets: [Vec<_>; 3] = Default::default();
    for (id, m) in w.mobys.iter().enumerate() {
        if m.state >= 0x80 { continue; }
        let group = match m.o_class {
            0x2f6 if m.mode & 0x1000 != 0 => 0,
            0x323 => 1,
            0x99d => 2,
            _ => continue,
        };
        let cap_override = m.pv_f(0x10);
        targets[group].push(crate::hero::swing::Node {
            id,
            pos: m.pos,
            busy: m.pv_i(0) != 0,
            radius: m.pv_f(4),
            kind: m.pv_f(8),
            range: m.pv_f(0x20),
            drawn: m.drawn != 0,
            hidden: m.mode & 1 != 0,
            cap: if cap_override != 0.0 { cap_override } else { m.pv_f(0xc) },
            spring: [m.pv_f(0x24), m.pv_f(0x28), m.pv_f(0x2c)],
            keep_yaw: m.pv_i(0x34) != 0,
            yaw: m.rot[2],
        });
    }
    targets
}
