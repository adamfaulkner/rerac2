//! The scenes and movies (L00): the queue they are asked through (`0x1bef40`), the game's modes with their stack
//! (`0x1a8f00` the mode — 0 play, 1 a movie, 2 a scene — and the request `0x1a8f08`, `0x32c5f0` / `0x32c780` /
//! `0x32c858`), and the in-engine scene player (`0x370e08` the start, `0x3716f8` the tick, `0x3711e8` the end) over a
//! level's scenes ([`rc_formats::disc::scene`], R&C1's chunk format). The engine loads the scene data, runs the world
//! in a scene's ticks, poses the actors and plays the movies.
//!
//! **The queue**: five `{id, is a scene}` entries in a ring. While a chain plays nothing more is taken; the chain
//! starts with its first entry (`0x2f5030`) and each scene's end starts the next (a movie's end too), the last one
//! going back to the mode before. A skip drops the rest of the chain, marking it seen (`0x2f5000`).
//!
//! **Into a scene from play** (`0x32c858`): the screen goes to black over 12 frames (`0x1a8fcc` up by 0.1 to 1.2, the
//! fade `0x1b1860` full once past 1); from a movie or a scene at once. **The start** (`0x370e08`): the id marked seen,
//! the fade full, the mode 2, Ratchet to state 0x61, the actors made (`0x305428`: class 0 is Ratchet's own moby; 0x215
//! and 0x10d1 play as Ratchet's ship 0x0d54; each takes the next sequence slot of its class, which every chunk
//! re-points at the chunk's streamed sequence), the 0xcb mobys hidden (mode 0x80).
//!
//! **Each tick** (`0x3716f8`, after the world's update — the moby loop and Ratchet's update, which in a scene does
//! nothing but his camera): the tick and the chunk tick +1; the fade down by 1/6 over the first 18 ticks; the skip
//! (from tick 18 with the fade out: Start alone on Aranos or once the game is beaten, else Start with L1 L2 R1 R2
//! held); at the end tick the next entry of the chain, else back; the chunk's rollover at 96 ticks; the camera from
//! the chunk tick's record; each actor at key frames `ct/2` and `ct/2 + 1`, blended by `(ct & 1)/2` (all the way on
//! an odd tick with a cut), at its track's lerp.
//!
//! **The end** (`0x3711e8`): the actors deleted (their class slots given back), the 0xcb mobys shown, Ratchet idle
//! (`0x2c8e30`) on the ground under him (within 4.5), the play camera's fov.
//!
//! Not ported: the speech (`0x32ea38`, the scene's audio start), the music pause and resume, the subtitles' other
//! languages, the attract-mode list (`0x1bef40` word 0), the end's teleport (`0x1bca86`) and callback (`0x1a8fd0`),
//! the scene lighting and shadows of the actors, the modes 3..9, the class 0xf6b actor's head node (`0x2d51f8`: 0.92 on
//! list 24), the glow and sparkle of the scene's Clank (`0x2a7170`'s `+0x78`, `0x2a7e60`).

use crate::hero::physics::*;
use rc_formats::scene::{Scene, Subtitle};
use crate::pad::{button, PadState};
use crate::scene_camera::{scene_camera, SceneCamera};
use std::sync::Arc;

/// `0x2a0e40`: the actors' big heads (cheat byte 0): class, joint list, scale.
pub const ACTOR_HEADS: [(i16, u8, f32); 12] = [
    (0x0a9a, 0, 2.5), (0x0b2a, 8, 2.5), (0x1314, 0, 2.5), (0x0c49, 1, 2.5), (0x0ce0, 1, 2.5), (0x0e23, 1, 2.5),
    (0x09b5, 7, 2.5), (0x0b0a, 5, 2.5), (0x09ca, 4, 2.5), (0x0d0e, 4, 2.5), (0x0ea3, 1, 2.5), (0x0ccf, 0, 2.0),
];
/// `0x22f580`: the pool of their nodes (7 of 0x40).
const HEAD_NODES: usize = 7;

pub const PLAY: i32 = 0;
pub const MOVIE: i32 = 1;
pub const SCENE: i32 = 2;
/// `0x1a8f08` with no request.
pub const NONE: i32 = -2;

/// The queue `0x1bef40`.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    ring: [(i32, bool); 5],
    write: usize,
    read: usize,
    count: usize,
    /// `+0x44`: a chain is playing.
    pub busy: bool,
    /// `+0x3c`: the chain was skipped.
    pub skipped: bool,
}

impl Queue {
    /// `0x2f4ee8`: `id` queued, unless the ring is full or a chain plays.
    pub fn push(&mut self, id: i32) -> bool {
        if self.count == 5 || self.busy { return false; }
        self.ring[self.write] = (id, rc_formats::disc::scene::is_scene(id));
        self.write = (self.write + 1) % 5;
        self.count += 1;
        true
    }

    /// `0x2f4e48`.
    fn pop(&mut self) -> Option<(i32, bool)> {
        if self.count == 0 { return None; }
        self.count -= 1;
        if self.count == 0 { self.busy = false; }
        let e = self.ring[self.read];
        self.ring[self.read] = (-1, false);
        self.read = (self.read + 1) % 5;
        Some(e)
    }

    /// `0x2f4f80`: the entries still queued are marked seen.
    fn mark_seen(&self, seen: &mut [bool]) {
        let mut i = self.read;
        for _ in 0..self.count {
            let id = self.ring[i].0;
            if (0..0xb1).contains(&id) { if let Some(s) = seen.get_mut(id as usize) { *s = true; } }
            i = (i + 1) % 5;
        }
    }

    /// `0x2f5000`: the rest marked seen and dropped.
    pub fn clear(&mut self, seen: &mut [bool]) {
        self.mark_seen(seen);
        *self = Queue::default();
    }
}

/// One actor's pose this tick (`0x3716f8`): its moby, the sequence slot its class plays it in, the chunk's actor
/// record, the key frames and blend, the place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub moby: usize,
    pub o_class: i16,
    pub slot: u8,
    pub chunk: usize,
    pub actor: usize,
    pub frame_a: u8,
    pub frame_b: u8,
    pub t: f32,
    pub pos: V3,
}

/// The scene being played (`0x1bca40..`).
#[derive(Clone, Debug)]
pub struct Player {
    pub id: i32,
    pub scene: Arc<Scene>,
    /// `0x1bca74` / `0x1bca78` / `0x1bca7c`: the tick, the chunk's tick, the chunk.
    pub tick: i32,
    pub chunk_tick: i32,
    pub chunk: usize,
    /// `0x1bca98`.
    pub done: bool,
    /// `0x1bcbcc`: the actors' mobys and their class slots.
    pub actors: Vec<(usize, u8)>,
    /// The big-head nodes linked this scene ([`Scenes::actor_heads`]): the actors' pool `0x22f580` (7) used, and
    /// Clank's node `0x1b1690` taken.
    pub head_nodes: usize,
    pub clank_node: bool,
    /// `0x1a8fc8`: the camera drawn back along its forward row by this (0 none; [`Scenes::actor_heads`]).
    pub cam_back: f32,
}

impl Player {
    pub fn end_tick(&self) -> i32 { self.scene.end_tick() }
}

/// What the engine does for a mode change.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Load scene `id` (its level record) and call [`Scenes::start_scene`].
    StartScene(i32),
    /// Play movie `id` (its row: [`rc_formats::disc::scene::record_of`]); then [`Scenes::movie_done`].
    StartMovie(i32),
    /// The scene ended: [`Scenes::end_scene`] has run; the actors' class slots go back.
    EndedScene,
}

/// This tick's view of the scene for the engine.
#[derive(Clone, Debug)]
pub struct Frame {
    pub camera: SceneCamera,
    pub poses: Vec<Pose>,
    /// The chunk changed this tick: the class slots point at its sequences.
    pub new_chunk: bool,
    pub subtitle: Option<Subtitle>,
}

/// The modes and the scenes.
#[derive(Clone, Debug)]
pub struct Scenes {
    pub queue: Queue,
    /// `0x1a8f00` / `0x1a8f08` and the request's arguments `$gp − 0x4bb8` / `− 0x4bb4`.
    pub mode: i32,
    pub pending: i32,
    pub arg: (i32, i32),
    /// `0x1b2010`: the modes to go back to.
    stack: Vec<i32>,
    /// `0x1a8fcc`: the blackout into a scene; `0x1b1860`: the fade (1 black); `0x1b8e68`: its fade back in per tick
    /// (`0x2d9d68(n)`: 1/n, 0 none; the camera update steps it, [`Scenes::fade_step`]).
    pub zoom: f32,
    pub fade: f32,
    pub fade_in: f32,
    /// `0x1b8e6c` / `0x1b8e70` (L07 `0x1b92ac` / `0x1b92b0`): the fade's target (1 a fade out, [`Scenes::fade_out`];
    /// 0 back in) and the ticks it holds there before it comes back.
    pub fade_to: f32,
    pub fade_hold: i32,
    /// `0x1b1868`: the letterbox wanted; `0x1b186c`: its bars' height (pixels, at most 0x34; `0x2e82c0`).
    pub letterbox: bool,
    pub bars: i32,
    pub player: Option<Player>,
    /// The movie playing (mode 1).
    pub movie: Option<i32>,
    /// The player plays one of the ship's scenes (mode 6's take-off or landing, `0x364260` subs 0 / 3: crate::travel):
    /// the fade comes in by 0.125 a tick, any button past tick 12 with the fade in skips (the take-off to its last 30
    /// ticks, the landing out over 5), and no letterbox.
    pub space: Option<SpaceScene>,
}

/// The ship scene's part of the mode-6 frame (`0x364260`): which (0 the take-off, 3 the landing), and the landing's
/// skip (`0x152c6c`: the tick it started at, −5 within the first 5 ticks; the fade then grows 0.2 a tick, and at 1 the
/// scene ends).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceScene {
    pub sub: i32,
    pub skip_at: Option<i32>,
}

impl Default for Scenes {
    fn default() -> Self {
        Scenes { queue: Queue::default(), mode: PLAY, pending: NONE, arg: (0, 0), stack: Vec::new(), zoom: 0.0, fade: 0.0, fade_in: 0.0, fade_to: 0.0, fade_hold: 0, letterbox: false, bars: 0, player: None, movie: None, space: None }
    }
}

impl Scenes {
    /// `0x2d9d98` (in the camera update; L07 `0x2cfc98`): the fade toward its target by its rate; there, once its hold
    /// is out (`0x2eeab0`), back in (target 0); in and back at 0, the rate off. `0x2e82c0` (each drawn frame): the
    /// letterbox's bars.
    pub fn fade_step(&mut self) {
        if self.fade_in != 0.0 {
            approach(self.fade_to, self.fade_in, &mut self.fade);
            if self.fade == self.fade_to && self.fade_hold_out() { self.fade_to = 0.0; }
            if self.fade_to <= 0.0 && self.fade <= 0.0 { self.fade_in = 0.0; }
        }
    }

    /// `0x2eeab0(&hold)` = 1: the hold was out already (else one down).
    fn fade_hold_out(&mut self) -> bool {
        if self.fade_hold == 0 { return true; }
        self.fade_hold = self.fade_hold.max(1) - 1;
        false
    }

    /// `0x2cfc50(n, hold)` (L07; L02 `0x2dd2e8`): a fade out to black over `n` ticks that holds `hold` ticks and comes
    /// back in at the same rate; nothing while one is under way.
    pub fn fade_out(&mut self, n: f32, hold: i32) {
        if self.fade_to == 0.0 {
            self.fade_in = 1.0 / n;
            self.fade_to = 1.0;
            self.fade_hold = hold;
        }
    }

    /// `0x2e82c0`: the bars grow a pixel a frame to 0x34 while the letterbox is wanted, else shrink.
    pub fn bars_step(&mut self) {
        if self.letterbox { if self.bars < 0x34 { self.bars += 1; } } else if 0 < self.bars { self.bars -= 1; }
    }

    /// `0x371ba8`: a scene asked for or playing.
    pub fn in_scene(&self) -> bool { self.pending == SCENE || self.mode == SCENE }

    /// `0x32c5f0(mode, push, a, b)`: a mode asked for (none pending; with `push` at most 8 deep; Ratchet alive).
    /// Returns 0, or why not (< 0).
    pub fn request(&mut self, mode: i32, push: bool, a: i32, b: i32, hp: i32) -> i32 {
        let mut r = if self.pending == NONE { 0 } else { -1 };
        if push && 7 < self.stack.len() { r = -2; }
        if hp == 0 { r = -1; }
        if r == 0 {
            self.pending = mode;
            self.arg = (a, b);
            if push { self.stack.push(self.mode); }
        }
        r
    }

    /// `0x32c780`: back to the mode before.
    pub fn pop(&mut self, hp: i32) -> bool {
        if hp == 0 || self.pending != NONE { return false; }
        let Some(m) = self.stack.pop() else { return false };
        self.pending = m;
        self.arg = (0, 0);
        true
    }

    /// `0x2f5030`: the chain's next entry asked for (a scene with its id first, a movie its id second; replacing the
    /// mode while one plays, else pushed).
    pub fn start_queue(&mut self, hp: i32) -> bool {
        if self.queue.count == 0 { return false; }
        self.queue.skipped = false;
        self.queue.busy = true;
        let Some((id, scene)) = self.queue.pop() else { return false };
        let push = !(self.mode == MOVIE || self.mode == SCENE);
        let r = if scene { self.request(SCENE, push, id, 0, hp) } else { self.request(MOVIE, push, 0, id, hp) };
        if r < 0 { self.queue = Queue::default(); }
        r == 0
    }

    /// `0x32c858`, at the top of each frame: a pending mode taken (the old one left first). Returns what the engine
    /// is to do.
    pub fn switch(&mut self, hp: i32) -> Vec<Change> {
        let mut out = Vec::new();
        if self.pending == NONE || hp == 0 { return out; }
        let mut wait = false;
        if self.mode == SCENE { out.push(Change::EndedScene); }
        if self.mode == MOVIE { self.movie = None; }
        match self.pending {
            MOVIE => {
                self.movie = Some(self.arg.1);
                out.push(Change::StartMovie(self.arg.1));
            }
            SCENE => {
                if self.mode == MOVIE || self.mode == SCENE {
                    out.push(Change::StartScene(self.arg.0));
                } else {
                    approach(1.2, 0.1, &mut self.zoom);
                    if 1.0 < self.zoom { self.fade = 1.0; }
                    if 1.2 <= self.zoom {
                        out.push(Change::StartScene(self.arg.0));
                    } else {
                        wait = true;
                    }
                }
            }
            _ => {}
        }
        if !wait {
            self.mode = self.pending;
            self.pending = NONE;
        }
        out
    }

    /// `0x370e08` with the scene's data: the scene starts (module docs). `actors` are the mobys the engine made for
    /// the chunk's actors (class 0: Ratchet's) with their class slots.
    pub fn start_scene(&mut self, id: i32, scene: Arc<Scene>, actors: Vec<(usize, u8)>, seen: &mut [bool]) {
        if (0..0xb1).contains(&id) { if let Some(s) = seen.get_mut(id as usize) { *s = true; } }
        self.queue.mark_seen(seen);
        self.fade = 1.0;
        self.zoom = 0.0;
        self.mode = SCENE;
        // A ship scene (`0x361d08`) has no letterbox.
        self.letterbox = self.space.is_none();
        self.bars = if self.space.is_none() { 0x34 } else { 0 };
        // `0x370e08`: the nodes cleared (`0x1b1650` / `0x1b1690` / `0x22f580`), `0x1a8fc8` = 0.
        self.player = Some(Player { id, scene, tick: 0, chunk_tick: 0, chunk: 0, done: false, actors, head_nodes: 0, clank_node: false, cam_back: 0.0 });
    }

    /// `0x371bd8`, a movie's start: its id marked seen (below 0xb1, the scene bits `0x139768`: the pause's movie list
    /// reads them), and the chain's rest (`0x2f4f80`).
    pub fn start_movie(&self, id: i32, seen: &mut [bool]) {
        if (0..0xb1).contains(&id) { if let Some(s) = seen.get_mut(id as usize) { *s = true; } }
        self.queue.mark_seen(seen);
    }

    /// `0x371bd8`'s end: the movie over (or skipped), the chain's next, else back.
    pub fn movie_done(&mut self, skipped: bool, hp: i32, seen: &mut [bool]) {
        if skipped {
            self.queue.skipped = true;
            self.queue.clear(seen);
        } else if self.start_queue(hp) {
            return;
        }
        self.pop(hp);
    }

    /// `0x3716f8`'s scene part, after the world's update: the tick (module docs). `None` once done.
    pub fn tick(&mut self, pad: &PadState, level: i32, beaten: bool, hp: i32, seen: &mut [bool]) -> Option<Frame> {
        let p = self.player.as_mut()?;
        if p.done { return None; }
        p.tick += 1;
        p.chunk_tick += 1;
        let end = p.end_tick();
        let mut skip = false;
        if let Some(sp) = self.space.as_mut() {
            // `0x364260` subs 0 / 3: the fade in by 0.125; any button (`0x138324 & 0x9ff`) past tick 12 with the fade
            // in, before the last 30 ticks, skips: the take-off jumps to its last 30 ticks (behind a 4-frame fade
            // `0x2e7c90(4)`, the fade back at 1); the landing fades out over 5 ticks from where it was and ends.
            // The flight between the planets (sub 2, `0x363360`): the fade in by 0.25, no skipping.
            approach(0.0, if sp.sub == 2 { 0.25 } else { 0.125 }, &mut self.fade);
            let any = pad.pressed & 0x9ff != 0 && sp.sub != 2;
            if any && 0xc < p.tick && self.fade == 0.0 && p.tick < end - 0x1e {
                if sp.sub == 0 {
                    p.tick = end - 0x1e;
                    let tpc = p.scene.ticks_per_chunk() as i32;
                    p.chunk = ((p.tick / tpc) as usize).min(p.scene.chunks.len() - 1);
                    p.chunk_tick = p.tick % tpc;
                    self.fade = 1.0;
                } else {
                    sp.skip_at = Some(if p.tick < 5 { -5 } else { p.tick - 1 });
                }
            }
            if sp.sub == 3 {
                if let Some(at) = sp.skip_at {
                    let from = if at == 0 { end - 6 } else { at };
                    if from <= p.tick {
                        self.fade = ((p.tick - from) as f32 * 0.2).min(1.0);
                        if 1.0 < (p.tick - from) as f32 * 0.2 { p.tick = end; }
                    }
                }
            }
        } else {
            if p.tick < 0x12 { approach(0.0, 0.166_666_67, &mut self.fade); }
            if 0x11 < p.tick && self.fade == 0.0 {
                let start = pad.pressed & button::START != 0;
                skip = if (!beaten && 0 < level) || !start {
                    start && pad.held & 0xf == 0xf
                } else {
                    true
                };
            }
        }
        if skip {
            self.queue.skipped = true;
            self.queue.clear(seen);
            p.done = true;
        } else if p.tick < end {
            let tpc = p.scene.ticks_per_chunk() as i32;
            let mut new_chunk = false;
            if tpc <= p.chunk_tick && p.chunk + 1 < p.scene.chunks.len() {
                p.chunk += 1;
                p.chunk_tick = 0;
                new_chunk = true;
            }
            let chunk = &p.scene.chunks[p.chunk];
            let ct = p.chunk_tick;
            let rec = chunk.camera.get(ct as usize).or(chunk.camera.last())?;
            let mut camera = scene_camera(rec);
            // `0x371538` with the actors' big heads (`0x1a7a48`): drawn back along its forward row by `0x1a8fc8`
            // (`0x2ef138(len, v, v)`, `0x2eeea0`), as the last tick's `0x2fd5b0` left it.
            if p.cam_back != 0.0 {
                let f = camera.rows[0];
                let l = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
                let k = if 0.0 < l { p.cam_back / l } else { 0.0 };
                camera.eye = std::array::from_fn(|i| camera.eye[i] + f[i] * k);
            }
            let mut poses = Vec::with_capacity(p.actors.len());
            for (k, &(moby, slot)) in p.actors.iter().enumerate() {
                let Some(a) = chunk.actors.get(k) else { continue };
                let fa = (ct >> 1) as u8;
                let fb = fa.wrapping_add(1);
                let t = if camera.cut && ct & 1 != 0 { 1.0 } else { (ct & 1) as f32 * 0.5 };
                let at = |f: u8| a.positions.get(f as usize).or(a.positions.last()).map_or([0.0; 3], |q| [q[0], q[1], q[2]]);
                let (pa, pb) = (at(fa), at(fb));
                let pos = [0, 1, 2].map(|i| pa[i] * (1.0 - t) + pb[i] * t);
                let o_class = match a.class { 0x215 | 0x10d1 => 0x0d54, c => c as i16 };
                poses.push(Pose { moby, o_class, slot, chunk: p.chunk, actor: k, frame_a: fa, frame_b: fb, t, pos });
            }
            let subtitle = p.scene.subtitle_at(p.tick).cloned();
            return Some(Frame { camera, poses, new_chunk, subtitle });
        } else {
            p.done = true;
            if self.start_queue(hp) { return None; }
        }
        self.pop(hp);
        None
    }

    /// The heads in a scene's tick (`0x3716f8`, after the actors are posed), with the cheat bytes: each actor in order
    /// — Ratchet (class 0) sets his head's scale `$gp − 0x72fc` to 0.875, or 1.57 with byte 1, and Clank's `$gp −
    /// 0x72f8` to 1.0, or 1.8 with byte 3 (`0x2d51f8`; the scene's Ratchet wears the first as his head's node: the
    /// engine's `scene_hero_mods`); with byte 3 the first of Clank's classes (10, 0x1159, 0x57, 0xd6b) takes Clank's
    /// node, `$gp − 0x72f8` on its list 5 (0x57) or 2 (`0x2a7170`); then, with byte 0, every actor without a node yet
    /// whose class is in [`ACTOR_HEADS`] takes a node of the pool (7 a scene) at its list and scale (`0x2fd818` →
    /// `0x2fd5b0`), and on level 6 in the level's scene 1 the camera draws back 0.25 (`0x1a8fc8`, read by the next
    /// tick's camera). The nodes are the actors' [`crate::moby::Moby::joint_scales`].
    pub fn actor_heads(&mut self, world: &mut crate::moby::MobyWorld, posture: &mut crate::hero::posture::Posture, cheats: &[u8; crate::cheats::LEN], level: i32) {
        use crate::cheats::cheat;
        let Some(p) = self.player.as_mut().filter(|p| !p.done) else { return };
        let on = |b: usize| cheats[b] != 0;
        for &(id, _) in &p.actors {
            let Some(m) = world.mobys.get_mut(id) else { continue };
            match m.o_class {
                0 => {
                    posture.head_scale = if on(cheat::BIG_HEAD) { f32::from_bits(0x3fc8_f5c3) } else { 0.875 };
                    posture.clank_head = if on(cheat::CLANK_HEAD) { f32::from_bits(0x3fe6_6666) } else { 1.0 };
                }
                c @ (10 | 0x1159 | 0x57 | 0xd6b) if on(cheat::CLANK_HEAD) && !p.clank_node => {
                    p.clank_node = true;
                    m.joint_scales.push((if c == 0x57 { 5 } else { 2 }, posture.clank_head));
                }
                _ => {}
            }
        }
        if !on(cheat::ACTOR_HEADS) { return; }
        for &(id, _) in &p.actors {
            let Some(m) = world.mobys.get_mut(id) else { continue };
            if !m.joint_scales.is_empty() || !m.manips.is_empty() { continue; }
            let Some(&(_, list, scale)) = ACTOR_HEADS.iter().find(|h| h.0 == m.o_class) else { continue };
            if HEAD_NODES <= p.head_nodes { continue; }
            p.head_nodes += 1;
            m.joint_scales.push((list, scale));
        }
        if level == 6 && rc_formats::disc::scene::record_of(p.id) == 1 { p.cam_back = -0.25; }
    }

    /// `0x3711e8`: the scene's end on the game's side (module docs): Ratchet idle, on the ground under him. The
    /// engine deletes the actors it made and gives their class slots back.
    pub fn end_scene(&mut self, hero: &mut crate::hero::Hero, ground: Option<f32>) {
        self.player = None;
        self.zoom = 0.0;
        (self.letterbox, self.bars) = (false, 0);
        // A ship scene's end is the ship mode's (`0x364260`, crate::travel): the fade stays as it was, Ratchet too.
        if self.space.take().is_some() { return; }
        // `0x2d9d68(6)`: back in from black over 6 ticks.
        self.fade = 1.0;
        self.fade_in = 1.0 / 6.0;
        // `0x2c8e30(1)`: the body's idle (Clank's 0x3f as Clank).
        if let Some(s) = hero.idle_state() { hero.request_state(s, true); }
        if let Some(g) = ground {
            if 2.0 < g && (hero.pos[2] - g).abs() < 4.5 { hero.pos[2] = g; }
        }
    }
}

/// The scene actor and view drawn on a monitor in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneMonitor {
    pub actor: usize,
    /// The offscreen view's eye and its rows (forward, left, up).
    pub eye: V3,
    pub rows: [V3; 3],
    /// Bottom and top on one side of the monitor, then bottom and top on the other side.
    pub corners: [V3; 4],
    pub uvs: [[f32; 2]; 4],
}

/// The render target descriptor's camera and texel scale (e.g. Aranos `0x27e580` and Oozla `0x27f810`).
const MONITOR_EYE: V3 = [5.7, 0.0, 2.4];
const MONITOR_ANGLES: V3 = [0.0, 0.0, -std::f32::consts::PI];
const MONITOR_UV_SCALE: f32 = 0.99;

/// The quad on the ship 0x0d54 in its own frame (Aranos `gp−0x5c10`, shared story `gp−0x2a30`).
const SHIP_MONITOR: [V3; 4] = [
    [0.510_85, 0.159_62, 1.872_69], [0.554_86, 0.159_62, 2.167_56],
    [0.510_85, -0.159_62, 1.872_69], [0.554_86, -0.159_62, 2.167_56],
];
/// The class 0x0fa0 monitor (Oozla `gp−0x5bd0`, Siberius/Array `gp−0x5c10`, level 12 `gp−0x5be0`).
const STANDING_MONITOR: [V3; 4] = [
    [0.05, 0.776_30, -0.350_97], [0.05, 0.776_30, 0.347_56],
    [0.05, -0.775_37, -0.350_97], [0.05, -0.775_37, 0.347_56],
];
/// The wall screen on Dobbo's scene actor 0x0e10 (`gp−0x5c00`).
const DOBBO_MONITOR: [V3; 4] = [
    [0.196, 1.388, 1.508], [0.197, 1.388, 2.759],
    [0.196, -1.391, 1.508], [0.197, -1.391, 2.759],
];

impl Scenes {
    /// The original scene callbacks choose an actor to render alone into a 256×256 target and place it on a
    /// monitor quad (`0x2e6350`). Most monitor bases are the mount's moby rows. On Siberius and the Jamming
    /// Array the monitor's root bone supplies its animated rotation instead.
    pub fn monitor(
        &self,
        level: i32,
        world: &crate::moby::MobyWorld,
        camera: V3,
        root_rotation: impl FnOnce(&crate::moby::Moby) -> Option<[V3; 3]>,
    ) -> Option<SceneMonitor> {
        let p = self.player.as_ref().filter(|p| self.mode == SCENE && !p.done)?;
        let actor_id = |i: usize| p.actors.get(i).map(|a| a.0).filter(|&i| i < world.mobys.len());
        let actor_at = |i| actor_id(i).and_then(|id| world.mobys.get(id));
        let ship = || p.actors.iter().filter_map(|a| world.mobys.get(a.0)).find(|m| m.o_class == 0x0d54);
        // L01 `0x2f2ba0` / L12 `0x300980`: the placed monitor nearest the origin.
        let placed_monitor = || world.mobys.iter().filter(|m| m.instance.is_some() && m.o_class == 0x0fa0)
            .min_by(|a, b| dot(a.pos, a.pos).total_cmp(&dot(b.pos, b.pos)));
        let tick = p.tick;
        let (actor, mount, local, eye, bias, use_root) = match (level, p.id) {
            (0, 0x21) if (0xdc..=0x172).contains(&tick) => (1, ship()?, SHIP_MONITOR, MONITOR_EYE, 0.15, false),
            (_, 0xa9) if (0x32..=0x270f).contains(&tick) => (1, ship()?, SHIP_MONITOR, MONITOR_EYE, 0.15, false),
            // Oozla's Fizzwidget transmission (0x2f2c68).
            (1, 0x29) if tick < 0x5d7 => (1, placed_monitor()?, STANDING_MONITOR, MONITOR_EYE, 0.0, false),
            // Siberius (0x2f3740) and the Jamming Array (0x2fd588).
            (7, 0x51) if tick < 0x62d => (2, actor_at(4)?, STANDING_MONITOR, MONITOR_EYE, 0.0, true),
            (7, 0x52) if tick < 0x50 => (2, actor_at(4)?, STANDING_MONITOR, MONITOR_EYE, 0.0, true),
            (26, 0xa7 | 0xa8) if tick < 0x597 => (1, actor_at(2)?, STANDING_MONITOR, MONITOR_EYE, 0.0, true),
            // Dobbo (0x2f9548), the ship scenes in orbit on level 10 (0x317d00), and level 12 (0x300a48).
            (9, 0x62) if (1..=0x270f).contains(&tick) => (2, actor_at(3)?, DOBBO_MONITOR, MONITOR_EYE, 0.05, false),
            (10, 0x69) if (1..=0x4d8).contains(&tick) => (3, ship()?, SHIP_MONITOR, MONITOR_EYE, 0.15, false),
            (10, 0x6a) if (1..=0x190).contains(&tick) => (3, ship()?, SHIP_MONITOR, MONITOR_EYE, 0.15, false),
            (12, 0x72) if tick < 0x925 => (2, placed_monitor()?, STANDING_MONITOR, [2.77, 0.0, 1.5], 0.0, false),
            (12, 0x73) if tick < 0x3c => (2, placed_monitor()?, STANDING_MONITOR, [2.77, 0.0, 1.5], 0.0, false),
            _ => return None,
        };
        let actor = actor_id(actor)?;
        let (rows, size) = match (level, p.id) {
            (9, 0x62) => (euler_rows([0.0, 0.0, f32::from_bits(0xbfc8_f5c3)]), 1.0),
            _ if mount.o_class == 0x0fa0 => {
                let size = mount.scale / world.class(mount.o_class)?.scale;
                (if use_root { root_rotation(mount)? } else { mount.rows }, size)
            }
            _ => (mount.rows, 1.0),
        };
        let corners = local.map(|p| {
            let corner = add(mount.pos, scale(through(&rows, p), size));
            add(corner, set_len(sub(camera, corner), bias))
        });
        let rows = euler_rows(MONITOR_ANGLES);
        let lo = 0.5 - MONITOR_UV_SCALE * 0.5;
        let hi = 0.5 + MONITOR_UV_SCALE * 0.5;
        Some(SceneMonitor { actor, eye, rows, corners, uvs: [[lo, hi], [lo, lo], [hi, hi], [hi, lo]] })
    }
}
