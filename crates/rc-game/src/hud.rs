//! The in-game HUD's counters (L00, the GUI object `0x1a9054`): the bolt counter (part of the weapon / bolt panel,
//! `+0x376c8`, built by `0x442020`, updated by `0x443c08`, drawn by `0x444900`) and Ratchet's health (the "HudHeroXP"
//! widget, `+0x37ed0` = the panel's `+0x808`: `0x440ab0`, `0x441968`, `0x441a68`). They show for a while after a
//! change (`0x30d910(n)`: the bolt counter, n ticks; `0x30d9f8(n)`: the health) and fade in and out with the GUI's
//! animators. Screen units are the GUI's 512 × 416 (crate::gui).
//!
//! **Animators.** A *blend* (`0x4406c8`, stepped by `0x440878`) eases a parameter t between 0 and 1 at its speed
//! (0.0667 a tick) with the Hermite curve `0x445be8(t, 0, m0, m1, 1)` and writes the lerp of two keys into its
//! targets: a colour (`0x2f0000`, its own tangents), a size and a position. A *fader* (`0x440228`, stepped by
//! `0x4403d8`) runs t up or down through up to three keyed values (a colour or two floats).
//!
//! **Bolt counter** (`+0x194..+0x2a0`): the back and outline sprites 3 and 4 (their frame = the digit count − 1, at
//! most 6) at (498, 10), the count right-aligned at (440, 15) in scale 0.9 with a separator every three digits, the
//! icon 0x7567 (32 × 32) at (457, 15); shown by `0x443b80(n)` (the blends run forward), hidden when the timer runs
//! out (the blends run back).
//!
//! **Health** (at (147, 10)): pills in groups of four (quarter sprites mirrored into a ring, `0x441560`): filled
//! 0x1a / empty 0x19 up to 20 health (one row of five groups, 16.5 apart from (184, 29)), 0x1b / 0x18 above (rows of
//! ten); the back 0x11 and outline 0x12 sprites sized by the pill count (`0x441238`); a raised limit blinks the new
//! pills (180 ticks). Shown by `0x441d58(n)`. Below the pills, `0x441788` fills a 146×4 XP bar from the last
//! health upgrade's XP threshold to the next, until the health limit reaches 80.
//!
//! **Weapon** (the panel's left half, `+0x0..+0x194`, [`WeaponPanel`]): the back and outline sprites 1 and 2 at (10,
//! 10) (their frame = the ammo text's length − 3, 0..5), the item's icon (its row's `+0x2c`) 32 × 32 at (20, 15), the
//! ammo `"%d/%d"` (`0x1ae2b0`: ammo, most) at (64, 15) in scale 0.9. Each tick a held item has ammo (`0x2fa770`),
//! `0x443840(icon, 10)` keeps it up for 10 more ticks; its blends run forward from hidden and back once the timer runs
//! out (the wrench: 10 ticks after it comes out).
//!
//! **Markers** (`0x2db498` queues, `0x2db598` draws and clears; [`marker`], [`marker_quads`]): up to six a tick, each a
//! sprite of an FX texture (`0x2e8e68`), 40 × its size pixels, centred on its point's screen position (`0x2e46d8`) or
//! the screen's centre, its alpha at most `$gp−0x6670` (0x40). The Lancer's: its lock's green reticle (FX 0x26).
//!
//! Its experience bar (`+0x98`, [`WeaponPanel::set_xp`]): sprite 5 at (10, 18.5), its frame the bar's width — 30
//! for a row with no upgrade to earn (`+0x5c` < 1), else `f·30·max(1, 4·(0.5 − f/2))` at most 30 (f the item's
//! points over the row's), set while the held item with ammo has a record of the vendor (`−0x10`); its colour a
//! fader (`+0x10f8`: `0x1eff` clear to 0.5, then to alpha 0x80, 1/15 a tick) run forward and back with the panel.
//!
//! Not ported: the low-ammo red pulse (the faders
//! `0x70202080` / `0x70242335` under a tenth of the most), the quick select ring, the vendor and
//! the other screens of the GUI object, PAL's sizes.

use crate::game::GameState;
use crate::gui::{self, Quad, Tex};
use rc_formats::disc::boot::Glyph;
use rc_formats::disc::gui_sprite::Sprite;
use std::collections::HashMap;

/// A screen marker (`0x1bb000 + 0x30·i`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// `+0x00`: the world point (`+0x24` set), else the screen's centre.
    pub pos: Option<[f32; 3]>,
    /// `+0x10`: the size (× 40 pixels).
    pub size: f32,
    /// `+0x14`: the colour (GS RGBA, R low).
    pub colour: u32,
    /// `+0x18`: the FX texture.
    pub fx: u16,
    /// `+0x20`: the moby it belongs to (not drawn once deleted).
    pub moby: usize,
}

/// `$gp−0x6670`: the markers' most alpha.
const MARKER_ALPHA: u32 = 0x40;

/// `0x2db498(size, angle 0, step, moby, colour, pos, fx, −1)`: a marker queued for the HUD's draw, six at most. The FX
/// textures 0x1f..0x27 draw as one sprite centred on the point (mode 2), the Lancer's 0x26 among them.
pub fn marker(list: &mut Vec<Marker>, size: f32, moby: usize, colour: u32, pos: Option<[f32; 3]>, fx: u16) {
    if 6 <= list.len() { return; }
    let colour = if MARKER_ALPHA < colour >> 24 { colour & 0xff_ffff | MARKER_ALPHA << 24 } else { colour };
    list.push(Marker { pos, size, colour, fx, moby });
}

/// `0x2db598` → `0x2dab20` (mode 2) → `0x2e8e68`: each marker whose moby is alive (`alive`) as a quad, in pixels: the
/// point seen from the camera at `eye` (rows forward, left, up and half-angle tangents `tan_x`, `tan_y`) or the screen's
/// centre, 40 × size square, its texels 1..63 (`tex`: the FX texture's layer texture and texel size, 64 × 64 on the
/// GS). Behind the camera: not drawn.
pub fn marker_quads(markers: &[Marker], eye: [f32; 3], rows: [[f32; 3]; 3], (tan_x, tan_y): (f32, f32), tex: &dyn Fn(u16) -> Option<(Tex, [f32; 2])>, alive: &dyn Fn(usize) -> bool) -> Vec<Quad> {
    let mut out = Vec::new();
    let (cx, cy) = (gui::SCREEN_W * 0.5, gui::SCREEN_H * 0.5);
    for m in markers {
        if !alive(m.moby) { continue; }
        let Some((t, [tw, th])) = tex(m.fx) else { continue };
        let [x, y] = match m.pos {
            Some(p) => {
                let d = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
                let dot = |r: [f32; 3]| r[0] * d[0] + r[1] * d[1] + r[2] * d[2];
                let z = dot(rows[0]);
                if z <= 0.0 { continue; }
                [cx - dot(rows[1]) / z * (cx / tan_x), cy - dot(rows[2]) / z * (cy / tan_y)]
            }
            None => [cx, cy],
        };
        let h = m.size * 40.0 * 0.5;
        let (u0, u1, v0, v1) = (tw / 64.0, tw * 63.0 / 64.0, th / 64.0, th * 63.0 / 64.0);
        out.push(Quad { pos: [[x - h, y + h], [x + h, y + h], [x - h, y - h], [x + h, y - h]], uv: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]], tex: t, rgba: m.colour.to_le_bytes() });
    }
    out
}

/// `0x445be8(t, p0, m0, m1, p1)`: the Hermite curve.
pub fn hermite(t: f32, p0: f32, m0: f32, m1: f32, p1: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    ((t3 + t3) - t2 * 3.0) * p0 + p0 + m0 * ((t3 - (t2 + t2)) + t) + m1 * (t3 - t2) + p1 * (t2 * 3.0 - (t3 + t3))
}

/// `0x2f0000(t, a, b)`: the colour bytes lerped.
pub fn lerp_rgba(t: f32, a: u32, b: u32) -> u32 {
    // VU0: vf1.w = 1 − t; ACC = a·(1 − t) (MULA.w); b·t + ACC (MADD.x); FTOI0; the low bytes (PPACH, PPACB).
    use rc_formats::tfrag_light::ps2;
    let (t, u) = (t.to_bits(), ps2::sub(ps2::ONE, t.to_bits()));
    let mut out = 0u32;
    for k in 0..4 {
        let (x, y) = ((((a >> (8 * k)) & 0xff) as f32).to_bits(), (((b >> (8 * k)) & 0xff) as f32).to_bits());
        let v = f32::from_bits(ps2::add(ps2::mul(x, u), ps2::mul(y, t))) as i32;
        out |= (v as u32 & 0xff) << (8 * k);
    }
    out
}

/// A two-key blend (`0x4406c8`).
#[derive(Clone, Copy, Debug)]
pub struct Blend {
    /// `+0x00` / `+0x04`: the size and position's tangents; `+0x08` / `+0x0c` the colour's.
    pub ease: [f32; 4],
    pub t: f32,
    pub dir: i32,
    pub speed: f32,
    pub active: bool,
    pub colour: [u32; 2],
    pub size: [[f32; 2]; 2],
    pub pos: [[f32; 2]; 2],
}

impl Blend {
    fn new(colour: [u32; 2], size: [[f32; 2]; 2], pos: [[f32; 2]; 2], ease: [f32; 4]) -> Blend {
        Blend { ease, t: 0.0, dir: 1, speed: 0.066_666_5, active: false, colour, size, pos }
    }
    /// `0x440810(b, 0)`: from the start, forward.
    fn forward(&mut self) { (self.t, self.dir, self.active) = (0.0, 1, true); }
    /// `0x440838(b, 0)`: from the end, back.
    fn back(&mut self) { (self.t, self.dir, self.active) = (1.0, -1, true); }
    /// `0x440878`: one tick, then the values at t.
    fn step(&mut self) {
        if !self.active { return; }
        self.t += self.speed * self.dir as f32;
        let out = if self.dir == 1 { 1.0 < self.t } else { self.t < 0.0 };
        self.t = self.t.clamp(0.0, 1.0);
        self.active = !out;
    }
    fn h(&self) -> f32 { hermite(self.t, 0.0, self.ease[0], self.ease[1], 1.0) }
    pub fn colour(&self) -> u32 { lerp_rgba(hermite(self.t, 0.0, self.ease[2], self.ease[3], 1.0), self.colour[0], self.colour[1]) }
    pub fn size(&self) -> [f32; 2] { let h = self.h(); [self.size[0][0] * (1.0 - h) + self.size[1][0] * h, self.size[0][1] * (1.0 - h) + self.size[1][1] * h] }
    pub fn pos(&self) -> [f32; 2] { let h = self.h(); [self.pos[0][0] * (1.0 - h) + self.pos[1][0] * h, self.pos[0][1] * (1.0 - h) + self.pos[1][1] * h] }
}

/// A keyed fader (`0x440228`): up to three keys `(time, value)` and their tangents.
#[derive(Clone, Copy, Debug)]
pub struct Fader {
    pub keys: [(f32, [f32; 2], u32); 3],
    pub count: usize,
    /// Per segment: the Hermite tangents (`0x440368`).
    pub tangents: [[f32; 2]; 2],
    pub t: f32,
    pub dir: i32,
    pub speed: f32,
    pub active: bool,
    /// The value is a colour (mode 0) or two floats (mode 2).
    pub colour_mode: bool,
    /// `+0x20` (`0x4403c8`): at an end it stops (0), starts over the same way (1) or turns back (2).
    pub repeat: u8,
}

impl Fader {
    pub(crate) fn colour(keys: [(f32, u32); 3], count: usize) -> Fader {
        Fader { keys: keys.map(|(t, c)| (t, [0.0; 2], c)), count, tangents: [[0.0, 0.0], [1.0, 1.0]], t: 0.0, dir: -1, speed: 0.116_666_6, active: false, colour_mode: true, repeat: 0 }
    }
    pub(crate) fn floats(keys: [(f32, [f32; 2]); 3], count: usize) -> Fader {
        Fader { keys: keys.map(|(t, v)| (t, v, 0)), count, tangents: [[0.0, 0.0], [1.0, 1.0]], t: 0.0, dir: -1, speed: 0.116_666_6, active: false, colour_mode: false, repeat: 0 }
    }
    /// `0x440388(f, dir)`.
    pub(crate) fn run(&mut self, dir: i32) {
        self.dir = dir;
        if !self.active {
            self.t = if dir == 1 { 0.0 } else { 1.0 };
            self.active = true;
        }
    }
    /// `0x4403d8(f, 1)`.
    pub(crate) fn step(&mut self) {
        if !self.active { return; }
        self.t += self.speed * self.dir as f32;
        let done = if self.dir == 1 { 1.0 < self.t } else { self.t < 0.0 };
        self.t = self.t.clamp(0.0, 1.0);
        if done {
            self.active = false;
            match self.repeat {
                1 => self.run(self.dir),
                2 => self.run(-self.dir),
                _ => {}
            }
        }
    }
    /// The value at t: the segment's lerp along its curve.
    pub(crate) fn sample(&self) -> ([f32; 2], u32) {
        let n = self.count.max(1);
        let mut k = 0;
        while k + 1 < n - 1 && self.keys[k + 1].0 <= self.t { k += 1; }
        if n == 1 { return (self.keys[0].1, self.keys[0].2); }
        let (a, b) = (self.keys[k], self.keys[k + 1]);
        let span = (b.0 - a.0).max(1e-6);
        let u = ((self.t - a.0) / span).clamp(0.0, 1.0);
        let tg = self.tangents[k.min(1)];
        let h = hermite(u, 0.0, tg[0], tg[1], 1.0);
        ([a.1[0] * (1.0 - h) + b.1[0] * h, a.1[1] * (1.0 - h) + b.1[1] * h], lerp_rgba(h, a.2, b.2))
    }
}

/// `0x311b10(arg, f)`: the GUI object's one screen callback (`+0x3f9f0` / `+0x3f9f4`, cleared at the level start
/// `0x470ab0`). The HUD's draw `0x3122e0` runs it first; one that returns non-zero takes the HUD's place: the
/// counters (the GUI's draw `+0x3f9d4`) are not drawn that frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenCallback {
    /// `0x3f9818`: the Spiderbot's clock (crate::moby::classes::spiderbot::draw_screen).
    Spiderbot,
    /// L18 `0x427fa0` (L19 / L20 their copies; set by `0x327fe8(0, 0x427fa0)` = L00 `0x30da30`): the Hypnomatic's
    /// time meter (crate::hero::hypno::draw_meter). The port keeps its setting in crate::hero::HypnoBlock::meter
    /// ([`ScreenCallback::current`]).
    Hypno,
    /// L05 `0x420420` (Hrugis `0x423cb8`, Gorn `0x430500`): the space mission select of the mission moby `moby`
    /// (crate::moby::classes::space::mission::draw_select).
    MissionSelect { moby: usize },
    /// L05 `0x421f80` (Hrugis `0x4254c8`, Gorn `0x431c88`): the results of its mission `mission`
    /// (crate::moby::classes::space::mission::draw_results).
    MissionResults { moby: usize, mission: usize },
    /// L04 `0x40c228` (L11 its copy): the hoverbike race select of the bike `moby`
    /// (crate::moby::classes::race::bike::draw_select).
    RaceSelect { moby: usize },
    /// L04 `0x4188b8` (L11 `0x408408`): the hoverbike race's HUD of the bike `moby`
    /// (crate::moby::classes::race::hud::draw).
    RaceHud { moby: usize },
    /// L04 `0x4127a8` (L11 `0x402450`): the race's standings after the finish (crate::moby::classes::race::hud::standings).
    RaceStandings { moby: usize },
}

impl ScreenCallback {
    /// The callback set: the Hypnomatic's meter while its flag stands (the creature's capture sets it and the way back
    /// clears it, as `0x327fe8` does the GUI's word), else the game's word.
    pub fn current(game: &crate::game::GameState, hero: &crate::hero::Hero) -> Option<ScreenCallback> {
        if hero.hypno.meter { Some(ScreenCallback::Hypno) } else { game.screen_callback }
    }

    /// The callbacks drawn through [`ScreenDraw`] (all but the Spiderbot's, which the engine draws itself): their draws
    /// into `out`; true when it takes the counters' place.
    pub fn draw(self, w: &mut crate::moby::MobyWorld, inp: &ScreenIn, out: &mut Vec<ScreenDraw>) -> bool {
        use crate::moby::classes::space::mission;
        match self {
            ScreenCallback::Spiderbot => false,
            ScreenCallback::Hypno => crate::hero::hypno::draw_meter(inp.hero, out),
            ScreenCallback::MissionSelect { moby } => mission::draw_select(w, moby, inp, out),
            ScreenCallback::MissionResults { moby, mission: m } => mission::draw_results(w, moby, m, inp, out),
            ScreenCallback::RaceSelect { moby } => crate::moby::classes::race::bike::draw_select(w, moby, inp, out),
            ScreenCallback::RaceHud { moby } => crate::moby::classes::race::hud::draw(w, moby, inp, out),
            ScreenCallback::RaceStandings { moby } => crate::moby::classes::race::hud::standings(w, moby, inp, out),
        }
    }
}

/// What a class's screen draw reads at the HUD's draw besides the mobys: the game, Ratchet and the level's texts by
/// id (the level's table, else the front end's: `0x2f5460`).
pub struct ScreenIn<'a> {
    pub game: &'a crate::game::GameState,
    pub hero: &'a crate::hero::Hero,
    pub texts: &'a dyn Fn(u32) -> Vec<u8>,
    /// Font 2's glyphs (the measures some draws take: `0x2e9b58`, `0x2eaf70` with its measure flag).
    pub glyphs_2: Option<&'a [Glyph; 256]>,
}

/// One screen draw of a class's HUD code (a [`ScreenCallback`], a [`HudSlots`] callback or a second-list callback
/// drawing on the screen: [`list_screen`]), in the order it was made.
#[derive(Clone, Debug, PartialEq)]
pub enum ScreenDraw {
    /// One of the HUD's own draws ([`Draw`]: a GUI sprite, an icon, font-1 text, a shaded bar).
    Hud(Draw),
    /// Text in the font of FX texture `font` (1, 2 or 3; `0x2ea738` centred and scaled in font 1, `0x2e9f68` left and
    /// `0x2ea608` centred in font 2, `0x2ea6a0` centred in font 3) at `pos`, aligned as `align`.
    Text { font: u8, text: Vec<u8>, pos: [f32; 2], scale: f32, colour: u32, align: Align },
    /// Text in the font of FX texture `font` wrapped into the box `x, y, w, h` (pixels; the space levels' `0x303000` →
    /// `0x302ce8` in font 2: [`text_box`]).
    Box { font: u8, text: Vec<u8>, rect: [i32; 4], colour: u32 },
    /// A quad of FX texture `fx` on the screen (`0x2e89d8` / L05 `0x3008c0`'s rectangle, `0x2e8e68`'s turned quad):
    /// its corners in strip order (pixels), each with its place in the texture (texels), MODULATEd by `colour`.
    Fx { fx: u16, corners: [[f32; 2]; 4], st: [[f32; 2]; 4], colour: u32 },
    /// A GUI sprite through a matrix (`0x3819a8`, crate::gui::sprite_mat: its x and z rows `m`).
    SpriteMat { id: u32, pos: [f32; 2], frame: f32, m: [[f32; 2]; 2], colour: u32 },
    /// The help panel's box (`0x2e9548` and `0x30d8d0`, crate::help): `rect` its y0, y1, x0, x1; the rounded fill in
    /// `fill` and the border in `edge`, each with `alpha` or'd into its top byte.
    Panel { rect: [i32; 4], alpha: i32, fill: u32, edge: u32 },
    /// Text laid out by `0x2eb050`'s layout and drawn in font 2 (`0x2eaf70`, crate::help::text_box).
    Wrap { text: Vec<u8>, layout: crate::help::Layout, colour: u32 },
}

/// The FX textures the class screen draws take ([`ScreenDraw::Fx`]; the engine loads them into the HUD's layer): the
/// hovership's radar dot 60 (crate::moby::classes::hovership::draw_radar), the museum hovercraft's dials and
/// needle (`0x3f` / `0x40` + the set `+0x64`, 10 on the museum: crate::moby::classes::level21::hovercraft::draw_hud).
pub const SCREEN_FX: [u16; 3] = [60, 0x3f + 10, 0x40 + 10];

/// `0x2e89d8(x, y, w, h, u, v, uw, vh, rgba, tex)` (and L05 `0x3008c0`, its float twin): FX texture `fx`'s texels
/// `u..u + uw`, `v..v + vh` over the pixels `x..x + w`, `y..y + h`.
#[allow(clippy::too_many_arguments)]
pub fn fx_rect(out: &mut Vec<ScreenDraw>, fx: u16, [x, y, w, h]: [f32; 4], [u, v, uw, vh]: [f32; 4], colour: u32) {
    let (x1, y1, u1, v1) = (x + w, y + h, u + uw, v + vh);
    out.push(ScreenDraw::Fx { fx, corners: [[x, y], [x1, y], [x, y1], [x1, y1]], st: [[u, v], [u1, v], [u, v1], [u1, v1]], colour });
}

/// `0x2e8e68(cx, cy, w, h, angle, tw, th, tex, z, rgba, flip u, flip v, pu, pv)`: FX texture `fx`'s texels 1..`tw`,
/// 1..`th` on a `w` × `h` quad turned by `angle` about the point `c`, which is at `pivot` (`pu`, `pv`) of it: its up
/// edge `h·(sin a, cos a)`, its across edge `w·(cos a, −sin a)`; the top corners `c + up·(1 − pv)`, the bottom ones
/// `c − up·pv`, the left ones less `across·(1 − pu)`, the right ones plus `across·pu`. Not ported: the flips (0 from
/// every port caller).
#[allow(clippy::too_many_arguments)]
pub fn fx_turned(out: &mut Vec<ScreenDraw>, fx: u16, c: [f32; 2], [w, h]: [f32; 2], angle: f32, [tw, th]: [f32; 2], [pu, pv]: [f32; 2], colour: u32) {
    let (s, k) = (angle.sin(), angle.cos());
    let up = [h * s, h * k];
    let across = [w * k, -w * s];
    let at = |a: f32, b: f32| [c[0] + up[0] * a + across[0] * b, c[1] + up[1] * a + across[1] * b];
    let corners = [at(1.0 - pv, -(1.0 - pu)), at(1.0 - pv, pu), at(-pv, -(1.0 - pu)), at(-pv, pu)];
    out.push(ScreenDraw::Fx { fx, corners, st: [[1.0, 1.0], [tw, 1.0], [1.0, th], [tw, th]], colour });
}

/// Text `id` from the level's table ([`ScreenIn::texts`]) as the draws take it: cut at its end (NUL) and at `len`
/// characters (the draws' length argument).
pub fn text_of(inp: &ScreenIn, id: u32, len: usize) -> Vec<u8> {
    let mut t = (inp.texts)(id);
    if let Some(n) = t.iter().position(|&c| c == 0) { t.truncate(n); }
    t.truncate(len);
    t
}

/// The first `%d` of `fmt` (a level text) replaced by `n` (`sprintf`, the only conversion these texts take).
pub fn format_int(fmt: &[u8], n: i32) -> Vec<u8> {
    let Some(k) = fmt.windows(2).position(|p| p == b"%d") else { return fmt.to_vec() };
    let mut out = fmt[..k].to_vec();
    out.extend_from_slice(n.to_string().as_bytes());
    out.extend_from_slice(&fmt[k + 2..]);
    out
}

/// The second draw list's callbacks that draw on the screen (`0x2e7920`'s list, run by the frame's draw before the
/// HUD's): each moby the last tick registered there ([`crate::moby::MobyWorld::draws`]) whose class's callback draws
/// HUD art, in the order they registered; the engine draws them under the HUD. Their world quads, if any, are
/// crate::fx's.
///
/// | Callback | Moby | Draws |
/// |---|---|---|
/// | `0x3b4e98` / `0x40b478` (L21) | the museum's hovercraft 0x085c / 0x0f2f ridden | its gauges and the low-health text (crate::moby::classes::level21::hovercraft::draw_hud) |
pub fn list_screen(w: &mut crate::moby::MobyWorld, inp: &ScreenIn, out: &mut Vec<ScreenDraw>) {
    use crate::moby::classes::level21::hovercraft;
    for id in w.draws.clone() {
        let Some(m) = w.mobys.get(id).filter(|m| m.state < 0x80) else { continue };
        match m.o_class {
            hovercraft::EARLY | hovercraft::MUSEUM => hovercraft::draw_hud(w, id, inp, out),
            _ => {}
        }
    }
}

/// `0x302ce8(x, y, w, h, colour, text, count, font)` (L05; L10 `0x305f58`, L15 `0x304058`): `text` laid out from
/// the box's top left a word at a time (a word: up to a space or a character under 0x10); a word that would pass the
/// right edge starts a line 16 down at the left (the character it stopped at taken again unless a space or under
/// 0x10); the codes 8..15 change nothing here (their colour table is off: the decomp's `D_L05_001B2028`, 0 on these screens); other characters with
/// an advance drawn 16 × 16 (under 0x20: 24 × 16; the space not drawn; 0x80..0xa7 with their accent, glyph + 0x40,
/// over them) and the line moved on by the advance; it stops at the end, at a NUL or when a line would pass the
/// box's bottom. Returns the height used.
pub fn text_box(out: &mut Vec<Quad>, glyphs: &[Glyph; 256], slot: usize, text: &[u8], [x, y, width, height]: [i32; 4], colour: u32) -> i32 {
    let rgba = colour.to_le_bytes();
    let mut quad = |x: i32, y: i32, w: f32, g: Glyph| {
        let (x, y, u, v) = (x as f32, y as f32, g.u as f32, g.v as f32);
        out.push(Quad { pos: [[x, y], [x + w, y], [x, y + 16.0], [x + w, y + 16.0]], uv: [[u, v], [u + w, v], [u, v + 16.0], [u + w, v + 16.0]], tex: Tex::Slot(slot), rgba });
    };
    let (mut cx, mut cy, mut i) = (x, y, 0usize);
    if text.is_empty() || text[0] == 0 { return 16; }
    while cy + 16 <= y + height {
        let mut ww = 0.0f32;
        let mut k = i;
        while k < text.len() && text[k] != b' ' && 0x10 <= text[k] {
            ww += glyphs[text[k] as usize].advance as f32;
            k += 1;
        }
        let c = text.get(i).copied().unwrap_or(0);
        if ((x + width) as f32) < cx as f32 + ww {
            if c != b' ' && 0x10 <= c { i = i.wrapping_sub(1); }
            cx = x;
            cy += 16;
        } else if (8..16).contains(&c) {
        } else {
            let g = glyphs[c as usize];
            if g.advance != 0 {
                if (0x80..0xa8).contains(&c) {
                    let a = glyphs[c as usize + 0x40];
                    quad(cx + a.advance as i32, cy + a.y as i32, 16.0, a);
                }
                if c < 0x20 { quad(cx, cy + g.y as i32, 24.0, g); } else if c > 0x20 { quad(cx, cy + g.y as i32, 16.0, g); }
                cx += g.advance as i32;
            }
        }
        i = i.wrapping_add(1);
        if i >= text.len() || text[i] == 0 { break; }
    }
    cy - y + 16
}

/// The screen draws as GUI quads, in their order: the HUD's own by [`quads`]; the texts in `fonts[font − 1]` (its
/// glyphs and texture slot); the FX quads by `fx` (the layer's texture of an FX texture and its texel size).
pub fn screen_quads(draws: &[ScreenDraw], sprites: &HashMap<u32, Sprite>, fonts: [Option<(&[Glyph; 256], usize)>; 3], icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, fx: &dyn Fn(u16) -> Option<(Tex, [f32; 2])>) -> Vec<Quad> {
    let mut out = Vec::new();
    for d in draws {
        match d {
            ScreenDraw::Hud(h) => {
                if let Some((g, _)) = fonts[0] { out.extend(quads(std::slice::from_ref(h), sprites, g, icon, gui::MENU_TAN)); }
            }
            ScreenDraw::Text { font, text, pos, scale, colour, align } => {
                if colour >> 24 == 0 { continue; }
                let Some((g, slot)) = fonts.get((*font as usize).wrapping_sub(1)).copied().flatten() else { continue };
                let w = gui::text_width(g, text, *scale);
                let x = match align { Align::Left => pos[0], Align::Centre => pos[0] - (w >> 1) as f32, Align::Right => pos[0] - w as f32 };
                gui::text(&mut out, g, slot, text, x, pos[1], *scale, colour.to_le_bytes());
            }
            ScreenDraw::Box { font, text, rect, colour } => {
                let Some((g, slot)) = fonts.get((*font as usize).wrapping_sub(1)).copied().flatten() else { continue };
                text_box(&mut out, g, slot, text, *rect, *colour);
            }
            ScreenDraw::Fx { fx: id, corners, st, colour } => {
                if colour >> 24 == 0 { continue; }
                let Some((tex, _)) = fx(*id) else { continue };
                out.push(Quad { pos: *corners, uv: *st, tex, rgba: colour.to_le_bytes() });
            }
            ScreenDraw::SpriteMat { id, pos, frame, m, colour } => {
                if let Some(sp) = sprites.get(id) { gui::sprite_mat(&mut out, Some(*id), sp, *pos, *frame, *m, colour.to_le_bytes(), gui::MENU_TAN); }
            }
            &ScreenDraw::Panel { rect: [y0, y1, x0, x1], alpha, fill, edge } => {
                crate::help::rounded_box(&mut out, y0, y1, x0, x1, alpha, fill);
                crate::help::border(&mut out, sprites, y0, y1, x0, x1, alpha, edge);
            }
            ScreenDraw::Wrap { text, layout, colour } => {
                if let Some((g, _)) = fonts[1] { crate::help::text_box(&mut out, text, layout, g, colour.to_le_bytes()); }
            }
        }
    }
    out
}

/// A class's HUD callback in one of the GUI object's four draw slots (L08 / L19 only: `+0x3f9f8 + 8·slot`, the
/// argument and the function; [`HudSlots`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotCallback {
    /// L08 `0x3dc980` / L19 `0x3c5780`: the crystals' / moonstones' counter of the moby 0x09f3 `moby` (the draw reads
    /// it through `$gp+0x1448`, which the counter sets to itself; crate::moby::classes::gem_counter::draw).
    Counter { moby: usize },
    /// L08 `0x41edd0` / L19 `0x413438`: the hovership `moby`'s HUD — its health bar, the vacuum's texts, the nearest
    /// raritanium's distance and the raritanium's radar (crate::moby::classes::hovership::draw_hud).
    Hovership { moby: usize },
}

/// The class HUD callbacks (L08 `0x31a090(arg, f, slot)`, L19 `0x30b458`): four slots the HUD's draw (L08 `0x31a7b8`,
/// L00's `0x30e200`) runs after the screen callback ([`ScreenCallback`]), in their order; the results are or'd with
/// the screen callback's, and non-zero takes the counters' place. Cleared with the level's state.
///
/// Their callers: Tabora's and Grelbin's counter 0x09f3 (slot 2, crate::moby::classes::gem_counter) and the
/// hovership 0x0eef while ridden (slot 1, crate::moby::classes::hovership::draw_hud).
///
/// Not ported: the argument (0 from every caller; the draws do not read it), the second set of two slots
/// (`+0x3fa18`, no setter found on these levels), the counters' L08 / L19 extra when a callback takes their place
/// (`0x2e28d8(2)` → `0x31a6e8`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudSlots(pub [Option<SlotCallback>; 4]);

impl HudSlots {
    /// `0x31a090(arg, f, slot)`: slot `slot` runs `f` (none: nothing); false past the fourth.
    pub fn set(&mut self, f: Option<SlotCallback>, slot: usize) -> bool {
        let Some(s) = self.0.get_mut(slot) else { return false };
        *s = f;
        true
    }

    /// The HUD draw's pass over the slots (struct docs): each callback's draws into `out`; true when one takes the
    /// counters' place.
    pub fn draw(&self, w: &mut crate::moby::MobyWorld, inp: &ScreenIn, out: &mut Vec<ScreenDraw>) -> bool {
        let mut taken = false;
        for f in self.0.iter().flatten() {
            taken |= match *f {
                SlotCallback::Counter { moby } => {
                    let mut d = Vec::new();
                    let r = crate::moby::classes::gem_counter::draw(w, moby, inp.game, &mut d);
                    out.extend(d.into_iter().map(ScreenDraw::Hud));
                    r
                }
                SlotCallback::Hovership { moby } => crate::moby::classes::hovership::draw_hud(w, moby, inp, out),
            };
        }
        taken
    }
}

/// One draw of the HUD.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    /// A GUI sprite (`0x381900`): id, position, scale, frame, colour (RGBA, R low, alpha 0x80 = 1).
    Sprite { id: u32, pos: [f32; 2], scale: [f32; 2], frame: f32, colour: u32 },
    /// A HUD icon (`0x2faa98` + `0x2faf68`): icon id and frame, top-left, size.
    Icon { id: u16, frame: u16, pos: [f32; 2], size: [f32; 2], colour: u32 },
    /// Text in font 1 (`0x2ea068` / `0x2e9f68`; `0x2ea570` centred) at `pos`, aligned as `align`.
    Text { text: String, pos: [f32; 2], scale: f32, colour: u32, align: Align },
    /// An untextured rectangle shaded left to right (`0x2deb90` → `0x2dead0`: a Gouraud strip, the first colour on
    /// the left edge, the second on the right).
    Bar { pos: [f32; 2], size: [f32; 2], colours: [u32; 2] },
}

/// The boss health bar (`0x2f2158`, the draw `0x2f20b8` registers while a fight refreshes it): the three frame sprites
/// 0x8e / 0x8f / 0x90 at (250, 375) in their colours, the bar 190..(190 + 198 × `fraction`) by 374..388 shaded from
/// 0x800050c0 to that mixed toward 0x80c04000 by the fraction, and with an icon `icon` > 0 the boss's picture (`0x2effc8`
/// (0xeaa7, icon − 1)) 43 × 43 at (139, 352).
///
/// Not ported: the draw's depth word `0x1bda70` (0.62 while it draws), the PAL screen scale `0x1b2dc4` (1 here).
pub fn boss_bar(fraction: f32, icon: i32, out: &mut Vec<Draw>) {
    for (id, colour) in [(0x8e, 0x6044_2d00), (0x8f, 0x6024_1700), (0x90, 0x55f0_c070)] {
        out.push(Draw::Sprite { id, pos: [250.0, 375.0], scale: [1.0, 1.0], frame: 0.0, colour });
    }
    let f = fraction.clamp(0.0, 1.0);
    let right = lerp_rgba(f, 0x8000_50c0, 0x80c0_4000);
    let width = (198.0 * f + 190.0) as i32 as f32 - 190.0;
    out.push(Draw::Bar { pos: [190.0, 374.0], size: [width, 14.0], colours: [0x8000_50c0, right] });
    if 0 < icon { out.push(Draw::Icon { id: 0xeaa7, frame: (icon - 1) as u16, pos: [139.0, 352.0], size: [43.0, 43.0], colour: 0x807f_7f7f }); }
}

/// The side meter (`0x2fc520(fill, kind, c, c₂)`: its timer `$gp−0x5ca0`, kind `−0x5c9c`, fill `−0x5c98`, colours
/// `−0x5c94` / `−0x5c90`; the tick `0x2fcb48` and the draw `0x2fc5c8` it registers): a column of cells at the screen's
/// right edge. Each call steps the timer 2 toward 10 (a new kind takes it while it is out, kind 2 over the others); the
/// tick (out of the pause, `0x1a8f00` = 0) takes one off, and out it is gone. Its first user: the Sheepinator's drain
/// (kind 1, crate::moby::classes::sheepinator).
///
/// **The draw** (`0x2fc5c8`), faded in by `t = timer / 10`: the frame sprites 0xa6 (`0x442d00` at alpha `0x60·t`) and
/// 0xa7 (`0xf0c070` at `0x55·t`) at (484, 206); the cells, x 476..488, 32 tall a pixel apart from 285 up, filled up to
/// `285 − (1 − fill)·157`... read from the top: the meter is full at `fill` 0 and empty at 1. Kind 0 shades its
/// cells in `c` (and `c₂` in a column one to the left and down, only while `fill` is 0..1); kinds 1 and 2 in `c`, its
/// alpha × `t`.
///
/// Not ported: the hidden-HUD tests (`0x27d7c8` / `0x27d7ec`, but kind 2), the depth word `0x1bd2f0` (0.62 while it
/// draws), the PAL screen scale `0x1b2684` (1 here).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideMeter {
    pub timer: i32,
    pub kind: i32,
    pub fill: f32,
    pub colour: [u32; 2],
}

impl SideMeter {
    /// `0x2fc520(fill, kind, c, c₂)` (struct docs).
    pub fn show(&mut self, fill: f32, kind: i32, c: u32, c2: u32) {
        if self.timer == 0 || (self.kind != 2 && kind == 2) { self.kind = kind; }
        if kind == self.kind {
            self.fill = fill;
            self.colour = [c, c2];
            self.timer += (10 - self.timer).clamp(-2, 2);
        }
    }

    /// `0x2fcb48`: out of the pause, one off the timer (its end takes the meter away).
    pub fn tick(&mut self, paused: bool) {
        if !paused && 0 < self.timer { self.timer -= 1; }
    }

    /// `0x2fc5c8` (struct docs).
    pub fn draw(&self, out: &mut Vec<Draw>) {
        if self.timer <= 0 { return; }
        let t = self.timer as f32 * 0.1;
        out.push(Draw::Sprite { id: 0xa6, pos: [484.0, 206.0], scale: [1.0, 1.0], frame: 0.0, colour: lerp_rgba(t, 0x44_2d00, 0x6044_2d00) });
        out.push(Draw::Sprite { id: 0xa7, pos: [484.0, 206.0], scale: [1.0, 1.0], frame: 0.0, colour: lerp_rgba(t, 0xf0_c070, 0x55f0_c070) });
        let fill = self.fill;
        let top = (0x11d - ((1.0 - fill) * 157.0) as i32) as f32;
        let cell = (128.0f32 + 0.5) as i32 as f32 * 0.25;
        let mut rect = |y0: f32, y1: i32, x0: f32, x1: f32, c: u32| {
            out.push(Draw::Bar { pos: [x0, y0], size: [x1 - x0, y1 as f32 - y0], colours: [c, c] });
        };
        let (bottom, mut cut) = ((285.0f32 + 0.5) as i32 as f32, 0.0f32);
        if self.kind == 0 {
            if !(0.0..=1.0).contains(&fill) { return; }
            let c = lerp_rgba(t, self.colour[0] & 0xff_ffff, self.colour[0]);
            let c2 = lerp_rgba(t, self.colour[1] & 0xff_ffff, self.colour[1]);
            let mut b = bottom;
            cut = b - cell + 1.0;
            for _ in 0..5 {
                let y0 = if cut <= top { top } else { cut };
                let y1 = b as i32;
                b -= cell;
                cut = y0 - cell;
                rect(y0, y1, 477.0, 489.0, c);
                if b <= top { break; }
            }
            let mut b = (128.0f32 + 0.5) as i32 as f32;
            cut = b + cell - 1.0;
            for _ in 0..5 {
                let y1 = if top <= cut { top } else { cut };
                let y0 = b;
                b += cell;
                cut = y1 + cell;
                rect(y0, y1 as i32, 476.0, 488.0, c2);
                if top <= b { break; }
            }
            return;
        }
        if !(0..3).contains(&self.kind) { return; }
        let c = lerp_rgba(t, self.colour[0] & 0xff_ffff, self.colour[0]);
        let top = (top + 0.5) as i32 as f32;
        let mut b = bottom;
        cut += b - cell + 1.0;
        for _ in 0..5 {
            let y0 = if cut <= top { top } else { cut };
            let y1 = b as i32;
            b -= cell;
            cut = y0 - cell;
            rect(y0, y1, 476.0, 488.0, c);
            if b <= top { break; }
        }
    }
}

/// Where a [`Draw::Text`]'s `pos` is on the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

/// The bolt counter.
#[derive(Clone, Debug)]
pub struct BoltCounter {
    /// `+0x158c`: the show timer; `+0x1590`: hidden.
    pub timer: i32,
    pub hidden: bool,
    pub back: Blend,
    pub outline: Blend,
    pub text: Blend,
    pub icon: Blend,
}

impl Default for BoltCounter {
    fn default() -> Self {
        BoltCounter {
            timer: 0,
            hidden: true,
            back: Blend::new([0x0044_2d00, 0x6044_2d00], [[0.0, 0.0], [1.0, 1.0]], [[458.0, 25.0], [498.0, 10.0]], [1.0, 1.0, 0.0, 2.0]),
            outline: Blend::new([0x00f0_c070, 0x55f0_c070], [[1.4, 1.4], [1.0, 1.0]], [[515.0, 4.0], [498.0, 10.0]], [0.0, 3.0, 0.0, 3.0]),
            text: Blend::new([0x00f0_f0f0, 0x80f0_f0f0], [[0.9, 0.0], [0.9, 0.0]], [[440.0, 15.0], [440.0, 15.0]], [1.0, 1.0, 0.0, 3.0]),
            icon: Blend::new([0x00f0_f0b0, 0x60f0_f0b0], [[32.0, 32.0], [32.0, 32.0]], [[457.0, 15.0], [457.0, 15.0]], [1.0, 1.0, 0.0, 3.0]),
        }
    }
}

impl BoltCounter {
    /// `0x443b80(n)`.
    pub fn show(&mut self, n: i32) {
        self.timer = n;
        if self.hidden {
            self.hidden = false;
            for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.forward(); }
        }
    }

    /// `0x443c08`'s part: the blends, then the timer (the fade back once it runs out and the first blend is done).
    pub fn tick(&mut self) {
        for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.step(); }
        if self.timer != 0 {
            self.timer -= 1;
            if self.timer == 0 && !self.back.active {
                for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.back(); }
                self.hidden = true;
            }
        }
    }

    /// `0x444900`'s part.
    pub fn draw(&self, bolts: u32, separator: char, out: &mut Vec<Draw>) {
        let digits = bolts.to_string();
        let frame = (digits.len() as f32 - 1.0).clamp(0.0, 6.0);
        out.push(Draw::Sprite { id: 3, pos: self.back.pos(), scale: self.back.size(), frame, colour: self.back.colour() });
        out.push(Draw::Sprite { id: 4, pos: self.outline.pos(), scale: self.outline.size(), frame, colour: self.outline.colour() });
        // The separators every three digits from the right.
        let mut text = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i != 0 && (digits.len() - i) % 3 == 0 { text.push(separator); }
            text.push(c);
        }
        out.push(Draw::Text { text, pos: self.text.pos(), scale: self.text.size()[0], colour: self.text.colour(), align: Align::Right });
        out.push(Draw::Icon { id: 0x7567, frame: 0, pos: self.icon.pos(), size: self.icon.size(), colour: self.icon.colour() });
    }
}

/// The weapon half of the panel.
#[derive(Clone, Debug)]
pub struct WeaponPanel {
    /// `+0x1584`: the show timer; `+0x1588`: hidden.
    pub timer: i32,
    pub hidden: bool,
    /// `+0x157c` / `+0x1580`: the ammo and the most shown; the icon (`+0x158`).
    pub ammo: i32,
    pub max: i32,
    pub icon_id: u16,
    pub back: Blend,
    pub outline: Blend,
    pub text: Blend,
    pub icon: Blend,
    /// `+0x98`'s frame (the experience bar's width) and its colour's fader (`+0x10f8`).
    pub xp_bar: f32,
    pub bar: Fader,
}

impl Default for WeaponPanel {
    fn default() -> Self {
        WeaponPanel {
            timer: 0,
            hidden: true,
            ammo: 0,
            max: 0,
            icon_id: 0,
            back: Blend::new([0x0044_2d00, 0x6044_2d00], [[0.0, 0.0], [1.0, 1.0]], [[50.0, 25.0], [10.0, 10.0]], [1.0, 1.0, 0.0, 2.0]),
            outline: Blend::new([0x00f0_c070, 0x55f0_c070], [[1.2, 1.2], [1.0, 1.0]], [[0.0, 0.0], [10.0, 10.0]], [1.0, 1.0, 0.0, 3.0]),
            text: Blend::new([0x00f0_f0f0, 0x80f0_f0f0], [[0.9, 0.0], [0.9, 0.0]], [[64.0, 15.0], [64.0, 15.0]], [1.0, 1.0, 0.0, 3.0]),
            icon: Blend::new([0x00f0_f0b0, 0x60f0_f0b0], [[32.0, 32.0], [32.0, 32.0]], [[20.0, 15.0], [20.0, 15.0]], [1.0, 1.0, 0.0, 3.0]),
            xp_bar: 0.0,
            bar: {
                let mut f = Fader::colour([(0.0, 0x0000_1eff), (0.5, 0x0000_1eff), (1.0, 0x8000_1eff)], 3);
                f.speed = f32::from_bits(0x3d88_850a);
                f
            },
        }
    }
}

impl WeaponPanel {
    /// `0x443840(icon, n)`.
    pub fn show(&mut self, icon: u16, n: i32) {
        self.timer = n;
        if self.hidden {
            self.hidden = false;
            for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.forward(); }
            self.bar.run(1);
        }
        self.icon_id = icon;
    }

    /// `0x443c08`'s experience bar (module docs): the held item's points and its row's (`+0x5c`).
    pub fn set_xp(&mut self, points: i32, most: i32) {
        let w = if most < 1 {
            30.0
        } else {
            let f = points as f32 / most as f32;
            let k = 4.0 * (0.5 - f * 0.5);
            (f * 30.0 * if 1.0 < k { k } else { 1.0 }).min(30.0)
        };
        self.xp_bar = w.max(0.0);
    }

    /// `0x443c08`'s part: the item with ammo held (icon, ammo, most) keeps it up; the blends; the timer.
    pub fn tick(&mut self, held: Option<(u16, i32, i32)>) {
        if let Some((icon, ammo, max)) = held {
            self.show(icon, 10);
            (self.ammo, self.max) = (ammo, max);
        }
        for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.step(); }
        self.bar.step();
        if self.timer != 0 {
            self.timer -= 1;
            if self.timer == 0 && !self.back.active {
                for b in [&mut self.back, &mut self.outline, &mut self.text, &mut self.icon] { b.back(); }
                self.bar.run(-1);
                self.hidden = true;
            }
        }
    }

    /// `0x444900`'s part: the back, the outline, the experience bar, the icon, the text.
    pub fn draw(&self, out: &mut Vec<Draw>) {
        let text = format!("{}/{}", self.ammo, self.max);
        let frame = (text.len() as f32 - 3.0).clamp(0.0, 5.0);
        out.push(Draw::Sprite { id: 1, pos: self.back.pos(), scale: self.back.size(), frame, colour: self.back.colour() });
        out.push(Draw::Sprite { id: 2, pos: self.outline.pos(), scale: self.outline.size(), frame, colour: self.outline.colour() });
        // The experience bar: sprite 5, a bone chain along the box's edge that its frame stretches (0..30).
        out.push(Draw::Sprite { id: 5, pos: [10.0, 18.5], scale: [1.0, 1.0], frame: self.xp_bar, colour: self.bar.sample().1 });
        if self.icon_id != 0 { out.push(Draw::Icon { id: self.icon_id, frame: 0, pos: self.icon.pos(), size: self.icon.size(), colour: self.icon.colour() }); }
        out.push(Draw::Text { text, pos: self.text.pos(), scale: self.text.size()[0], colour: self.text.colour(), align: Align::Left });
    }
}

/// Ratchet's health.
#[derive(Clone, Debug)]
pub struct Health {
    /// `+0` / `+4`: health and its limit; `+0xc` shown; `+0x3f4` the show timer, `+0x3f8` the blink, `+0x3fc` the
    /// limit before it was raised, `+0x400` hidden.
    pub health: i32,
    pub max: i32,
    pub shown: bool,
    pub timer: i32,
    pub blink: i32,
    pub old_max: i32,
    pub hidden: bool,
    /// `+8`: the widget's position.
    pub pos: [f32; 2],
    /// `+0x140`: the pills' colour, light blue to white and back over 200 ticks each way.
    pub pill: Fader,
    /// `+0x1d4` / `+0x25c`: the back's colour and size; `+0x2e4` / `+0x36c` the outline's.
    pub back_colour: Fader,
    pub back_size: Fader,
    pub outline_colour: Fader,
    pub outline_size: Fader,
}

impl Health {
    pub fn new(max: i32) -> Health {
        let c = |a: u32, b: u32| Fader::colour([(0.0, a), (0.3, b), (1.0, b)], 3);
        let mut back_colour = c(0x0044_2d00, 0x6044_2d00);
        back_colour.tangents[1] = [0.0, 2.0];
        let mut outline_colour = c(0x00f0_c070, 0x55f0_c070);
        outline_colour.tangents[1] = [0.0, 3.0];
        // `0x440ab0`: keys 0x80f0c070 at 0 and 0x80f0f0f0 at 1, 0.005 a tick, flat tangents, turning back at each end.
        let mut pill = Fader::colour([(0.0, 0x80f0_c070), (1.0, 0x80f0_f0f0), (1.0, 0x80f0_f0f0)], 2);
        pill.tangents[0] = [0.0, 0.0];
        pill.speed = 0.005;
        pill.repeat = 2;
        pill.run(1);
        Health {
            health: 0, max, shown: false, timer: 0, blink: 0, old_max: max, hidden: true, pos: [147.0, 10.0], pill,
            back_colour,
            back_size: Fader::floats([(0.0, [0.0, 0.0]), (0.3, [1.0, 1.0]), (1.0, [1.0, 1.0])], 3),
            outline_colour,
            outline_size: Fader::floats([(0.0, [1.2, 1.2]), (0.3, [1.0, 1.0]), (1.0, [1.0, 1.0])], 3),
        }
    }

    /// `0x441d58(n)`.
    pub fn show(&mut self, n: i32) {
        self.timer = n;
        if self.hidden {
            self.hidden = false;
            self.shown = true;
            for f in [&mut self.back_colour, &mut self.back_size, &mut self.outline_colour, &mut self.outline_size] { f.run(1); }
        }
    }

    /// `0x441208(max)`: a changed limit blinks for 180 ticks and shows for 300.
    pub fn set_max(&mut self, max: i32) {
        if self.max != max {
            self.old_max = self.max;
            self.blink = 0xb4;
            self.timer = 300;
        }
        self.max = max;
    }

    /// `0x441968`.
    pub fn tick(&mut self) {
        self.pill.step();
        for f in [&mut self.back_colour, &mut self.back_size, &mut self.outline_colour, &mut self.outline_size] { f.step(); }
        if self.timer != 0 {
            self.timer -= 1;
            if self.timer == 0 {
                self.shown = false;
                self.blink = 0;
                self.hidden = true;
                for f in [&mut self.back_colour, &mut self.back_size, &mut self.outline_colour, &mut self.outline_size] { f.run(-1); }
            }
        }
    }

    /// `0x441238(max)`: columns, rows, spacing, origin, the quadrant gap, the pill scale; and the back / outline
    /// sprites with their frame.
    fn layout(&self) -> Option<(i32, f32, [f32; 2], f32, f32, (u32, u32, f32))> {
        let m = self.max;
        let groups = ((m - 1).max(0) / 4) as f32;
        if (1..=20).contains(&m) {
            Some((6, 16.5, [184.0, 29.0], 0.0, 1.0, (0x11, 0x12, groups)))
        } else if (21..=40).contains(&m) {
            Some((10, 8.0, [178.0, 35.0], -0.5, 1.0, (0x13, 0x14, (groups - 5.0).max(0.0))))
        } else if (41..=80).contains(&m) {
            Some((10, 8.0, [179.0, 21.0], -0.5, 1.0, (0x15, 0x16, (groups - 10.0).max(0.0))))
        } else {
            None
        }
    }

    /// `0x441a68`.
    pub fn draw(&self, frame: i32, xp_progress: f32, out: &mut Vec<Draw>) {
        if !self.shown { return; }
        let Some((cols, spacing, origin, gap, scale, (back, outline, sf))) = self.layout() else { return };
        let bc = self.back_colour.sample().1;
        out.push(Draw::Sprite { id: back, pos: self.pos, scale: self.back_size.sample().0, frame: sf, colour: bc });
        out.push(Draw::Sprite { id: outline, pos: self.pos, scale: self.outline_size.sample().0, frame: sf, colour: self.outline_colour.sample().1 });
        if self.max < 80 {
            let pos = [self.pos[0] + 31.0, self.pos[1] + 39.0];
            out.push(Draw::Bar { pos, size: [146.0, 4.0], colours: [0x6044_2d00; 2] });
            if xp_progress > 0.0 {
                out.push(Draw::Bar { pos, size: [146.0 * xp_progress, 4.0], colours: [0x8049_c1ff, 0x8000_1eff] });
            }
        }
        // `0x31dc30(−1, 0x22222222, 10)`: the blink between white and dark every 10 ticks.
        let blink_colour = if (frame / 10) % 2 == 0 { 0xffff_ffff } else { 0x2222_2222 };
        let small = self.max < 0x15;
        let (filled, empty) = if small { (0x1a, 0x19) } else { (0x1b, 0x18) };
        for i in 0..self.max {
            let g = i / 4;
            let q = i % 4;
            let mut x = (g % cols) as f32;
            let mut y = if g >= cols { 1.0 } else { 0.0 };
            x = (x * scale + x * scale) * spacing + origin[0];
            y = (y * scale + y * scale) * spacing + origin[1];
            let (mut sx, mut sy) = (scale, scale);
            // `0x441560`: the second quarter sits below the first, mirrored vertically; the third right of it,
            // mirrored horizontally (`0x441a68`'s scale signs by the mirror code).
            match q {
                1 => { y += scale + gap; sy = -scale; }
                2 => { x += scale + gap; sx = -scale; }
                3 => { x += scale + gap; y += scale + gap; sx = -scale; sy = -scale; }
                _ => {}
            }
            if g >= cols { x += 2.0; }
            let blinking = self.blink != 0 && i >= self.old_max;
            if i < self.health {
                let c = if blinking { blink_colour } else { self.pill.sample().1 };
                out.push(Draw::Sprite { id: filled, pos: [x, y], scale: [sx, sy], frame: 0.0, colour: c });
            }
            out.push(Draw::Sprite { id: empty, pos: [x, y], scale: [sx, sy], frame: 0.0, colour: 0x55f0_c070 });
        }
    }
}

/// The weapon panel and the two counters.
#[derive(Clone, Debug)]
pub struct Hud {
    pub weapon: WeaponPanel,
    pub bolts: BoltCounter,
    pub health: Health,
    pub frame: i32,
}

impl Hud {
    pub fn new(max_health: i32) -> Hud { Hud { weapon: WeaponPanel::default(), bolts: BoltCounter::default(), health: Health::new(max_health), frame: 0 } }

    /// One tick (`0x443c08`): the requests of the tick (`0x30d910` / `0x30d9f8`), the values, the animators.
    pub fn tick(&mut self, health: i32, max_health: i32, show_bolts: Option<i32>, show_health: Option<i32>, weapon: Option<(u16, i32, i32)>) {
        self.frame += 1;
        self.weapon.tick(weapon);
        if let Some(n) = show_bolts { self.bolts.show(n); }
        if let Some(n) = show_health { self.health.show(n); }
        self.health.health = health;
        self.health.set_max(max_health);
        self.bolts.tick();
        self.health.tick();
        if self.health.blink != 0 { self.health.blink -= 1; }
    }

    pub fn draw(&self, game: &GameState) -> Vec<Draw> {
        let mut out = Vec::new();
        self.weapon.draw(&mut out);
        self.bolts.draw(game.bolts, '\'', &mut out);
        self.health.draw(self.frame, game.health_xp_progress(), &mut out);
        out
    }
}

/// The draws as GUI quads (crate::gui): the sprites' shapes by the view's tangent `tan` (crate::gui::PLAY_TAN for
/// the space fight's HUD, MENU_TAN else: G-REN-016), the icons as textured quads (`icon` gives the layer's texture of an icon frame and
/// its texel size), the text in the font of texture slot 1.
pub fn quads(draws: &[Draw], sprites: &HashMap<u32, Sprite>, glyphs: &[Glyph; 256], icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, tan: f32) -> Vec<Quad> {
    let mut out = Vec::new();
    let rgba = |c: u32| -> [u8; 4] { c.to_le_bytes() };
    for d in draws {
        match d {
            Draw::Sprite { id, pos, scale, frame, colour } => {
                if colour >> 24 == 0 { continue; }
                if let Some(s) = sprites.get(id) { gui::sprite_with(&mut out, Some(*id), s, *pos, *frame, *scale, rgba(*colour), tan); }
            }
            Draw::Icon { id, frame, pos, size, colour } => {
                if colour >> 24 == 0 { continue; }
                let Some((tex, [tw, th])) = icon(*id, *frame) else { continue };
                let [x, y] = *pos;
                let [w, h] = *size;
                out.push(Quad { pos: [[x, y], [x + w, y], [x, y + h], [x + w, y + h]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], rgba: rgba(*colour), tex });
            }
            Draw::Bar { pos, size, colours } => {
                // Flat bars need a single quad. Approximate shaded bars with 16 columns.
                const STEPS: usize = 16;
                let [x, y] = *pos;
                let [w, h] = *size;
                if w <= 0.0 { continue; }
                let steps = if colours[0] == colours[1] { 1 } else { STEPS };
                for k in 0..steps {
                    let (a, b) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
                    let c = lerp_rgba((a + b) * 0.5, colours[0], colours[1]);
                    let (x0, x1) = (x + w * a, x + w * b);
                    out.push(Quad { pos: [[x0, y], [x1, y], [x0, y + h], [x1, y + h]], uv: [[0.0; 2]; 4], rgba: rgba(c), tex: Tex::None });
                }
            }
            Draw::Text { text, pos, scale, colour, align } => {
                if colour >> 24 == 0 { continue; }
                let w = gui::text_width(glyphs, text.as_bytes(), *scale);
                let x = match align { Align::Left => pos[0], Align::Centre => pos[0] - (w >> 1) as f32, Align::Right => pos[0] - w as f32 };
                gui::text(&mut out, glyphs, 1, text.as_bytes(), x, pos[1], *scale, rgba(*colour));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_markers_follow_the_view_and_target() {
        let mut markers = Vec::new();
        marker(&mut markers, 1.0, 1, 0xff0f_ff0f, None, 0x26);
        marker(&mut markers, 1.0, 1, 0xff0f_ff0f, Some([5.0, 8.0, 4.0]), 0x26);
        let tex = |_| Some((Tex::Slot(0), [64.0, 64.0]));
        let alive = |_| true;
        let centre = |q: &Quad| -> [f32; 2] { std::array::from_fn(|i| (q.pos[0][i] + q.pos[3][i]) / 2.0) };
        let rows = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let quads = marker_quads(&markers, [2.0, 0.0, 2.0], rows, (0.75, 0.5), &tex, &alive);
        assert_eq!(centre(&quads[0]), [256.0, 208.0]);
        assert_eq!(centre(&quads[1]), [384.0, 104.0]);

        markers[1].pos = Some([6.0, 10.0, 1.0]);
        let quads = marker_quads(&markers, [2.0, 2.0, 2.0], rows, (0.5, 0.25), &tex, &alive);
        assert_eq!(centre(&quads[0]), [256.0, 208.0]);
        assert_eq!(centre(&quads[1]), [512.0, 312.0]);
    }

    fn health_bar_widths(hud: &Hud, game: &GameState) -> Vec<f32> {
        hud.draw(game).into_iter().filter_map(|draw| match draw {
            Draw::Bar { size, .. } => Some(size[0]),
            _ => None,
        }).collect()
    }

    #[test]
    fn nanotech_bar_fills_from_kills_and_carries_xp_through_upgrades() {
        let mut game = GameState { frame: 2, ..Default::default() };
        let mut hud = Hud::new(game.max_health);
        let mut hp = 4;
        game.health_tick(&mut hp);
        assert!(health_bar_widths(&hud, &game).is_empty());
        hud.tick(hp, game.max_health, None, Some(360), None);
        assert_eq!(health_bar_widths(&hud, &game), [146.0]);

        game.kill_xp(1, 90 * 32, None, 0);
        hud.tick(hp, game.max_health, None, game.show_health.take(), None);
        assert_eq!(health_bar_widths(&hud, &game), [146.0, 73.0]);

        game.kill_xp(2, 90 * 32, None, 0);
        assert_eq!(health_bar_widths(&hud, &game), [146.0, 146.0]);
        game.kill_xp(3, 105 * 32, None, 0);
        game.health_tick(&mut hp);
        hud.tick(hp, game.max_health, None, game.show_health.take(), None);
        assert_eq!(hp, 5);
        assert_eq!(health_bar_widths(&hud, &game), [146.0, 73.0]);
    }

    #[test]
    fn nanotech_bar_tracks_the_final_health_upgrade() {
        let mut game = GameState { frame: 2, xp: (77_555 + 1500) * 32, nanotech: [true; 10], ..Default::default() };
        let mut hud = Hud::new(79);
        let mut hp = 79;
        game.health_tick(&mut hp);
        hud.tick(hp, game.max_health, None, Some(360), None);
        assert_eq!(hp, 79);
        assert_eq!(health_bar_widths(&hud, &game), [146.0, 73.0]);

        game.xp += 1500 * 32;
        game.health_tick(&mut hp);
        hud.tick(hp, game.max_health, None, None, None);
        assert_eq!(hp, 80);
        assert!(health_bar_widths(&hud, &game).is_empty());
    }
}
