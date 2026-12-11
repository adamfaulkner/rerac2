//! Local map page (the level's pause-map widget). The ship's planet selector runs separately.

use std::{path::Path, sync::OnceLock};

use bevy::prelude::{Assets, Image, Quat, Vec3};
use rc_formats::disc::{level_map::{self, MapFile, Placement, SIDE}, toc::Toc};
use rc_game::{
    game::GameState,
    gui::{self, Quad, Tex},
    hero::Hero,
    level_map::Exploration,
    pad::{button, PadState},
};

pub(crate) const OPEN: u32 = button::SELECT | button::R3;
const CLOSE: u32 = OPEN | button::START | button::TRIANGLE;
const MAP_O_MATIC: usize = 5;
const ORIGIN: [f32; 2] = [36.0, 48.0];
const END: [f32; 2] = [476.0, 376.0];
const START_ZOOM: f32 = 0.65;
const TITLE: f32 = 19.0;

// The one-time fog rectangles (Aranos v1.01 0x1a99f0, 0x308538), with the corresponding
// visited bits in the existing save flags at 0x139654.
const SPECIAL_REVEALS: [[usize; 4]; 6] = [
    [180, 145, 100, 100], [256, 60, 64, 68], [256, 336, 128, 64],
    [256, 272, 128, 96], [256, 144, 128, 128], [300, 16, 128, 128],
];
const SPECIAL_REVEAL_FLAGS: usize = 0x9c;

/// The Array wraps around a sphere and has no matching flat map in the HUD WAD.
/// View its live geometry from outside the sphere while gameplay is paused.
pub(crate) struct ArrayOverview {
    center: Vec3,
    outward: Vec3,
    up: Vec3,
    distance: f32,
}

impl ArrayOverview {
    pub(crate) fn open(hero: &Hero) -> Self {
        let center = Vec3::from_array(hero.gravity.centre);
        let outward = (Vec3::from_array(hero.pos) - center).try_normalize().unwrap_or(Vec3::Z);
        let up = Vec3::from_array(hero.rows[0]);
        Self {
            center,
            outward,
            up: (up - outward * up.dot(outward)).try_normalize().unwrap_or_else(|| outward.any_orthonormal_vector()),
            distance: 150.0,
        }
    }

    pub(crate) fn update(&mut self, pad: &PadState) -> bool {
        if pad.pressed & CLOSE != 0 { return false; }
        let turn = Quat::from_axis_angle(self.up, 0.025 * pad.lx.to_f32())
            * Quat::from_axis_angle(self.outward.cross(self.up), 0.025 * pad.ly.to_f32());
        self.outward = (turn * self.outward).normalize();
        let up = turn * self.up;
        self.up = (up - self.outward * up.dot(self.outward)).normalize();
        self.distance = (self.distance * (1.0 + 0.018 * pad.ry.to_f32())).clamp(96.0, 240.0);
        true
    }

    pub(crate) fn view(&self) -> rc_game::camera::CameraView {
        use rc_game::ps2v::Pf;
        let unpack = |v: Vec3| [Pf::f(v.x), Pf::f(v.y), Pf::f(v.z), Pf::ZERO];
        let forward = -self.outward;
        rc_game::camera::CameraView {
            pos: unpack(self.center + self.outward * self.distance),
            rows: [unpack(forward), unpack(self.up.cross(forward)), unpack(self.up)],
            euler: [Pf::ZERO; 4],
            class: 0,
            flyby_phase: 0,
        }
    }

    pub(crate) fn draw(assets: &rc_game::front_end::Assets, quads: &mut Vec<Quad>) {
        map_label(assets, quads, b"Jamming Array", TITLE);
        map_label(assets, quads, b"L Stick: Rotate   R Stick: Zoom   Select: Close", 387.0);
    }
}

fn map_label(assets: &rc_game::front_end::Assets, quads: &mut Vec<Quad>, bytes: &[u8], y: f32) {
    let glyphs = &assets.glyphs;
    let width = gui::text_width(glyphs, bytes, 1.0);
    let x = (gui::SCREEN_W - width as f32) * 0.5;
    gui::text(quads, glyphs, 1, bytes, x, y, 1.0, [210, 230, 255, 0x80]);
}

pub(crate) struct LocalMap {
    exploration: Exploration,
    placement: [Placement; 2],
    alternate: bool,
    pub(crate) visible: bool,
    save_dirty: bool,
    texture_dirty: bool,
    center: [f32; 2],
    zoom: f32,
}

fn file(root: &Path, level: usize, alternate: bool) -> anyhow::Result<Option<MapFile>> {
    let header = crate::disc_source::read(root, "RC2.HDR")?;
    let Some(part) = Toc::parse(&header)?.planet_picture(level, alternate)? else { return Ok(None) };
    let raw = crate::disc_source::read_range(root, "G/HUD.WAD", part.bytes())?;
    Ok(Some(MapFile::parse(&raw)?))
}

fn placement(root: &Path, level: usize) -> anyhow::Result<[Placement; 2]> {
    static TABLE: OnceLock<[[Placement; 2]; level_map::PLACEMENT_LEVELS]> = OnceLock::new();
    if let Some(table) = TABLE.get() { return Ok(table[level]); }
    let aranos = crate::level_wad::overlay(root, 0)?;
    let table = level_map::placements(&aranos, crate::disc_source::boot_revision())?;
    let _ = TABLE.set(table);
    Ok(table[level])
}

fn owns_alternate(game: &GameState) -> bool {
    game.items.get(MAP_O_MATIC).is_some_and(|&item| item != 0)
}

impl LocalMap {
    pub(crate) fn load(game: &GameState) -> anyhow::Result<Option<Self>> {
        // Aranos disables its own map widget (v1.01 0x306724). Rows above level 20 contain globe data only as far as
        // the original map widget is concerned (0x306a34). Empty TOC rows cover space fights and the museum.
        if !(1..level_map::PLACEMENT_LEVELS as i32).contains(&game.level) { return Ok(None) }
        let level = game.level as usize;
        let root = crate::level_load::extracted_root();
        let alternate = owns_alternate(game);
        let Some(file) = file(&root, level, alternate)? else { return Ok(None) };
        let placement = placement(&root, level)?;
        let exploration = Exploration::new(file, game.map_masks[level].as_deref());
        Ok(Some(Self {
            exploration, placement, alternate,
            visible: false, save_dirty: false, texture_dirty: true,
            center: [SIDE as f32 / 2.0; 2], zoom: START_ZOOM,
        }))
    }

    fn placement(&self, game: &GameState) -> Placement {
        self.placement[(game.variant & 1) as usize]
    }

    pub(crate) fn explore(&mut self, game: &mut GameState, hero: &Hero) {
        let special = match game.level {
            2 if game.arena_on => Some(0),
            11 if game.arena_on => Some(1),
            7 if hero.ground_moby.is_some() && (0x11d9..=0x11dc).contains(&hero.ground_class) => {
                Some(2 + (hero.ground_class - 0x11d9) as usize)
            }
            _ => None,
        };
        let mut changed = false;
        if let Some(i) = special {
            let flags = &mut game.flags[SPECIAL_REVEAL_FLAGS];
            if *flags & (1 << i) != 0 {
                if i >= 2 { return; }
            } else {
                *flags |= 1 << i;
                changed = self.exploration.reveal_rectangle(SPECIAL_REVEALS[i]);
            }
        }
        let point = self.placement(game).pixel([hero.pos[0], hero.pos[1]]);
        if self.exploration.reveal(point) || changed {
            self.save_dirty = true;
            self.texture_dirty = true;
        }
    }

    pub(crate) fn save(&mut self, game: &mut GameState) {
        if self.save_dirty {
            game.map_masks[game.level as usize] = Some(self.exploration.pack());
            self.save_dirty = false;
        }
    }

    pub(crate) fn open(&mut self, game: &mut GameState, hero: &Hero, ticks: u64, trace: bool) {
        let alternate = owns_alternate(game);
        if alternate != self.alternate {
            match file(&crate::level_load::extracted_root(), game.level as usize, alternate) {
                Ok(Some(file)) => {
                    self.exploration.file = file;
                    self.alternate = alternate;
                    self.texture_dirty = true;
                }
                Ok(None) => {}
                Err(e) => eprintln!("play: alternate local map ({e:#})"),
            }
        }
        self.explore(game, hero);
        let pixel = self.placement(game).pixel([hero.pos[0], hero.pos[1]]);
        self.center = pixel;
        self.clamp_view();
        self.visible = true;
        if trace {
            let fog = self.exploration.mask().iter().map(|b| b.count_ones()).sum::<u32>();
            println!("play: local map open tick {ticks}, level {}, map pixel ({:.1}, {:.1}), {fog} fogged pixels", game.level, pixel[0], pixel[1]);
        }
    }

    pub(crate) fn update(&mut self, pad: &PadState) {
        if pad.pressed & CLOSE != 0 {
            self.visible = false;
            return;
        }
        self.zoom = (self.zoom * (1.0 - 0.02 * pad.ry.to_f32())).clamp(START_ZOOM, 4.0);
        self.center[0] += 2.85 * pad.lx.to_f32() / self.zoom;
        self.center[1] += 2.85 * pad.ly.to_f32() / self.zoom;
        self.clamp_view();
    }

    fn clamp_view(&mut self) {
        for (i, center) in self.center.iter_mut().enumerate() {
            let margin = ((END[i] - ORIGIN[i]) / (2.0 * self.zoom)).min(SIDE as f32 / 2.0);
            *center = center.clamp(margin, SIDE as f32 - margin);
        }
    }

    pub(crate) fn upload(&mut self, layer: &crate::hud_render::Layer, images: &mut Assets<Image>, slot: usize, palette: Option<&[u8; 1024]>) {
        if std::mem::take(&mut self.texture_dirty) {
            let texture = self.exploration.file.picture(self.exploration.mask(), palette);
            layer.write(images, slot, &texture.rgba);
        }
    }

    pub(crate) fn draw(&self, game: &GameState, hero: &Hero, hud: &MapHud<'_>, quads: &mut Vec<Quad>) {
        let mirror = game.cheat(rc_game::cheats::cheat::MIRROR);
        let screen_center: [f32; 2] = std::array::from_fn(|i| (ORIGIN[i] + END[i]) / 2.0);
        let map_to_screen = |pixel: [f32; 2]| {
            let [mut x, y] = std::array::from_fn(|i| screen_center[i] + (pixel[i] - self.center[i]) * self.zoom);
            if mirror { x = gui::SCREEN_W - x; }
            [x, y]
        };

        gui::fill(quads, [0, 0, 0, 0x65]);
        let rect = |a: [f32; 2], b: [f32; 2], rgba| Quad {
            pos: [a, [b[0], a[1]], [a[0], b[1]], b], uv: [[0.0; 2]; 4], tex: Tex::None, rgba,
        };
        quads.push(rect(ORIGIN.map(|v| v - 1.0), END.map(|v| v + 1.0), [75, 105, 145, 0x80]));
        quads.push(rect(ORIGIN, END, [7, 17, 33, 0x80]));

        let a = map_to_screen([0.0; 2]);
        let b = map_to_screen([SIDE as f32; 2]);
        let lo: [f32; 2] = std::array::from_fn(|i| a[i].min(b[i]).max(ORIGIN[i]));
        let hi: [f32; 2] = std::array::from_fn(|i| a[i].max(b[i]).min(END[i]));
        let uv = |p: [f32; 2]| std::array::from_fn(|i| SIDE as f32 * (p[i] - a[i]) / (b[i] - a[i]));
        let pos = [lo, [hi[0], lo[1]], [lo[0], hi[1]], hi];
        quads.push(Quad { pos, uv: pos.map(uv), tex: Tex::Slot(hud.picture), rgba: [0x80; 4] });

        let placement = self.placement(game);
        let player = map_to_screen(placement.pixel([hero.pos[0], hero.pos[1]]));
        if (0..2).all(|i| (ORIGIN[i] + 12.0..=END[i] - 12.0).contains(&player[i])) {
            let (dy, dx) = hero.rot[2].sin_cos();
            let [mut x, y] = placement.direction([dx, dy]);
            if mirror { x = -x; }
            let length = x.hypot(y);
            let (sin, cos) = (x / length, -y / length);
            let transform = |[x, y]: [f32; 2]| [player[0] + cos * x - sin * y, player[1] + sin * x + cos * y];
            if let Some((slot, [w, h])) = hud.arrow {
                quads.push(Quad {
                    pos: [[-10.0, -10.0], [10.0, -10.0], [-10.0, 10.0], [10.0, 10.0]].map(transform),
                    uv: [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]], tex: Tex::Slot(slot), rgba: [0x80; 4],
                });
            }
        }
        let title = hud.assets.strings.get(rc_game::travel::PLANETS[game.level as usize].0 as u32);
        map_label(hud.assets, quads, title, TITLE);
        map_label(hud.assets, quads, b"Left Stick: Pan     Right Stick: Zoom     Select / R3: Close", 387.0);
    }
}

pub(crate) struct MapHud<'a> {
    pub(crate) assets: &'a rc_game::front_end::Assets,
    pub(crate) picture: usize,
    pub(crate) arrow: Option<(usize, [f32; 2])>,
}
