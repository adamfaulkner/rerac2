//! The front end's pages past the main menu (game mode 3, the page loop `0x2cb860`) and the card dialog in front of
//! them (mode 4 kind 1: update `0x287140`, draw `0x286378`): New Game's save slots, Load's, and the overwrite
//! question. Spec: docs/plan/bringup.md §7.
//!
//! **Opening** (the main menu's rows, `0x2d67c0`): New Game (kind 4) and Load (kind 5) play sound 4, raise the card
//! monitor's "a save / a load is asked" flag (`0x1a7424` 2 / 4) and open the card dialog with the page to show once
//! the card is ready ([`Menus::new_game`], [`Menus::load_game`]).
//!
//! **The card dialog** ([`Dialog`]): the monitor's status (crate::memcard) picks its text and buttons. Ready (1) or
//! data found (0x10) opens the page; the questions (no save data: create it? unformatted: format it?) set the flags
//! the monitor acts on; "continue without saving" starts a new game from the blank save; going back returns to the
//! main menu.
//!
//! **The pages** (rects `{cx, cy, w, h}` per panel, `0x2ccc18`: a panel's box is `cx − w/2, cy − h/2, w, h`):
//! * New Game `0x260ec8`: the slots (update `0x2de168`, draw `0x2de768`), the selected slot's planet (`0x2dd638`),
//!   the buttons (`0x2d9718` over the rows `0x1ab738`), the card's message (`0x2db700`). An empty slot is saved at
//!   once, a used one asks first (page `0x2610e8`); ○ starts without saving; △ goes back.
//! * Load `0x260d98`: the slots (update `0x2ddd30`), the planet, the card's message. ✕ on a used slot loads it.
//! * The overwrite question `0x2610e8` (`0x2dc8a8` / `0x2dc940`, buttons `0x2caaa8`): ○ yes, △ no.
//!
//! **The slot column** (the front end's window object `+0x3cea0`: built `0x33a678`, updated `0x33a8f0`, drawn
//! `0x33a9f8`): GUI sprites 0xc8..0xca at (256, 212), the page's title above (hidden on the overwrite question),
//! Load's two button labels under it, and the selection, sprite 0xd6 at the selected slot, pulsing.
//!
//! **Options** (the main menu's kind 3 row, page `0x259568`; its list widget `0x343028`: frame sprites 0xcd / 0xce,
//! the selection 0x95, the rows `0x261570`, an icon per row): 16:9, Vibration and Subtitles, each a toggle page
//! (`0x33d1f8`, `0x33eb58`, `0x33e4c0`: a window of sprites 0x8b..0x8d, its title, "✕ Toggle" / "△ Exit" and the
//! setting's line), then the port's own Port Options ([`port`]). Progressive Scan (a PS2 video-mode test) is left
//! out; 16:9 is the port's aspect (4:3 or 16:9) as well as the game's byte `0x1a7bb9`.
//!
//! The pause's Special row and its pages (the Specials Menu, Skill Points, Cheats): [`special`].
//!
//! Not drawn yet: the dialog frame's GUI-sprite border (`0x339398`).

pub mod port;
pub mod special;
pub mod upgrade;

use crate::front_end::Assets;
use crate::gui::{self, text_box, Quad, Tex, TextBox};
use crate::memcard::{status, MemCard, Preview, TYPE_PS2};
use crate::save::{self, SaveData, Scope};
use port::{PortValues, Setting, ENTRIES};
use rc_formats::disc::menu_tables::{Grid, MenuTables};
use rc_formats::disc::toc::PictureTable;
use rc_formats::disc::boot::MenuRow;

/// Pad bits (`0x138344`).
mod pad {
    pub const TRIANGLE: u16 = 0x10;
    pub const CIRCLE: u16 = 0x20;
    pub const CROSS: u16 = 0x40;
    pub const SELECT: u16 = 0x100;
    pub const START: u16 = 0x800;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const LEFT: u16 = 0x8000;
    pub const DOWN: u16 = 0x4000;
}

/// Texts.
mod text {
    pub const EMPTY: u32 = 0x2daa;
    pub const OVERWRITE: u32 = 0x2c8f;
    pub const SAVING: u32 = 0x2c92;
    pub const LOADING: u32 = 0x2c93;
    pub const CHECKING: u32 = 0x2c96;
    pub const PLANET: u32 = 0xb44;
    pub const CONTINUE: u32 = 0x31c3;
    pub const YES_CROSS: u32 = 0x31c7;
    pub const YES_CIRCLE: u32 = 0x31c8;
    pub const NO_TRIANGLE: u32 = 0x31c4;
    pub const GO_BACK: u32 = 0x2c7e;
    pub const CONTINUE_ANYWAY: u32 = 0x2c81;
}

/// The icons (`FUN_0028edf0(id, frame)`): the slot's clock, its count and its date (frames 3, 4, 2), the bolt, the
/// page's picture.
pub const ICON_SLOT: u16 = 0xe99d;
pub const ICON_BOLT: u16 = 0x7567;
pub const ICON_PICTURE: u16 = 0xeaa9;

/// The slot list's layout (`0x1abc58`).
mod slots {
    pub const LINE: i32 = 21;
    pub const GAP: i32 = 27;
    pub const ICON: f32 = 16.0;
    pub const SECOND_ICON: i32 = 0x50;
    pub const X: i32 = 29;
    pub const Y: i32 = 2;
    pub const PICTURE: [f32; 4] = [356.0, 280.0, 104.0, 110.0];
    pub const PICTURE_ALPHA: u8 = 100;
    pub const BOLTS_X: i32 = 84;
    /// The thousands mark's offset (comma; full stop for languages 3, 4, 5) and the digits' pitch.
    pub const COMMA: (i32, i32) = (1, 2);
    pub const STOP: (i32, i32) = (0, 2);
    pub const DIGIT: f32 = 11.6;
}

/// The planets' names and places (`0x258d50`: per level the planet and the place; −1 none).
const PLANETS: [(u32, i32); 27] = [
    (0xb45, 0xb2b), (0xb46, 0xb2c), (0xb47, 0xb2d), (0xb48, 0xb2e), (0xb49, 0xb2f), (0xb4a, 0xb30), (0xb4b, 0xb31),
    (0xb4c, 0xb32), (0xb4d, 0xb33), (0xb4e, 0xb34), (0xb4f, 0xb35), (0xb50, 0xb36), (0xb51, 0xb37), (0xb52, 0xb38),
    (0xb53, 0xb39), (0xb54, 0xb3a), (0xb55, 0xb3b), (0xb56, 0xb3c), (0xb57, 0xb3d), (0xb58, 0xb3e), (0xb59, 0xb3f),
    (0xb5a, 0xb40), (0xb5b, 0xb41), (0xb5c, 0xb42), (0xb5d, 0xb43), (0x1b23, -1), (0x1b24, 0x1b22),
];

/// A panel's box from its page rect `{cx, cy, w, h}` (`0x2ccc18`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

const fn rect(cx: i32, cy: i32, w: i32, h: i32) -> Rect { Rect { x: cx - w / 2, y: cy - h / 2, w, h } }

/// The panels' rects on the save / load pages (`0x260ec8`, `0x260d98`, `0x2610e8`).
const SLOTS: Rect = rect(90, 57, 112, 23);
const PLANET: Rect = rect(490, 237, 322, 44);
const BUTTONS: Rect = rect(460, 400, 528, 250);
const MESSAGE: Rect = rect(324, 162, 307, 101);
const QUESTION: Rect = rect(420, 260, 460, 330);
const ANSWERS: Rect = rect(438, 325, 230, 200);

/// New Game's button rows (`0x1ab738`): "✕ Select file", "○ Continue without saving", "△ Exit".
const NEW_GAME_ROWS: [u32; 3] = [0x2c32, 0x2dc6, 0x2be5];

/// The slot column (`0x33a678`): its place, its sprites and their colours (`0x1adc50`, `0x1add18`), the title's
/// and the labels' offsets (`0x33c078`), the selection's sprite, offset and step (`0x1adc68`..`0x1adc70`).
mod window {
    pub const AT: [f32; 2] = [256.0, 212.0];
    pub const SPRITES: [(u32, u32); 3] = [(0xc8, 0x6044_2d00), (0xc9, 0x6024_1700), (0xca, 0x55f0_c070)];
    pub const TITLE: [f32; 2] = [64.0, -164.0];
    pub const EXIT: [f32; 2] = [10.0, 99.0];
    pub const SELECT: [f32; 2] = [10.0, 136.0];
    pub const SELECTION: u32 = 0xd6;
    pub const SELECTION_AT: [f32; 2] = [-169.0, -138.0];
    pub const SELECTION_STEP: f32 = 90.0;
    /// "Save Game", "Load Game", "✕ Select file", "△ Exit".
    pub const SAVE_GAME: u32 = 0x2c34;
    pub const LOAD_GAME: u32 = 0x2c33;
    pub const SELECT_FILE: u32 = 0x2c32;
    pub const EXIT_TEXT: u32 = 0x2be5;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    NewGame,
    Load,
    /// "A save game already exists in the file you have selected. Overwrite?" (`0x2610e8`).
    Overwrite,
    Options,
    Toggle(Toggle),
    Port,
    /// In the game: the pause list (mode 3 kind 1, level 00 page `0x281d48`), its Options (`0x2844b0`), the save
    /// page (kind 4) and the quit question (mode 4 kind 9).
    Pause,
    PauseOptions,
    Save,
    Quit,
    /// The in-game Options' setting pages (level 00 `0x433e28` Sound, `0x4334c8` Camera, `0x4347a0` Controls).
    Sound,
    Camera,
    Controls,
    /// The pause's Weapons page (level 00 `0x43d698` / `0x43dba0` / `0x43e640`): the 4 × 6 grid of the weapons.
    Weapons,
    /// The pause's Gadgets page (`0x43c410` / `0x43cf08` / `0x43d568`): the hand items, the packs and the boots.
    Gadgets,
    /// The pause's Items page (`0x43a968` / `0x43b3e8` / `0x43c2d8`): the items had and the collectables' counters.
    Items,
    /// The pause's Help page (`0x283288`: the in-game Options list in its Help mode, `0x438538(0)`).
    Help,
    /// A Help topic's page (Weapons `0x285978`, Gadgets `0x285b78`).
    HelpTopic(HelpTopic),
    /// The pause's Specials Menu (`0x284698`: the in-game list in its mode 2) and its Skill Points (`0x284950`) and
    /// Cheats (`0x284820`) pages ([`special`]).
    Special,
    SkillPoints,
    Cheats,
    /// The Specials Menu's Movies page (`0x284b40`) and its list of the game's movies (`0x284cd8`) ([`special`]).
    Movies,
    MovieList,
}

/// The Help pages' item list (`+0x3c480`: `0x43a188` / `0x43a6d0` / `0x43a820`; its list `+0x2c8`: `0x439e98` /
/// `0x4398a0` / `0x439b10`) at (251, 210): the page's sprites, "Weapons Help" / "Gadgets Help", the items had in a
/// column scrolling 4 pixels a frame (the selected one boxed, the others fading with their distance), the selected
/// one's name, "△ Exit"; its description (the page's rect 1) and picture (rect 8).
mod help_items {
    pub const AT: [f32; 2] = [251.0, 210.0];
    pub const SPRITES: [(u32, u32); 3] = [(0x99, 0x6044_2d00), (0x9a, 0x6024_1700), (0x9b, 0x55f0_c070)];
    pub const TITLE_AT: [f32; 2] = [-131.0, -182.0];
    pub const NAME_AT: [f32; 2] = [-110.0, 152.0];
    pub const EXIT_AT: [f32; 2] = [215.0, 157.0];
    pub const LIST_AT: [f32; 2] = [-216.0, -24.0];
    /// The icons' size and spacing, the scroll's step, the rows shown each side, the fade's slope (`gp−0xb0c`..).
    pub const ICON: f32 = 32.0;
    pub const SPACING: i32 = 40;
    pub const STEP: i32 = 4;
    pub const VISIBLE: usize = 6;
    pub const FADE: f32 = 1.4;
    /// The icons' colour (`0x1ae4f0`), a mega weapon's (`0x1ae500`); the selection's box (`0x439f90`).
    pub const COLOURS: [u32; 2] = [0x60f0_f0b0, 0x6029_a1ff];
    pub const BOX: (u32, u32) = (0x6024_1700, 0x55f0_c070);
    pub const DESCRIPTION: [i32; 4] = [87, 65, 142, 270];
    pub const PICTURE: [f32; 4] = [238.0, 60.0, 225.0, 153.0];
    /// "Help".
    pub const HELP: u32 = 0x2beb;
}

/// The Help Moves page (`0x2841b0`): the frame (`0x34f2b8`: sprites 0x96..0x98 at (256, 206), "Moves", "△ Exit"),
/// the moves' list (`0x350398` / `0x352f88`, flags 0x410: font 1, rows centred on the rect's centre 22 apart, the
/// selection yellow, scrolling 4 pixels a frame to keep it in), its description (`0x34f478`, rect 2) and picture
/// (rect 4: the Moves table's row after the move's).
mod moves {
    pub const AT: [f32; 2] = [256.0, 206.0];
    pub const SPRITES: [(u32, u32); 3] = [(0x96, 0x6044_2d00), (0x97, 0x6024_1700), (0x98, 0x55f0_c070)];
    pub const TITLE: (u32, [f32; 2]) = (0x2bf8, [-130.0, -181.0]);
    pub const EXIT_AT: [f32; 2] = [215.0, 157.0];
    /// The list's rect (centre x, top, height): rows from 9 below the top, 22 apart (a line of 14 and 8), clipped 4 in.
    pub const LIST: [i32; 3] = [100, 65, 310];
    pub const FIRST: i32 = 9;
    pub const PITCH: i32 = 22;
    pub const LINE: i32 = 14;
    pub const SELECTED: u32 = 0x8020_ffff;
    pub const DESCRIPTION: [i32; 4] = [268, 227, 210, 128];
    pub const PICTURE: [f32; 4] = [243.0, 56.0, 226.0, 153.0];
    /// The rows (`0x2842e0`) and their descriptions (`0x1aad98`).
    pub const ROWS: [u32; 15] = [0x32d5, 0x32cf, 0x32d2, 0x2c0c, 0x2c0d, 0x2c0e, 0x2c0f, 0x2c10, 0x2c11, 0x2c12, 0x32d1, 0x32d0, 0x32d6, 0x2c14, 0x2c13];
    pub const DESCRIPTIONS: [u32; 15] = [0x2c15, 0x2c16, 0x2c17, 0x2c18, 0x2c19, 0x2c1a, 0x2c1b, 0x2c1c, 0x2c1d, 0x2c1e, 0x2c1f, 0x2c21, 0x2c20, 0x2c26, 0x2c25];
}

/// The Help Controls page (`0x286948`): the window (`0x34f580`: sprites 0x8b..0x8d at (256, 206), the first two at
/// keyframe 0.9), "Controls", "△ Exit" (centred), and the pad's two halves (`0x355430`) for the controller
/// configuration (`0x1a7bbc`, through `gp−0x31c0`).
mod help_controls {
    use crate::save::{SaveData, Scope};
    pub const AT: [f32; 2] = [256.0, 206.0];
    pub const SPRITES: [(u32, u32, f32); 3] = [(0x8b, 0x6044_2d00, 0.9), (0x8c, 0x55f0_c070, 0.9), (0x8d, 0x80ff_de8d, 0.0)];
    pub const TITLE: (u32, [f32; 2]) = (0x2bf7, [0.0, -143.0]);
    pub const EXIT_AT: [f32; 2] = [0.0, 128.0];
    pub const PICTURES: [[f32; 4]; 2] = [[10.0, 105.0, 246.0, 181.0], [256.0, 105.0, 246.0, 181.0]];
    const CONFIGS: [u16; 6] = [0, 0, 1, 2, 4, 3];

    pub fn config(save: &SaveData) -> u16 { CONFIGS[(save.u8(Scope::Global, 0x1a7bbc) as usize).min(5)] }
}

/// The Help item list's state (`+0x14` the selected item, `+0x18` scrolling, `+0x1c` upwards, `+0x90` the offset).
#[derive(Clone, Copy, Debug, Default)]
struct HelpList {
    sel: Option<usize>,
    scrolling: bool,
    up: bool,
    offset: i32,
}

/// The Help list's rows (`0x28a018`: each opens its page) and descriptions (`0x28ed70`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTopic {
    Monsterpedia,
    HelpLog,
    Controls,
    Moves,
    Weapons,
    Gadgets,
    Ship,
}

impl HelpTopic {
    pub const ALL: [HelpTopic; 7] = [HelpTopic::Monsterpedia, HelpTopic::HelpLog, HelpTopic::Controls, HelpTopic::Moves, HelpTopic::Weapons, HelpTopic::Gadgets, HelpTopic::Ship];
    fn text(self) -> u32 { [0x305c, 0x2cb7, 0x2bf7, 0x2bf8, 0x2be7, 0x2be8, 0x30a9][self as usize] }
    fn description(self) -> u32 { [0x305d, 0x2cb8, 0x3114, 0x2c03, 0x2c04, 0x2c05, 0x3113][self as usize] }
}

/// The in-game list (`+0x3c160`, `0x438538`) by mode: 0 Help, 1 Options. Its description panel (the pages' rect 1)
/// and "△ Exit" (right-aligned, `0x34f898` / `0x348248`).
mod list {
    pub const DESCRIPTION: [i32; 4] = [285, 80, 180, 134];
    pub const EXIT_AT: [f32; 2] = [455.0, 293.0];
    /// Help's row icons: `0xea9d` frames 0..6 (`gp−0xc10`, `0x28edd0`).
    pub const HELP_ICON: u16 = 0xea9d;
    /// "Help".
    pub const HELP_TEXT: u32 = 0x2beb;
}

/// A grid of the grid drawer (`0x42e0c8`, its argument block): the table, its size, the icons' and frames' step and
/// origin and the name's place (from the page's base), the cells left out, the body slot whose item gets the light
/// frame (2: none).
struct GridSpec {
    grid: Grid,
    cols: usize,
    rows: usize,
    icon_step: [f32; 2],
    icon_at: [f32; 2],
    frame_step: [f32; 2],
    frame_at: [f32; 2],
    name_at: [f32; 2],
    skip: &'static [usize],
    slot: usize,
}

impl GridSpec {
    fn frame(&self, base: [f32; 2], c: usize, r: usize) -> [f32; 2] {
        [base[0] + self.frame_at[0] + self.frame_step[0] * c as f32, base[1] + self.frame_at[1] + self.frame_step[1] * r as f32]
    }
}

/// The Gadgets page (`0x43c410`'s elements, `0x1ae718`.. / `0x1ae768`..): its sprites, title and labels at
/// (250, 207); its sections' grids (`0x43d240` hand items, `0x43d360` packs, `0x43d468` boots).
mod gadgets {
    use super::GridSpec;
    use rc_formats::disc::menu_tables::Grid;
    pub const AT: [f32; 2] = [250.0, 207.0];
    pub const SPRITES: [(u32, u32); 4] = [(0x59, 0x6044_2d00), (0x5a, 0x6024_1700), (0x5b, 0x55f0_c070), (0x5c, 0x55f0_c070)];
    pub const FRAME: u32 = 0x5d;
    pub const SELECTION: u32 = 0x5e;
    /// "Gadgets" and the labels (centred).
    pub const TITLE: (u32, [f32; 2]) = (0x2be8, [-156.0, -182.0]);
    /// The picture's box (the page's rect 4).
    pub const PICTURE: [f32; 4] = [243.0, 53.0, 234.0, 173.0];
    pub const LABELS: [(u32, [f32; 2]); 5] = [(0x2be5, [30.0, 52.0]), (0x2bf1, [170.0, 52.0]), (0x2bed, [-117.0, -142.0]), (0x2bee, [-117.0, -8.0]), (0x2bf0, [-117.0, 82.0])];
    const STEP: [f32; 2] = [54.0, 46.0];
    const NAME: [f32; 2] = [105.0, 25.0];
    /// By section (`+0x508`): 0 the hand items (3 × 2, cell 3 left out: `0x1ae3c8`), 1 the boots, 3 the packs.
    pub const HAND: GridSpec = GridSpec { grid: Grid::Hand, cols: 3, rows: 2, icon_step: STEP, icon_at: [-173.0, -113.0], frame_step: STEP, frame_at: [-158.0, -95.0], name_at: NAME, skip: &[3], slot: 0 };
    pub const BOOTS: GridSpec = GridSpec { grid: Grid::Boots, cols: 3, rows: 1, icon_step: STEP, icon_at: [-174.0, 113.0], frame_step: STEP, frame_at: [-158.0, 130.0], name_at: NAME, skip: &[], slot: 1 };
    pub const PACKS: GridSpec = GridSpec { grid: Grid::Packs, cols: 2, rows: 1, icon_step: STEP, icon_at: [-120.0, 22.0], frame_step: STEP, frame_at: [-105.0, 40.0], name_at: NAME, skip: &[], slot: 3 };

    pub fn spec(section: usize) -> &'static GridSpec {
        match section {
            1 => &BOOTS,
            3 => &PACKS,
            _ => &HAND,
        }
    }
}

/// The Items page (`0x43a968`'s elements, `0x1ae580`.. / `0x1ae630`..): its sprites, title and "Exit" at (250, 207);
/// its sections' grids (`0x43c1e8` the top pair, `0x43c008` the single cell, `0x43bf18` the main 4 × 2, `0x43c0f8`
/// the counters); the counters' panel (`0x43b8a8`).
mod items {
    use super::GridSpec;
    use rc_formats::disc::menu_tables::Grid;
    pub const AT: [f32; 2] = [250.0, 207.0];
    pub const SPRITES: [(u32, u32); 4] = [(0x9e, 0x6044_2d00), (0x9f, 0x6024_1700), (0xa0, 0x55f0_c070), (0xa1, 0x55f0_c070)];
    pub const FRAME: u32 = 0x5d;
    pub const SELECTION: u32 = 0x5e;
    /// "Items" (centred) and "Exit" (left-aligned).
    pub const TITLE: (u32, [f32; 2]) = (0x2bea, [-156.0, -182.0]);
    pub const EXIT: (u32, [f32; 2]) = (0x2be5, [40.0, 150.0]);
    const STEP: [f32; 2] = [54.0, 46.0];
    const NAME: [f32; 2] = [-118.0, 3.0];
    pub const TOP: GridSpec = GridSpec { grid: Grid::ItemsTop, cols: 2, rows: 1, icon_step: STEP, icon_at: [-223.0, -145.0], frame_step: STEP, frame_at: [-207.0, -127.0], name_at: NAME, skip: &[], slot: 0 };
    pub const SINGLE: GridSpec = GridSpec { grid: Grid::ItemsSingle, cols: 1, rows: 1, icon_step: STEP, icon_at: [-60.0, -145.0], frame_step: STEP, frame_at: [-45.0, -127.0], name_at: NAME, skip: &[], slot: 0 };
    pub const MAIN: GridSpec = GridSpec { grid: Grid::ItemsMain, cols: 4, rows: 2, icon_step: STEP, icon_at: [-223.0, -93.0], frame_step: STEP, frame_at: [-207.0, -75.0], name_at: NAME, skip: &[], slot: 0 };
    pub const COUNTERS: GridSpec = GridSpec { grid: Grid::ItemsCounters, cols: 2, rows: 2, icon_step: STEP, icon_at: [15.0, 53.0], frame_step: STEP, frame_at: [30.0, 72.0], name_at: NAME, skip: &[], slot: 0 };
    /// By section (`+0x4b8`).
    pub const SPECS: [&GridSpec; 4] = [&TOP, &SINGLE, &MAIN, &COUNTERS];
    /// The panel: the counter's description (scale 0.9, centred) and its title at the name's place; the lines' labels
    /// (left-aligned) and values (right-aligned 100 on; 16 lower when there is one line); the total's rule.
    pub const DESCRIPTION_AT: [f32; 2] = [172.0, 60.0];
    pub const TITLE_AT: [f32; 2] = [-117.0, 3.0];
    pub const LINES_AT: [[f32; 2]; 3] = [[122.0, 80.0], [122.0, 100.0], [122.0, 130.0]];
    pub const VALUE_X: f32 = 100.0;
    pub const RULE: [i32; 4] = [134, 124, 212, 126];
    /// By counter: its description / title, its lines' labels. 0 the platinum bolts (found, spent, left).
    pub const COUNTER_TEXT: [u32; 4] = [0x333e, 0x333c, 0x333b, 0x333a];
    pub const LABELS: [u32; 3] = [0x2c51, 0x2c52, 0x2c53];
    /// The description panel's box (the page's rect 3, its corner and size) and the counters' texts (`0x1ae578`).
    pub const DESCRIPTION: [i32; 4] = [32, 231, 200, 150];
    pub const COUNTER_DESCRIPTIONS: [u32; 4] = [0x2f48, 0x2f49, 0x2f4a, 0x2f4b];
    /// The counters' pictures (`0x1ae588`).
    pub const COUNTER_PICTURES: [u16; 4] = [0x13, 0x14, 0x12, 0x11];
    pub const PICTURE: [f32; 4] = [244.0, 53.0, 235.0, 174.0];
}

/// The Weapons page's layout (`0x1ae810`.., `0x1aea40`..): the page's sprites at (250, 207), a cell's sprite, frame
/// and selection at (50 + 53.5·col, 77 + 47·row), its icon (32 × 32) 16 left and 18 up, its upgrade bar (32 × 5) at
/// (35 + 53·col, 92 + 47·row), the title, the name and the ammo line.
mod weapons {
    pub const AT: [f32; 2] = [250.0, 207.0];
    pub const SPRITES: [(u32, u32); 3] = [(0x21, 0x6044_2d00), (0x22, 0x55f0_c070), (0x28, 0x80ff_de8d)];
    pub const CELL: (u32, u32) = (0x29, 0x6024_1700);
    /// A cell of a weapon out of ammo.
    pub const CELL_EMPTY: u32 = 0x6020_2080;
    pub const FRAME: (u32, u32) = (0x23, 0x30f0_c070);
    pub const FRAME_HELD: u32 = 0x80ff_de8d;
    pub const SELECTION: u32 = 0x27;
    pub const OVERLAY: (u32, u32) = (0x2a, 0x6024_1700);
    pub const CELL_AT: [f32; 2] = [-200.0, -130.0];
    pub const STEP: [f32; 2] = [53.5, 47.0];
    pub const ICON_AT: [f32; 2] = [-216.0, -148.0];
    pub const BAR_AT: [f32; 2] = [-215.0, -115.0];
    pub const BAR_STEP: [f32; 2] = [53.0, 47.0];
    pub const BAR: [f32; 2] = [32.0, 5.0];
    pub const BAR_BACK: u32 = 0x8000_0000;
    /// `0x42ddd8`: the fill's colour; a weapon of class 0 with an upgrade to earn, blue (to `0x60001eff` along the
    /// bar: drawn flat).
    pub const BAR_FILL: u32 = 0x55f0_c070;
    pub const BAR_UPGRADE: u32 = 0x6049_c1ff;
    pub const TITLE_AT: [f32; 2] = [-125.0, -182.0];
    pub const NAME_AT: [f32; 2] = [110.0, 118.0];
    pub const AMMO_AT: [f32; 2] = [34.0, 152.0];
    /// The icons' colours by the record's class (`gp−0x11c8`; the special items 0xc, 0xe, 0x11, 0x12, 0x35:
    /// `gp−0x11d8`), a placeholder icon (0xea7e) grey.
    pub const ICON_COLOURS: [u32; 2] = [0x60f0_f0b0, 0x6040_d7d7];
    pub const SPECIAL_COLOURS: [u32; 4] = [0x60f0_f0b0, 0x6029_a1ff, 0x6040_d7d7, 0x60f0_8040];
    pub const NO_ICON: u16 = 0xea7e;
    /// "Weapons", "Ammo", "Uses no ammo".
    pub const TITLE: u32 = 0x2be7;
    pub const AMMO: u32 = 0x2c5f;
    pub const NO_AMMO: u32 = 0x2c4f;
    /// The picture's box (the page's rect 10).
    pub const PICTURE: [f32; 4] = [247.0, 23.0, 230.0, 176.0];
    pub const COLS: usize = 4;
    pub const ROWS: usize = 6;
}

/// The game's options in the save data (`0x1a7b98`.., kept across a new game): words up to the camera speed, then
/// bytes.
pub mod opt {
    /// 1: stereo (`0x132938`).
    pub const STEREO: u32 = 0x1a7ba0;
    /// The volumes, 0..=1024: music, sound effects.
    pub const MUSIC: u32 = 0x1a7ba4;
    pub const SFX: u32 = 0x1a7ba8;
    /// 1: normal (not reversed).
    pub const PITCH_NORMAL: u32 = 0x1a7bac;
    pub const YAW_NORMAL: u32 = 0x1a7bb0;
    /// 0..=2: the camera's yaw rate (`gp+0x2568` + 4·n).
    pub const CAM_SPEED: u32 = 0x1a7bb4;
    pub const WIDESCREEN: u32 = 0x1a7bb9;
    pub const VIBRATION: u32 = 0x1a7bba;
    pub const QS_PAUSE: u32 = 0x1a7bbb;
}

/// The setting pages' window (`0x431c38` with the gp tables: sprites 0x8b..0x8d) and rows.
mod settings {
    pub const SOUND_FRAME: f32 = 0.67;
    pub const CAMERA_FRAME: f32 = 0.65;
    pub const CONTROLS_FRAME: f32 = 0.4;
    /// Sound: the labels right-aligned at x 256 (font 2), the sliders 10 right of the window's centre.
    pub const SOUND_ROWS: [f32; 3] = [145.0, 190.0, 225.0];
    pub const SLIDER_AT: [f32; 3] = [10.0, -49.0, -4.0];
    pub const SLIDER: [f32; 2] = [150.0, 16.0];
    pub const SLIDER_BACK: u32 = 0x20ff_ffff;
    pub const SLIDER_FILL: u32 = 0x55f0_c070;
    /// Camera: four rows centred at x 256 (font 2).
    pub const CAMERA_ROWS: [f32; 4] = [120.0, 155.0, 190.0, 225.0];
    /// Controls: two rows centred (font 1).
    pub const CONTROLS_ROWS: [f32; 2] = [150.0, 190.0];
    pub const SELECTED: u32 = 0x80d0_d0d0;
    pub const OTHER: u32 = 0x7080_8080;
    /// Texts: "Sound effects volume", "Music volume", "Toggle stereo/mono", MONO, STEREO; "Up/Down movement",
    /// "Left/Right movement", "Change camera rotation speed", Reversed, Normal, Slow, Medium, Fast; "Vibration",
    /// "Quick Select Pause"; the titles Sound, Camera, Controls.
    pub const SFX: u32 = 0x2da5;
    pub const MUSIC: u32 = 0x2da6;
    pub const STEREO: u32 = 0x2da7;
    pub const MONO_STEREO: [u32; 2] = [0x2da8, 0x2da9];
    pub const UP_DOWN: u32 = 0x2c78;
    pub const LEFT_RIGHT: u32 = 0x2c77;
    pub const SPEED: u32 = 0x2dae;
    pub const REVERSED_NORMAL: [u32; 2] = [0x2c7a, 0x2c79];
    pub const SPEEDS: [u32; 3] = [0x2dad, 0x2dac, 0x2dab];
    pub const VIBRATION: u32 = 0x2c30;
    pub const QS_PAUSE: u32 = 0x3079;
    pub const SOUND_TITLE: u32 = 0x2c2d;
    pub const CAMERA_TITLE: u32 = 0x2c2e;
    pub const CONTROLS_TITLE: u32 = 0x2bf7;
}

/// The pause list's rows (`0x345740`, on foot: the texts `0x1abb30`) and the port's Port Options after Options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseRow {
    Weapons,
    Gadgets,
    QuickSelect,
    Items,
    Help,
    Options,
    Port,
    Special,
}

impl PauseRow {
    pub const ALL: &'static [PauseRow] = &[
        PauseRow::Weapons, PauseRow::Gadgets, PauseRow::QuickSelect, PauseRow::Items, PauseRow::Help, PauseRow::Options,
        #[cfg(not(feature = "rg40xxh"))]
        PauseRow::Port,
        PauseRow::Special,
    ];
    fn text(self) -> u32 {
        match self {
            PauseRow::Weapons => 0x2be7,
            PauseRow::Gadgets => 0x2be8,
            PauseRow::QuickSelect => 0x2be9,
            PauseRow::Items => 0x2bea,
            PauseRow::Help => 0x2beb,
            PauseRow::Options | PauseRow::Port => 0x2bec,
            PauseRow::Special => 0x2c49,
        }
    }
}

/// The in-game Options rows (`0x28a0b8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseOption {
    HelpDesk,
    Save,
    Load,
    Controls,
    Sound,
    Camera,
    Subtitles,
    Quit,
}

impl PauseOption {
    pub const ALL: [PauseOption; 8] =
        [PauseOption::HelpDesk, PauseOption::Save, PauseOption::Load, PauseOption::Controls, PauseOption::Sound, PauseOption::Camera, PauseOption::Subtitles, PauseOption::Quit];
    fn text(self) -> u32 {
        match self {
            PauseOption::HelpDesk => 0x2c29,
            PauseOption::Save => 0x2c2a,
            PauseOption::Load => 0x2c2b,
            PauseOption::Controls => 0x2bf7,
            PauseOption::Sound => 0x2c2d,
            PauseOption::Camera => 0x2c2e,
            PauseOption::Subtitles => 0x2c2f,
            PauseOption::Quit => 0x2c31,
        }
    }
    /// Its description (`0x28ed90`).
    fn description(self) -> u32 { [0x2c3c, 0x2c3d, 0x2c3e, 0x2c02, 0x2c40, 0x2c41, 0x2c42, 0x2c44][self as usize] }
}

/// The pause list (`0x43f3f8` / `0x43fc18`, button rows) and the in-game Options list (`0x438148` / `0x438b48`).
mod pause {
    pub const AT: [f32; 2] = [250.0, 190.0];
    /// Row i's button at (x, y0 + step·i + dy), keyframe 0.37; its label 11 lower; y0 centres the rows on 208 with a
    /// row height of 46.
    pub const BUTTON: [f32; 3] = [-126.0, -11.0, 50.0];
    pub const LABEL: [f32; 3] = [0.0, 0.0, 50.0];
    pub const BUTTON_KEY: f32 = 0.37;
    pub const ROW_HEIGHT: f32 = 46.0;
    pub const FILL: (u32, u32) = (0x73, 0x6044_2d00);
    pub const FRAME: u32 = 0x74;
    pub const OPTIONS_AT: [f32; 2] = [251.0, 170.0];
    /// The frame sprites (keyframe 1: eight rows, but 0x94's) and the title's offset.
    pub const OPTIONS_SPRITES: [(u32, u32, f32); 4] = [(0x91, 0x6044_2d00, 1.0), (0x94, 0x80ff_de8d, 0.0), (0x92, 0x55f0_c070, 1.0), (0x93, 0x55f0_c070, 1.0)];
    pub const OPTIONS_TITLE: [f32; 2] = [0.0, -144.0];
    /// Options' row icons: 0xea9e frames 0..7 (`0x28edf0`).
    pub const OPTIONS_ICON: u16 = 0xea9e;
    /// "Options" (`0x2bec`), "Are you sure you want to quit your current game?" (`0x2c63`).
    pub const OPTIONS_TEXT: u32 = 0x2bec;
    pub const QUIT_TEXT: u32 = 0x2c63;
}

/// The Options page's toggles: the game's option byte, the page's title, the setting's text, the window's keyframe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Widescreen,
    Vibration,
    Subtitles,
}

impl Toggle {
    /// The option byte (`0x1a7bb9` / `0x1a7bba` / `0x1a7b9e`).
    pub fn byte(self) -> u32 {
        match self {
            Toggle::Widescreen => 0x1a7bb9,
            Toggle::Vibration => 0x1a7bba,
            Toggle::Subtitles => 0x1a7b9e,
        }
    }
    fn title(self) -> u32 {
        match self {
            Toggle::Widescreen => 0x307a,
            Toggle::Vibration => 0x2bf7,
            Toggle::Subtitles => 0x2c2f,
        }
    }
    fn text(self) -> u32 {
        match self {
            Toggle::Widescreen => 0x307a,
            Toggle::Vibration => 0x2c30,
            Toggle::Subtitles => 0x2c2f,
        }
    }
    fn frame(self) -> f32 { if self == Toggle::Widescreen { 0.65 } else { 0.3 } }
    /// The Options rows' pages (`0x261570`).
    fn of_page(target: u32) -> Option<Toggle> {
        match target {
            0x2597c8 => Some(Toggle::Widescreen),
            0x25d710 => Some(Toggle::Vibration),
            0x25d5e0 => Some(Toggle::Subtitles),
            _ => None,
        }
    }
}

/// The Options list (`0x343028`) and the toggle windows (`0x33bc20` with `0x1addb8`).
mod options {
    pub const AT: [f32; 2] = [253.0, 200.0];
    pub const FRAMES: [(u32, u32); 2] = [(0xcd, 0x6044_2d00), (0xce, 0x55f0_c070)];
    /// The frames' keyframe by row count (`0x1ae180`).
    pub const KEYFRAME: [f32; 6] = [0.0, 0.0, 0.0, 1.0, 2.0, 0.0];
    pub const SELECTION: u32 = 0x95;
    pub const SELECTION_AT: [f32; 3] = [-102.0, -85.7, 35.8];
    pub const LABELS_AT: [f32; 3] = [-114.0, -94.0, 36.0];
    pub const ICONS_AT: [f32; 3] = [-22.0, -102.0, 36.0];
    /// Per row of `0x261570`: its icon and frame (`0x1ae110`; row 3 is `0xea9e`).
    pub const ICONS: [(u16, u16); 4] = [(0xeaa6, 1), (0xeaa6, 2), (0xeaa6, 3), (0xea9e, 6)];
    pub const ICON_RGBA: u32 = 0x60f0_f0b0;
    pub const TOGGLE_AT: [f32; 2] = [255.0, 195.0];
    pub const TOGGLE_SPRITES: [(u32, u32); 3] = [(0x8b, 0x6044_2d00), (0x8c, 0x55f0_c070), (0x8d, 0x80ff_de8d)];
    pub const TOGGLE_TITLE: [f32; 2] = [0.0, -143.0];
    pub const TOGGLE_TOGGLE: [f32; 2] = [0.0, 114.0];
    pub const TOGGLE_EXIT: [f32; 2] = [0.0, 140.0];
    /// "✕ Toggle", "△ Exit", "on", "off".
    pub const TOGGLE_TEXT: u32 = 0x2be4;
    pub const EXIT_TEXT: u32 = 0x2be5;
    pub const ON: u32 = 0x2c5c;
    pub const OFF: u32 = 0x2c5d;
    /// The Port Options rows shown at once (the frame's five-row keyframe); the list scrolls.
    pub const PORT_VISIBLE: usize = 5;
    /// The values' centre: the frame's right panel.
    pub const PORT_VALUE_X: f32 = 124.0;
}

/// A row of the Options page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OptionRow {
    Game { text: u32, scale: f32, toggle: Toggle, icon: (u16, u16) },
    Port,
}

/// The Options page's rows: the disc's (`0x261570`) without Progressive Scan, then Port Options.
pub fn option_rows(menu: &[MenuRow]) -> Vec<OptionRow> {
    let mut rows: Vec<OptionRow> = menu
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let toggle = Toggle::of_page(r.target)?;
            if cfg!(feature = "rg40xxh") && toggle == Toggle::Widescreen { return None; }
            Some(OptionRow::Game { text: r.text, scale: r.scale, toggle, icon: *options::ICONS.get(i)? })
        })
        .collect();
    if !cfg!(feature = "rg40xxh") { rows.push(OptionRow::Port); }
    rows
}

/// What a frame asks of the front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Sound(u32),
    /// Back to the main menu.
    MainMenu,
    /// Start / Select on a page: the menus close (the title).
    Close,
    /// `0x2f7328`: a new game starts from the save data (the blank save, saved to a slot or not).
    NewGame,
    /// A save was loaded into the save data: the game goes to its level.
    Loaded { level: i32 },
    /// A Port Options row (or the 16:9 toggle) changed its setting.
    Port(Setting, u8),
    /// The Weapons or Gadgets page's ✕: the item for body slot `slot` (`0x1fec00 + 4·slot`: 0 the hand, 1 the feet,
    /// 3 the back; 0 none), asked for when the menu closes (`0x344dd0`).
    Equip { slot: usize, item: i32 },
    /// In the game: the pause closes (the game goes on).
    Resume,
    /// In the game: Quit Game was answered yes (back to the front end).
    Quit,
    /// The Cheats page toggled cheat byte `cheat` (`0x1a7a48 + cheat`, crate::cheats): the game's copy follows.
    Cheat { cheat: usize, on: bool },
    /// The Movies pages' ✕: movie `id` queued (`0x2f4ee8(0x1bef40, id)`), the queue started after the frame's last
    /// (`0x2f5030`, crate::scene).
    Movie(i32),
}

/// Mode 4, kind 1 (`0x286270(1, page)`): the card dialog in front of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dialog {
    /// The page shown when the card is ready (`0x1bac54`).
    next: Page,
    /// Opened from a page (drawn under it), not from the main menu.
    over_page: bool,
    /// Frames shown (`0x1bac5c`) and the failure texts' wait (`0x1bac68`).
    frames: i32,
    fail_wait: i32,
}

/// The menus' state (the page loop's globals).
pub struct Menus {
    page: Page,
    /// The page before (`0x1f28a0`; the overwrite question's answer is read by the page it returns to).
    previous: Option<Page>,
    dialog: Option<Dialog>,
    /// The page loop's sub-state 3 (the backdrop alone for one frame) before a page runs.
    fading: bool,
    /// The selected slot (`0x1a7c10`).
    pub slot: usize,
    /// The slot panel's state (`+0x4c`: 0 opened, 1 save now, 2 running).
    panel: i32,
    /// A save or a load is running (`0x1f28f8`) and its message (`0x1f28fc`).
    waiting: bool,
    message: u32,
    /// Frames the card machine has been idle (`0x1f2924`).
    idle: i32,
    /// The dialog was opened for a load (`0x1f2920`).
    load: bool,
    /// The overwrite question was answered yes (`0x261214`).
    overwrite: bool,
    /// The selection's pulse (`0x1a9e94`: one step a frame, back to 0 on Up / Down).
    pulse: u32,
    /// The Options list's row (`+0x60`), the Port Options row and the first one shown.
    row: usize,
    port_row: usize,
    port_top: usize,
    /// The pages run in the game (the pause), not the front end: the parents and the card's variants differ.
    in_game: bool,
    /// The pause list's and its Options list's rows.
    pause_row: usize,
    options_row: usize,
    /// The setting page's row.
    setting_row: usize,
    /// The Weapons page's cell (`+0x4c4` column, `+0x4c8` row) and the weapon taken there.
    weapon_cell: [usize; 2],
    /// The items the pages took per body slot (`0x1fec00..`; none yet: the save's `0x1a7398..`).
    equipped: [Option<i32>; 4],
    /// The Gadgets page's section (`+0x508`: 0 the hand items, 3 the packs, 1 the boots) and cell (`+0x4fc` column,
    /// `+0x500` row).
    gadget_section: usize,
    gadget_cell: [usize; 2],
    /// The Items page's section (`+0x4b8`, the counters first) and cell (`+0x4ac` column, `+0x4b0` row).
    items_section: usize,
    items_cell: [usize; 2],
    /// The Items page's description (`0x43b2b0`'s text) and its scroll (`+0x3c`, 1/16 pixels; it starts half the box
    /// low when a new text has to scroll).
    description: u32,
    description_scroll: i32,
    /// The Help list's row; the Help item list.
    help_row: usize,
    help_list: HelpList,
    /// The Moves list's row and scroll (`+0x40`, `+0x44`).
    moves_row: usize,
    moves_scroll: i32,
    /// The Specials Menu's row (the in-game list's `+0x1c0`), the Skill Points page's point (`gp−0x3274`) and the
    /// Cheats page's row (`gp−0x3280`).
    special_row: usize,
    skill_row: usize,
    cheat_row: usize,
    /// The Movies page's row (`gp−0x326c`) and its list's (`gp−0x3250`).
    movie_row: usize,
    movie_list_row: usize,
    /// The buttons held last frame (the Skill Points page's arrows light while ↑ / ↓ are held).
    held: u16,
}

/// The game's reset to the blank save (`0x299bf8`): the options (`0x1a7b98`, 0x28 bytes) kept, the level 0, no slot.
pub fn reset_to_blank(save: &mut SaveData, blank: &SaveData, card: &mut MemCard) {
    let options = save.bytes(Scope::Global, 0x1a7b98, 0x28).map(<[u8]>::to_vec);
    *save = blank.clone();
    if let (Some(o), Some(b)) = (options, save.bytes_mut(Scope::Global, 0x1a7b98, 0x28)) { b.copy_from_slice(&o); }
    save.set_i32(Scope::Global, 0x1a79f8, 0);
    card.checked = false;
    card.cards[0].slot = -1;
}

/// What a frame works with: the card, the save data it reads and writes, the blank save, the console clock (BCD).
pub struct Ctx<'a> {
    pub card: &'a mut MemCard,
    pub save: &'a mut SaveData,
    pub blank: &'a SaveData,
    pub clock: [u8; 8],
    /// The port's settings (the engine's).
    pub port: &'a mut PortValues,
    /// The buttons held (`0x138340`: the sliders move while ← / → are held).
    pub held: u16,
    /// The Options page's rows ([`option_rows`]).
    pub option_rows: &'a [OptionRow],
    /// The level's pause tables (empty in the front end).
    pub tables: &'a MenuTables,
}

impl Menus {
    fn open(next: Page, load: bool) -> Menus {
        Menus {
            page: next,
            previous: None,
            dialog: Some(Dialog { next, over_page: false, frames: 0, fail_wait: 0 }),
            fading: false,
            slot: 0,
            panel: 0,
            waiting: false,
            message: 0,
            idle: 0,
            load,
            overwrite: false,
            pulse: 0,
            row: 0,
            port_row: 0,
            port_top: 0,
            in_game: false,
            pause_row: 0,
            options_row: 0,
            setting_row: 0,
            weapon_cell: [0, 0],
            equipped: [None; 4],
            gadget_section: 0,
            gadget_cell: [0, 0],
            items_section: 3,
            items_cell: [0, 0],
            description: 0,
            description_scroll: 0,
            help_row: 0,
            help_list: HelpList::default(),
            moves_row: 0,
            moves_scroll: 0,
            special_row: 0,
            skill_row: 0,
            cheat_row: 0,
            movie_row: 0,
            movie_list_row: 0,
            held: 0,
        }
    }

    /// In the game, Start (level 00 `0x3706f0`: mode 3 kind 1): the pause list.
    pub fn pause(slot: usize) -> (Menus, Out) {
        let mut m = Menus::open(Page::Pause, false);
        m.dialog = None;
        m.fading = true;
        m.in_game = true;
        m.slot = slot;
        (m, Out::Sound(0x12))
    }

    /// The page a page's △ goes back to (None: out of the menus: the main menu, or the game).
    fn parent(&self, page: Page) -> Option<Page> {
        if self.in_game {
            match page {
                Page::Pause => None,
                Page::PauseOptions | Page::Port | Page::Weapons | Page::Gadgets | Page::Items | Page::Help | Page::Special => Some(Page::Pause),
                Page::HelpTopic(_) => Some(Page::Help),
                Page::SkillPoints | Page::Cheats | Page::Movies => Some(Page::Special),
                Page::MovieList => Some(Page::Movies),
                _ => Some(Page::PauseOptions),
            }
        } else {
            match page {
                Page::Toggle(_) | Page::Port => Some(Page::Options),
                Page::Overwrite => Some(Page::NewGame),
                _ => None,
            }
        }
    }

    /// △: the parent page, or out of the menus.
    fn back(&mut self, out: &mut Vec<Out>) {
        match self.parent(self.page) {
            Some(p) => self.go(p, out),
            None => out.push(if self.in_game { Out::Resume } else { Out::MainMenu }),
        }
    }

    /// Start / Select: the menus close (the title, or back to the game).
    fn close(&self, out: &mut Vec<Out>) { out.push(if self.in_game { Out::Resume } else { Out::Close }); }

    /// The main menu's Options (kind 3, page `0x259568`).
    pub fn options() -> (Menus, Out) {
        let mut m = Menus::open(Page::Options, false);
        m.dialog = None;
        m.fading = true;
        (m, Out::Sound(0x12))
    }

    /// The main menu's New Game (`0x2d67c0` kind 4).
    pub fn new_game(card: &mut MemCard, slot: usize) -> (Menus, Out) {
        card.flags = (card.flags & !4) | 2;
        (Menus { slot, ..Menus::open(Page::NewGame, false) }, Out::Sound(4))
    }

    /// The main menu's Load (kind 5).
    pub fn load_game(card: &mut MemCard, slot: usize) -> (Menus, Out) {
        card.flags = (card.flags & !2) | 4;
        (Menus { slot, ..Menus::open(Page::Load, true) }, Out::Sound(4))
    }

    /// The card dialog is up over the main menu (the front end draws the menu under it).
    pub fn over_main_menu(&self) -> bool { self.dialog.is_some_and(|d| !d.over_page) }

    fn ready_card(&self, card: &MemCard) -> bool { card.idle() && 10 < self.idle && card.cards[0].ty == TYPE_PS2 }

    fn go(&mut self, page: Page, out: &mut Vec<Out>) {
        out.push(Out::Sound(if page == self.page { 0x11 } else { 0x12 }));
        self.previous = Some(self.page);
        self.page = page;
        self.fading = true;
        self.panel = 0;
    }

    /// The dialog again in front of `page` (`0x2b58f8(4, 1, 1, page)`, or the row action `0x2d67a0` again).
    fn dialog_for(&mut self, page: Page) { self.dialog = Some(Dialog { next: page, over_page: true, frames: 0, fail_wait: 0 }); }

    /// One frame: `pressed` the buttons down this frame (the slot panels' flag 1, the pad's auto-repeat `0x138334`,
    /// is clear).
    pub fn tick(&mut self, pressed: u16, cx: &mut Ctx) -> Vec<Out> {
        let mut out = Vec::new();
        if cx.card.idle() { self.idle += 1 } else { self.idle = 0 }
        if self.dialog.is_some() {
            self.dialog_tick(pressed, cx, &mut out);
            return out;
        }
        if std::mem::take(&mut self.fading) { return out; }
        // The slot column's update (`0x33a8f0`).
        self.pulse = if pressed & (pad::UP | pad::DOWN) != 0 { 0 } else { self.pulse + 1 };
        // The monitor's "card changed" while a page runs (`0x2cb860`): the dialog.
        if cx.card.flags & 1 != 0 {
            self.dialog_for(self.page);
            return out;
        }
        match self.page {
            Page::NewGame => self.new_game_tick(pressed, cx, &mut out),
            Page::Load => self.load_tick(pressed, cx, &mut out),
            Page::Overwrite => self.overwrite_tick(pressed, cx, &mut out),
            Page::Options => self.options_tick(pressed, cx, &mut out),
            Page::Toggle(t) => self.toggle_tick(t, pressed, cx, &mut out),
            Page::Port => self.port_tick(pressed, cx, &mut out),
            Page::Pause => self.pause_tick(pressed, &mut out),
            Page::Save => self.save_tick(pressed, cx, &mut out),
            Page::Quit => self.quit_tick(pressed, &mut out),
            Page::Sound | Page::Camera | Page::Controls => self.setting_tick(pressed, cx, &mut out),
            Page::Weapons => self.weapons_tick(pressed, cx, &mut out),
            Page::Gadgets => self.gadgets_tick(pressed, cx, &mut out),
            Page::Items => {
                self.items_tick(pressed, &mut out);
                self.description_tick(self.items_description(cx.tables, cx.save), items::DESCRIPTION[3], cx.held);
            }
            Page::HelpTopic(HelpTopic::Controls) => {
                if pressed & pad::TRIANGLE != 0 {
                    self.back(&mut out);
                } else if pressed & (pad::START | pad::SELECT) != 0 {
                    self.close(&mut out);
                }
            }
            Page::HelpTopic(HelpTopic::Moves) => {
                self.moves_tick(pressed, &mut out);
                self.description_tick(moves::DESCRIPTIONS[self.moves_row], moves::DESCRIPTION[3], cx.held);
            }
            Page::HelpTopic(t) => {
                self.help_items_tick(pressed, cx, &mut out);
                let items = help_items_of(t, cx.tables, cx.save);
                let d = self.help_list.sel.and_then(|i| items.get(i)).and_then(|&i| record(cx.tables, cx.save, i)).map_or(0, |r| r.description.max(0) as u32);
                self.description_tick(d, help_items::DESCRIPTION[3], cx.held);
            }
            Page::Help => {
                self.help_tick(pressed, &mut out);
                self.description_tick(HelpTopic::ALL[self.help_row].description(), list::DESCRIPTION[3], cx.held);
            }
            Page::PauseOptions => {
                self.pause_options_tick(pressed, cx, &mut out);
                self.description_tick(PauseOption::ALL[self.options_row].description(), list::DESCRIPTION[3], cx.held);
            }
            Page::Special => {
                self.special_tick(pressed, cx, &mut out);
                self.description_tick(special::description(self.special_row, cx.save), list::DESCRIPTION[3], cx.held);
            }
            Page::SkillPoints => {
                self.skill_points_tick(pressed, &mut out);
                self.description_tick(special::skill_description(self.skill_row, cx.save), special::skill::DESCRIPTION[3], cx.held);
            }
            Page::Cheats => self.cheats_tick(pressed, cx, &mut out),
            Page::Movies => self.movies_tick(pressed, cx, &mut out),
            Page::MovieList => self.movie_list_tick(pressed, cx, &mut out),
        }
        self.held = cx.held;
        out
    }

    /// The pause list (`0x347938` / `0x43f740`): Up / Down wrap (sound 3; every row on foot is enabled: Special's test
    /// `0x359888` always passes), ✕ the row's page (Quick Select is not ported: nothing happens); △, Start, Select back
    /// to the game.
    fn pause_tick(&mut self, keys: u16, out: &mut Vec<Out>) {
        let rows = pause_rows();
        let n = rows.len();
        if keys & (pad::TRIANGLE | pad::START | pad::SELECT) != 0 {
            out.push(Out::Resume);
        } else if keys & (pad::UP | pad::DOWN) != 0 {
            out.push(Out::Sound(3));
            let step = if keys & pad::UP != 0 { n - 1 } else { 1 };
            self.pause_row = (self.pause_row + step) % n;
        } else if keys & pad::CROSS != 0 {
            match rows[self.pause_row] {
                PauseRow::Options => self.go(Page::PauseOptions, out),
                PauseRow::Weapons => self.go(Page::Weapons, out),
                PauseRow::Gadgets => self.go(Page::Gadgets, out),
                PauseRow::Items => self.go(Page::Items, out),
                PauseRow::Help => self.go(Page::Help, out),
                PauseRow::Special => self.go(Page::Special, out),
                PauseRow::Port => {
                    self.port_row = 0;
                    self.port_top = 0;
                    self.go(Page::Port, out);
                }
                _ => {}
            }
        }
    }

    /// The in-game Options list: Save (the card dialog, then the save page), Load, Subtitles, Quit Game; the others
    /// are not ported.
    fn pause_options_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        let n = PauseOption::ALL.len();
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
        } else if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
        } else if keys & (pad::UP | pad::DOWN) != 0 {
            out.push(Out::Sound(3));
            self.options_row = if keys & pad::UP != 0 { (self.options_row + n - 1) % n } else { (self.options_row + 1) % n };
        } else if keys & pad::CROSS != 0 {
            match PauseOption::ALL[self.options_row] {
                PauseOption::Save => {
                    // `0x2d67c0` kind 4.
                    out.push(Out::Sound(4));
                    cx.card.flags = (cx.card.flags & !4) | 2;
                    self.load = false;
                    self.previous = Some(self.page);
                    self.page = Page::Save;
                    self.dialog = Some(Dialog { next: Page::Save, over_page: false, frames: 0, fail_wait: 0 });
                }
                PauseOption::Load => {
                    out.push(Out::Sound(4));
                    cx.card.flags = (cx.card.flags & !2) | 4;
                    self.load = true;
                    self.previous = Some(self.page);
                    self.page = Page::Load;
                    self.dialog = Some(Dialog { next: Page::Load, over_page: false, frames: 0, fail_wait: 0 });
                }
                PauseOption::Subtitles => self.go(Page::Toggle(Toggle::Subtitles), out),
                PauseOption::Sound | PauseOption::Camera | PauseOption::Controls => {
                    self.setting_row = 0;
                    let page = match PauseOption::ALL[self.options_row] {
                        PauseOption::Sound => Page::Sound,
                        PauseOption::Camera => Page::Camera,
                        _ => Page::Controls,
                    };
                    self.go(page, out);
                }
                PauseOption::Quit => {
                    out.push(Out::Sound(4));
                    self.previous = Some(self.page);
                    self.page = Page::Quit;
                }
                _ => {}
            }
        }
    }

    /// The setting pages (`0x434088` Sound, `0x4335f0` Camera, `0x4348c8` Controls): Up / Down through the rows
    /// (sound 3), ✕ the row's toggle (sound 4; 5 on a slider), ← / → held move a volume by 6 (0..=1024).
    fn setting_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let n = match self.page {
            Page::Sound => 3,
            Page::Camera => 4,
            _ => 2,
        };
        if keys & (pad::UP | pad::DOWN) != 0 {
            out.push(Out::Sound(3));
            self.setting_row = if keys & pad::UP != 0 { (self.setting_row + n - 1) % n } else { (self.setting_row + 1) % n };
            return;
        }
        let save = &mut *cx.save;
        let flip = |save: &mut SaveData, addr: u32, word: bool| {
            if word {
                let v = save.i32(Scope::Global, addr);
                save.set_i32(Scope::Global, addr, (v == 0) as i32);
            } else {
                let v = save.u8(Scope::Global, addr);
                save.set_u8(Scope::Global, addr, (v == 0) as u8);
            }
        };
        match (self.page, self.setting_row) {
            (Page::Sound, r @ (0 | 1)) => {
                let addr = if r == 0 { opt::SFX } else { opt::MUSIC };
                let d = if cx.held & pad::LEFT != 0 { -6 } else if cx.held & pad::RIGHT != 0 { 6 } else { 0 };
                if d != 0 { save.set_i32(Scope::Global, addr, (save.i32(Scope::Global, addr) + d).clamp(0, 0x400)); }
                if keys & pad::CROSS != 0 { out.push(Out::Sound(5)); }
            }
            _ if keys & pad::CROSS == 0 => {}
            (Page::Sound, _) => {
                out.push(Out::Sound(4));
                flip(save, opt::STEREO, true);
            }
            (Page::Camera, 0) => {
                out.push(Out::Sound(4));
                flip(save, opt::PITCH_NORMAL, true);
            }
            (Page::Camera, 1) => {
                out.push(Out::Sound(4));
                flip(save, opt::YAW_NORMAL, true);
            }
            (Page::Camera, 2) => {
                out.push(Out::Sound(4));
                let v = save.i32(Scope::Global, opt::CAM_SPEED);
                save.set_i32(Scope::Global, opt::CAM_SPEED, (v + 1).rem_euclid(3));
            }
            (Page::Camera, _) => {
                out.push(Out::Sound(4));
                let on = cx.port.get(Setting::Aspect) == 0;
                save.set_u8(Scope::Global, opt::WIDESCREEN, on as u8);
                out.push(Out::Port(Setting::Aspect, if on { 2 } else { 0 }));
            }
            (_, 0) => {
                out.push(Out::Sound(4));
                flip(save, opt::VIBRATION, false);
            }
            _ => {
                out.push(Out::Sound(4));
                flip(save, opt::QS_PAUSE, false);
            }
        }
    }

    /// The Weapons page (`0x43dba0`): Up / Down through the rows, ← / → through the columns (wrapping, sound 3); ✕
    /// on a weapon had: hold it (sound 4), else sound 5; △ back to the pause list.
    fn weapons_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        use weapons::{COLS, ROWS};
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let [c, r] = &mut self.weapon_cell;
        let moved = if keys & pad::UP != 0 {
            *r = (*r + ROWS - 1) % ROWS;
            true
        } else if keys & pad::DOWN != 0 {
            *r = (*r + 1) % ROWS;
            true
        } else if keys & pad::LEFT != 0 {
            *c = (*c + COLS - 1) % COLS;
            true
        } else if keys & pad::RIGHT != 0 {
            *c = (*c + 1) % COLS;
            true
        } else {
            false
        };
        if moved {
            out.push(Out::Sound(3));
            self.pulse = 0;
        }
        if keys & pad::CROSS != 0 {
            let item = cx.tables.grid(Grid::Weapons).get(*c + *r * COLS).map_or(0, |g| g.item as i32);
            if 0 < item && had(cx.save, item) {
                out.push(Out::Sound(4));
                out.push(Out::Equip { slot: 0, item });
                self.equipped[0] = Some(item);
            } else {
                out.push(Out::Sound(5));
            }
        }
    }

    /// The Gadgets page (`0x43cf08`), by section: the hand items (`0x43c890`: ← / → through the row's cells, ↑ from
    /// the top row to the boots, ↓ from the bottom row to the packs; ✕ takes it for the hand), the packs (`0x43cb10`:
    /// for the back) and the boots (`0x43ccf0`: for the feet, ✕ on the boots worn takes them off). Each move sound 3;
    /// ✕ on an item had sound 4, else 5. △ back to the pause list.
    fn gadgets_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let [c, r] = &mut self.gadget_cell;
        let section = &mut self.gadget_section;
        let dir = [pad::UP, pad::DOWN, pad::LEFT, pad::RIGHT].into_iter().find(|&k| keys & k != 0);
        if let Some(k) = dir {
            out.push(Out::Sound(3));
            self.pulse = 0;
            match (*section, k) {
                (0, pad::UP) => {
                    if *r == 0 {
                        *section = 1;
                    } else {
                        *r -= 1;
                    }
                }
                (0, pad::DOWN) => {
                    if *r == 1 {
                        *section = 3;
                        *r = 0;
                        *c = c.saturating_sub(1);
                    } else {
                        *r = 1;
                        *c = (*c).max(1);
                    }
                }
                // The bottom row has the two right cells.
                (0, pad::LEFT) => *c = if *c == 0 || (*r == 1 && *c == 1) { 2 } else { *c - 1 },
                (0, pad::RIGHT) => *c = if *c == 2 { *r } else { *c + 1 },
                (3, pad::UP) => (*section, *r, *c) = (0, 1, *c + 1),
                (3, pad::DOWN) => (*section, *r, *c) = (1, 0, *c + 1),
                (3, pad::LEFT | pad::RIGHT) => *c ^= 1,
                (1, pad::UP) => (*section, *r, *c) = (3, 0, c.saturating_sub(1)),
                (1, pad::DOWN) => (*section, *r) = (0, 0),
                (1, pad::LEFT) => *c = (*c + 2) % 3,
                (1, pad::RIGHT) => *c = (*c + 1) % 3,
                _ => {}
            }
        }
        if dir.is_none() && keys & pad::CROSS != 0 {
            let spec = gadgets::spec(self.gadget_section);
            let [c, r] = self.gadget_cell;
            let item = cx.tables.grid(spec.grid).get(c + r * spec.cols).map_or(0, |g| g.item as i32);
            if 0 < item && had(cx.save, item) {
                out.push(Out::Sound(4));
                let slot = spec.slot;
                let item = if slot == 1 && self.equipped(cx.save, 1) == item { 0 } else { item };
                out.push(Out::Equip { slot, item });
                self.equipped[slot] = Some(item);
            } else {
                out.push(Out::Sound(5));
            }
        }
    }

    /// The Items page (`0x43b3e8`), by section (`0x43ae20` the top pair, `0x43b1d0` the single cell, `0x43af30` the
    /// main grid, `0x43b098` the counters): each move sound 3, between the sections as the original's (the main
    /// grid's edges lead up to the pair or the single cell, right to the counters). Nothing to take; △ back.
    fn items_tick(&mut self, keys: u16, out: &mut Vec<Out>) {
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let Some(k) = [pad::UP, pad::DOWN, pad::LEFT, pad::RIGHT].into_iter().find(|&k| keys & k != 0) else { return };
        out.push(Out::Sound(3));
        self.pulse = 0;
        let (s, [c, r]) = (&mut self.items_section, &mut self.items_cell);
        match (*s, k) {
            (0, pad::UP) => (*s, *r) = (2, 1),
            (0, pad::DOWN) => (*s, *r) = (2, 0),
            (0, pad::LEFT) => {
                if *c == 0 {
                    *s = 1;
                } else {
                    *c -= 1;
                }
            }
            (0, pad::RIGHT) => {
                if *c == 1 {
                    (*s, *c, *r) = (1, 0, 0);
                } else {
                    *c += 1;
                }
            }
            (1, pad::UP) => (*s, *r, *c) = (2, 1, 3),
            (1, pad::DOWN) => (*s, *r, *c) = (2, 0, 3),
            (1, pad::LEFT) => (*s, *c, *r) = (0, 1, 0),
            (1, pad::RIGHT) => (*s, *c, *r) = (3, 0, 0),
            (2, pad::UP) => match (*r, *c) {
                (1, _) => *r = 0,
                (_, 0 | 1) => *s = 0,
                (_, 2) => *r = 1,
                _ => (*s, *r, *c) = (1, 0, 0),
            },
            (2, pad::DOWN) => match (*r, *c) {
                (0, _) => *r = 1,
                (_, 0 | 1) => (*s, *r) = (0, 0),
                (_, 2) => *r = 0,
                _ => (*s, *r, *c) = (3, 0, 0),
            },
            (2, pad::LEFT) => *c = (*c + 3) % 4,
            (2, pad::RIGHT) => {
                if *c == 3 {
                    (*s, *c) = (3, 0);
                } else {
                    *c += 1;
                }
            }
            (3, pad::UP) => match (*r, *c) {
                (1, _) => *r = 0,
                (_, 0) => (*s, *r, *c) = (2, 1, 3),
                _ => *r = 1,
            },
            (3, pad::DOWN) => *r ^= 1,
            (3, pad::LEFT) => {
                if *c == 0 {
                    (*s, *c, *r) = (2, 3, 1);
                } else {
                    *c -= 1;
                }
            }
            (3, pad::RIGHT) => *c ^= 1,
            _ => {}
        }
    }

    /// The pictures the page shows: [`Menus::picture`], and the Controls page's second half.
    pub fn pictures(&self, v: &View) -> [Option<(PictureTable, u16)>; 2] {
        if self.page == Page::HelpTopic(HelpTopic::Controls) {
            let c = help_controls::config(v.save);
            return [Some((PictureTable::ControlsLeft, c)), Some((PictureTable::ControlsRight, c))];
        }
        [self.picture(v), None]
    }

    /// The item picture the page shows (`0x347aa0`: the picture panel's row `gp−0x11c0`, set by the page's update): the
    /// selected item's when had (its record's `−0x0a`), on the Items page's counters the counter's (`0x1ae588`).
    fn picture(&self, v: &View) -> Option<(PictureTable, u16)> {
        let of = |item: i32| (0 < item && had(v.save, item)).then(|| record(v.tables, v.save, item)).flatten().and_then(|r| u16::try_from(r.picture).ok());
        let cell = |g: Grid, k: usize| v.tables.grid(g).get(k).map_or(0, |c| c.item as i32);
        match self.page {
            Page::Weapons => {
                let [c, r] = self.weapon_cell;
                Some((PictureTable::Weapons, of(cell(Grid::Weapons, c + r * weapons::COLS))?))
            }
            Page::Gadgets => {
                let [c, r] = self.gadget_cell;
                let s = gadgets::spec(self.gadget_section);
                Some((PictureTable::Gadgets, of(cell(s.grid, c + r * s.cols))?))
            }
            Page::Items => {
                let [c, r] = self.items_cell;
                let s = items::SPECS[self.items_section];
                let row = if self.items_section == 3 { items::COUNTER_PICTURES[c + r * 2] } else { of(cell(s.grid, c + r * s.cols))? };
                Some((PictureTable::Items, row))
            }
            Page::HelpTopic(HelpTopic::Moves) => Some((PictureTable::HelpMoves, self.moves_row as u16 + 1)),
            Page::HelpTopic(t) => {
                let items = help_items_of(t, v.tables, v.save);
                let item = *self.help_list.sel.and_then(|i| items.get(i))?;
                let table = if t == HelpTopic::Gadgets { PictureTable::HelpGadgets } else { PictureTable::HelpWeapons };
                Some((table, u16::try_from(record(v.tables, v.save, item)?.picture).ok()?))
            }
            Page::SkillPoints => special::skill_picture(self.skill_row, v.save),
            Page::Movies => special::movies_picture(self.movie_row, v.tables, v.save),
            Page::MovieList => special::movie_list_picture(self.movie_list_row, v.save),
            _ => None,
        }
    }

    /// The picture panel's box on the page (`0x354f70`, the page's rect: Weapons 10, Gadgets and Items 4), drawn
    /// when the engine has the page's picture (`0x347aa0` keeps the panel hidden until it is loaded).
    fn draw_picture(&self, out: &mut Vec<Quad>, v: &View, rect: [f32; 4]) { draw_slot(out, v, 0, self.pictures(v)[0], rect); }

    /// The Items page's selected cell's item (`+0x4b4`); in the counters, the counter.
    fn items_current(&self, tables: &MenuTables) -> i32 {
        let [c, r] = self.items_cell;
        let s = items::SPECS[self.items_section];
        if self.items_section == 3 { (c + r * 2) as i32 } else { tables.grid(s.grid).get(c + r * s.cols).map_or(0, |g| g.item as i32) }
    }

    /// `0x43b2b0`: the description's text: the item's record's `+0x32` when had (item 7 not had: item 0x31's when
    /// that is), a counter's (`0x1ae578`).
    fn items_description(&self, tables: &MenuTables, save: &SaveData) -> u32 {
        let current = self.items_current(tables);
        if self.items_section == 3 { return items::COUNTER_DESCRIPTIONS[current as usize & 3]; }
        let item = if self.items_section == 2 && current == 7 && had(save, 0x31) && !had(save, 7) { 0x31 } else { current };
        if 0 < item && had(save, item) { record(tables, save, item).map_or(0, |r| r.description.max(0) as u32) } else { 0 }
    }

    /// The description's scroll (`0x346ee0`): 3/16 of a pixel a frame (10 with L1 L2 R1 R2 held); a new text starts
    /// over ([`Menus::draw_description`] keeps it at 0 for a text that fits).
    fn description_tick(&mut self, d: u32, box_height: i32, held: u16) {
        if d != self.description {
            self.description = d;
            self.description_scroll = -box_height * 8;
        } else {
            self.description_scroll += if held & 0xf == 0xf { 10 } else { 3 };
        }
    }

    /// A description panel (`0x346ee0`, flags 0x114: the text id the page gives, font 2) in box `[x, y, w, h]` (the
    /// page's rect, the text's corner at its centre's place): the text wrapped in the box, scrolling up (and again
    /// 0x30 below its end) when it does not fit.
    fn draw_description(&self, out: &mut Vec<Quad>, a: &Assets, [x, y, w, h]: [i32; 4]) {
        if self.description == 0 { return; }
        let t = a.strings.get(self.description);
        let mut b = gui::TextBox { top: y, bottom: y + h, left: x, right: x + w - 4, x, y, line: 16, flags: gui::text_box::MEASURE, ..Default::default() };
        gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, [0; 4]);
        let height = b.height;
        b.flags = 0;
        let colour = gui::rgba(0x80f0_f0f0);
        if height + 4 < h {
            gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, colour);
            return;
        }
        let period = (height + 0x30) * 16;
        let s = if self.description_scroll < 0 { self.description_scroll } else { self.description_scroll % period };
        for y0 in [y - (s >> 4), y - (s >> 4) + height + 0x30] {
            b.y = y0;
            gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, colour);
        }
    }

    /// Body slot `slot`'s item as the pages show it: the one taken, else the save's (`0x1a7398 + 4·slot`).
    fn equipped(&self, save: &SaveData, slot: usize) -> i32 {
        self.equipped[slot].unwrap_or_else(|| save.i32(Scope::Global, 0x1a7398 + 4 * slot as u32))
    }

    /// The Help list (the in-game list's update, mode 0): Up / Down through the rows (wrapping, sound 3), ✕ opens the
    /// row's page (not ported yet: sound 5), △ back to the pause list.
    fn help_tick(&mut self, keys: u16, out: &mut Vec<Out>) {
        let n = HelpTopic::ALL.len();
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
        } else if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
        } else if keys & (pad::UP | pad::DOWN) != 0 {
            out.push(Out::Sound(3));
            self.help_row = if keys & pad::UP != 0 { (self.help_row + n - 1) % n } else { (self.help_row + 1) % n };
        } else if keys & pad::CROSS != 0 {
            match HelpTopic::ALL[self.help_row] {
                t @ (HelpTopic::Weapons | HelpTopic::Gadgets) => {
                    self.help_list = HelpList::default();
                    self.go(Page::HelpTopic(t), out);
                }
                HelpTopic::Moves => {
                    (self.moves_row, self.moves_scroll) = (0, 0);
                    self.go(Page::HelpTopic(HelpTopic::Moves), out);
                }
                HelpTopic::Controls => self.go(Page::HelpTopic(HelpTopic::Controls), out),
                _ => out.push(Out::Sound(5)),
            }
        }
    }

    /// The Moves list (`0x350398`): Up / Down (sound 3, no wrap); the list scrolls 4 pixels a frame toward the
    /// selected row (`0x352f88`). △ back to the Help list.
    fn moves_tick(&mut self, keys: u16, out: &mut Vec<Out>) {
        use moves::*;
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let row = self.moves_row;
        if keys & pad::UP != 0 && 0 < row {
            self.moves_row -= 1;
        } else if keys & pad::DOWN != 0 && row + 1 < ROWS.len() {
            self.moves_row += 1;
        }
        if self.moves_row != row { out.push(Out::Sound(3)); }
        let [_, top, h] = LIST;
        let y = top + FIRST + PITCH * self.moves_row as i32 - self.moves_scroll;
        if y < top + 4 {
            self.moves_scroll -= 4;
        } else if top + h - 4 < y + LINE {
            self.moves_scroll += 4;
        }
    }

    /// The Help item list (`0x4398a0`, with the pad held): Up / Down start a scroll (sound 3) unless at the end; it
    /// moves 4 pixels a frame and, a row on, selects the next item, going on while a button is held and the list
    /// has more. △ back to the Help list.
    fn help_items_tick(&mut self, keys: u16, cx: &Ctx, out: &mut Vec<Out>) {
        if keys & pad::TRIANGLE != 0 {
            return self.back(out);
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            return self.close(out);
        }
        let Page::HelpTopic(t) = self.page else { return };
        let n = help_items_of(t, cx.tables, cx.save).len();
        let l = &mut self.help_list;
        let sel = l.sel.get_or_insert(n / 2);
        *sel = (*sel).min(n.saturating_sub(1));
        if !l.scrolling {
            if cx.held & pad::UP != 0 && 0 < *sel {
                (l.scrolling, l.up) = (true, true);
            } else if cx.held & pad::DOWN != 0 && *sel + 1 < n {
                (l.scrolling, l.up) = (true, false);
            } else {
                return;
            }
            out.push(Out::Sound(3));
            l.offset = 0;
        }
        l.offset += if l.up { help_items::STEP } else { -help_items::STEP };
        if help_items::SPACING <= l.offset.abs() {
            *sel = if l.up { sel.saturating_sub(1) } else { (*sel + 1).min(n.saturating_sub(1)) };
            l.scrolling = cx.held != 0 && 0 < *sel && *sel + 1 < n;
            l.offset = 0;
        }
    }

    /// Mode 4 kind 9 (`0x287140`): ✕ yes, △ no.
    fn quit_tick(&mut self, keys: u16, out: &mut Vec<Out>) {
        if keys & pad::CROSS != 0 {
            out.push(Out::Quit);
        } else if keys & pad::TRIANGLE != 0 {
            self.page = Page::PauseOptions;
        }
    }

    /// The in-level save page's slots (`0x2dd888`): an empty slot is saved at once, a used one asks first; the
    /// game's state (stored into the save data when the pause opened) is written whole into the slot.
    fn save_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if self.panel == 0 && self.previous == Some(Page::Overwrite) && std::mem::take(&mut self.overwrite) { self.panel = 1; }
        if self.panel == 1 {
            // `0x2df668`: the clock, the save written whole.
            save::set_clock(cx.save, cx.clock);
            cx.card.save_whole(cx.save, self.slot as i32);
            self.waiting = true;
            self.idle = 0;
            self.message = text::SAVING;
        }
        self.panel = 2;
        if self.waiting {
            if !(cx.card.idle() && 10 < self.idle) { return; }
            self.waiting = false;
            let card = &mut *cx.card;
            if card.error == 0 && card.cards[0].info == 0 {
                card.checked = true;
                let s = &*cx.save;
                if let Some(p) = card.cards[0].previews.get_mut(self.slot) {
                    *p = Preview {
                        level: s.i32(Scope::Global, 0x1a79f8),
                        bolts: s.i32(Scope::Global, 0x1a7a00),
                        byte_12: s.u8(Scope::Global, 0x1a7a12) as i32,
                        word_bc8: s.i32(Scope::Global, 0x1a7bc8),
                        clock: cx.clock,
                        bad: false,
                    };
                }
            } else {
                card.flags |= 0x80;
                card.checked = false;
                self.dialog_for(Page::Save);
            }
            return;
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
            return;
        }
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
            return;
        }
        if self.check_status(cx, out) { return; }
        if !self.ready_card(cx.card) { return; }
        let was = self.slot;
        self.move_slot(keys);
        if keys & pad::CROSS != 0 {
            out.push(Out::Sound(4));
            if cx.card.cards[0].previews[self.slot].level == -1 {
                self.panel = 1;
                return;
            }
            self.go(Page::Overwrite, out);
        }
        if self.slot != was { out.push(Out::Sound(3)); }
    }

    /// `0x2d6408` / `0x348cb8`: Up / Down wrap (sound 3), ✕ opens the row's page, △ the main menu, Start / Select close.
    fn options_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        let n = cx.option_rows.len();
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
        } else if keys & (pad::START | pad::SELECT) != 0 {
            out.push(Out::Close);
        } else if keys & (pad::UP | pad::DOWN) != 0 && n > 0 {
            out.push(Out::Sound(3));
            self.row = if keys & pad::UP != 0 { (self.row + n - 1) % n } else { (self.row + 1) % n };
        } else if keys & pad::CROSS != 0 {
            match cx.option_rows.get(self.row) {
                Some(&OptionRow::Game { toggle, .. }) => self.go(Page::Toggle(toggle), out),
                Some(OptionRow::Port) => {
                    self.port_row = 0;
                    self.port_top = 0;
                    self.go(Page::Port, out);
                }
                None => {}
            }
        }
    }

    /// The toggle pages' update (`0x33d320` …): ✕ flips the byte (sound 4); △ back to Options.
    fn toggle_tick(&mut self, t: Toggle, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
        } else if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
        } else if keys & pad::CROSS != 0 {
            out.push(Out::Sound(4));
            let on = !toggle_on(t, cx);
            cx.save.set_u8(Scope::Global, t.byte(), on as u8);
            if t == Toggle::Widescreen { out.push(Out::Port(Setting::Aspect, if on { 2 } else { 0 })); }
        }
    }

    /// Port Options: Up / Down wrap (sound 3), ✕ steps the row's value (sound 4), △ back to Options.
    fn port_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        let n = ENTRIES.len();
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
        } else if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
        } else if keys & (pad::UP | pad::DOWN) != 0 {
            out.push(Out::Sound(3));
            self.port_row = if keys & pad::UP != 0 { (self.port_row + n - 1) % n } else { (self.port_row + 1) % n };
            let v = options::PORT_VISIBLE;
            if self.port_row < self.port_top { self.port_top = self.port_row; }
            if self.port_row >= self.port_top + v { self.port_top = self.port_row + 1 - v; }
        } else if keys & pad::CROSS != 0 {
            let v = cx.port.next(self.port_row);
            if v != cx.port.values[self.port_row] {
                out.push(Out::Sound(4));
                cx.port.values[self.port_row] = v;
                out.push(Out::Port(ENTRIES[self.port_row].setting, v));
            }
        }
    }

    /// Up / Down on the slots (`0x1a7c10`, 0..=3).
    fn move_slot(&mut self, keys: u16) {
        if keys & pad::UP != 0 && self.slot != 0 { self.slot -= 1; }
        if keys & pad::DOWN != 0 && self.slot < 3 { self.slot += 1; }
    }

    /// The card's status sends a page back to the dialog (or to the main menu).
    fn check_status(&mut self, cx: &mut Ctx, out: &mut Vec<Out>) -> bool {
        match cx.card.status {
            status::PRESENT => {
                // `0x2d67a0(4 / 5, page)`: the row's action again.
                cx.card.flags = if self.load { (cx.card.flags & !2) | 4 } else { (cx.card.flags & !4) | 2 };
                out.push(Out::Sound(4));
                self.dialog_for(self.page);
                true
            }
            status::READY | status::FOUND => false,
            _ => {
                self.dialog_for(self.page);
                true
            }
        }
    }

    /// `0x2de168`.
    fn new_game_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if self.panel == 0 && self.previous == Some(Page::Overwrite) && std::mem::take(&mut self.overwrite) { self.panel = 1; }
        if self.panel == 1 {
            // `0x2df710`: the blank save, stamped and written whole into the slot.
            reset_to_blank(cx.save, cx.blank, cx.card);
            save::set_clock(cx.save, cx.clock);
            if let Some(p) = cx.card.cards[0].previews.get_mut(self.slot) { p.level = 0; }
            cx.card.save_whole(cx.save, self.slot as i32);
            self.waiting = true;
            self.idle = 0;
            self.message = text::SAVING;
        }
        self.panel = 2;
        if self.waiting {
            if !(cx.card.idle() && 10 < self.idle) { return; }
            self.waiting = false;
            let card = &mut *cx.card;
            if card.error == 0 && card.cards[0].info == 0 {
                card.checked = true;
                let s = &*cx.save;
                if let Some(p) = card.cards[0].previews.get_mut(self.slot) {
                    *p = Preview {
                        level: s.i32(Scope::Global, 0x1a79f8),
                        bolts: s.i32(Scope::Global, 0x1a7a00),
                        byte_12: s.u8(Scope::Global, 0x1a7a12) as i32,
                        word_bc8: s.i32(Scope::Global, 0x1a7bc8),
                        clock: cx.clock,
                        bad: false,
                    };
                }
                card.front_end = false;
                out.push(Out::NewGame);
            } else {
                card.checked = false;
                card.flags |= 0x80;
                self.dialog_for(Page::NewGame);
            }
            return;
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            out.push(Out::Close);
            return;
        }
        if keys & pad::TRIANGLE != 0 {
            out.push(Out::MainMenu);
            return;
        }
        if self.check_status(cx, out) { return; }
        if !self.ready_card(cx.card) { return; }
        let was = self.slot;
        self.move_slot(keys);
        if keys & pad::CIRCLE != 0 {
            // Continue without saving.
            reset_to_blank(cx.save, cx.blank, cx.card);
            cx.card.flags = (cx.card.flags & !6) | 0x20;
            out.push(Out::NewGame);
            return;
        }
        if keys & pad::CROSS != 0 {
            if cx.card.cards[0].previews[self.slot].level == -1 {
                self.panel = 1;
                return;
            }
            self.go(Page::Overwrite, out);
        }
        if self.slot != was { out.push(Out::Sound(0x11)); }
    }

    /// `0x2ddd30`.
    fn load_tick(&mut self, keys: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        if self.waiting {
            if !(cx.card.idle() && 10 < self.idle) { return; }
            self.waiting = false;
            let card = &mut *cx.card;
            if card.error == 0 && card.cards[0].info == 0 {
                card.checked = true;
                card.front_end = false;
                let level = cx.save.i32(Scope::Global, 0x1a79f8);
                out.push(if level < 1 && save::visited(cx.save, 0) == 0 { Out::NewGame } else { Out::Loaded { level } });
            } else {
                card.checked = false;
                card.flags |= 0x100;
                self.dialog_for(Page::Load);
            }
            return;
        }
        if keys & (pad::START | pad::SELECT) != 0 {
            self.close(out);
            return;
        }
        if keys & pad::TRIANGLE != 0 {
            self.back(out);
            return;
        }
        if self.check_status(cx, out) { return; }
        if !self.ready_card(cx.card) { return; }
        let was = self.slot;
        self.move_slot(keys);
        if keys & pad::CROSS != 0 {
            if cx.card.cards[0].previews[self.slot].level >= 0 {
                out.push(Out::Sound(4));
                cx.card.load(self.slot as i32);
                self.waiting = true;
                self.idle = 0;
                self.message = text::LOADING;
            } else {
                out.push(Out::Sound(5));
            }
        }
        if self.slot != was { out.push(Out::Sound(3)); }
    }

    /// `0x2dc8a8`.
    fn overwrite_tick(&mut self, pressed: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        // The page it asks for (in the game, the save page `0x25e850`'s).
        let slots = if self.in_game { Page::Save } else { Page::NewGame };
        if !cx.card.ready() {
            self.go(slots, out);
            return;
        }
        if pressed & pad::CIRCLE != 0 {
            self.overwrite = true;
            self.go(slots, out);
        } else if pressed & pad::TRIANGLE != 0 {
            self.overwrite = false;
            self.go(slots, out);
        }
    }

    /// `0x287140` kind 1, as the front end runs it (`0x1a8c88` set, its own card check page `0x1a8c8c` not).
    fn dialog_tick(&mut self, pressed: u16, cx: &mut Ctx, out: &mut Vec<Out>) {
        let Some(d) = self.dialog.as_mut() else { return };
        d.frames += 1;
        let (next, load) = (d.next, self.load);
        let card = &mut *cx.card;
        let cross = pressed & pad::CROSS != 0;
        let circle = pressed & pad::CIRCLE != 0;
        let triangle = pressed & pad::TRIANGLE != 0;
        // Leave the dialog: to its page, or back to the main menu.
        let leave = |m: &mut Menus, page: Option<Page>, out: &mut Vec<Out>| {
            m.dialog = None;
            match page {
                Some(p) => {
                    m.previous = Some(m.page);
                    m.page = p;
                    m.fading = true;
                    m.panel = 0;
                }
                None if m.in_game => {
                    m.page = Page::PauseOptions;
                    m.fading = true;
                }
                None => out.push(Out::MainMenu),
            }
        };
        // Continue without saving: a new game from the blank save (the front end only; in the game it goes back).
        let start_blank = |m: &mut Menus, cx: &mut Ctx, out: &mut Vec<Out>| {
            if m.in_game {
                cx.card.flags &= !6;
                m.dialog = None;
                m.page = Page::PauseOptions;
                m.fading = true;
                return;
            }
            reset_to_blank(cx.save, cx.blank, cx.card);
            cx.card.flags = (cx.card.flags & !6) | 0x20;
            m.dialog = None;
            out.push(Out::NewGame);
        };
        match card.status {
            status::READY | status::FOUND => leave(self, Some(next), out),
            status::CHANGED => {
                if cross {
                    card.flags &= !1;
                    leave(self, None, out);
                }
            }
            status::RECHECK | status::UNFORMATTED => {
                if triangle {
                    card.flags &= !6;
                    leave(self, None, out);
                }
            }
            status::POLL => {
                if !load && cross {
                    start_blank(self, cx, out);
                } else if triangle {
                    card.flags = ((card.flags & !2) | 0x20) & !4;
                    leave(self, None, out);
                }
            }
            status::FORMAT_ASK => {
                if circle {
                    card.flags |= 8;
                } else if triangle {
                    card.flags = (card.flags | 0x20) & !6;
                }
            }
            status::PRESENT => {
                if card.flags & 6 == 0 { leave(self, None, out); }
            }
            status::NO_DATA if load => {
                if triangle {
                    card.flags &= !6;
                    leave(self, None, out);
                }
            }
            status::CREATE_ASK => {
                if circle {
                    card.flags |= 0x10;
                } else if triangle {
                    card.flags = ((card.flags & !2) | 0x20) & !4;
                }
            }
            status::FORMAT_FAILED | status::CREATE_FAILED | status::SAVE_FAILED => {
                let d = self.dialog.as_mut().unwrap();
                if d.fail_wait > 0 {
                    d.fail_wait -= 1;
                } else if cross {
                    card.flags &= !0x446;
                    leave(self, None, out);
                }
            }
            status::NO_SPACE => {
                if load {
                    if cross || triangle {
                        card.flags &= !6;
                        leave(self, None, out);
                    }
                } else if cross {
                    start_blank(self, cx, out);
                } else if triangle {
                    card.flags &= !6;
                    leave(self, None, out);
                }
            }
            status::LOAD_FAILED => {
                if cross {
                    card.flags &= !0x446;
                    leave(self, None, out);
                }
            }
            status::UNFORMATTED_FE | status::NO_DATA_FE => {
                if cross {
                    start_blank(self, cx, out);
                } else if triangle {
                    card.flags |= 0x20;
                    leave(self, None, out);
                }
            }
            _ => {}
        }
    }

    /// The dialog's text and buttons for the card's status (`0x286378` kind 1); None draws nothing.
    fn dialog_text(&self, card: &MemCard, a: &Assets) -> Option<(Vec<u8>, Vec<u32>)> {
        let s = |id: u32| a.strings.get(id).to_vec();
        let load = self.load;
        let (body, buttons): (Vec<u8>, Vec<u32>) = match card.status {
            status::CHANGED => (s(0x2c7b), vec![text::CONTINUE]),
            status::RECHECK | status::POLL if !load => (s(0x2c82), vec![text::YES_CROSS, text::NO_TRIANGLE]),
            status::RECHECK | status::POLL | status::UNFORMATTED => (s(0x2c7c), vec![text::GO_BACK]),
            status::FORMAT_ASK => (s(0x2c8a), vec![text::YES_CIRCLE, text::NO_TRIANGLE]),
            status::FORMAT | status::FORMATTING => (s(0x2c94), vec![]),
            status::CHECK | status::CHECKING => (s(text::CHECKING), vec![]),
            status::NO_DATA if load => (s(0x2c7c), vec![text::GO_BACK]),
            status::NO_DATA | status::CREATE_ASK => (s(0x2c86), vec![text::YES_CIRCLE, text::NO_TRIANGLE]),
            status::CREATE | status::CREATING => (s(0x2c95), vec![]),
            status::FORMAT_FAILED => (s(0x2c97), vec![text::CONTINUE]),
            status::CREATE_FAILED | status::SAVE_FAILED => (s(0x2c99), vec![text::CONTINUE]),
            status::NO_SPACE if load => (s(0x2c7c), vec![text::GO_BACK]),
            status::NO_SPACE => ([s(0x2c7f), vec![1, 1], s(text::CONTINUE_ANYWAY)].concat(), vec![text::YES_CROSS, text::NO_TRIANGLE]),
            status::LOAD_FAILED => (s(0x2c98), vec![text::CONTINUE]),
            status::UNFORMATTED_FE => (s(0x2c8c), vec![text::YES_CROSS, text::NO_TRIANGLE]),
            status::NO_DATA_FE => ([s(0x2c88), vec![1, 1], s(text::CONTINUE_ANYWAY)].concat(), vec![text::YES_CROSS, text::NO_TRIANGLE]),
            _ => return None,
        };
        Some((body, buttons))
    }

    /// The frame's 2D draws over the menu backdrop. `icon(id, frame)`: a GUI image's texture and texel size.
    pub fn draw(&self, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) -> Vec<Quad> {
        let mut out = Vec::new();
        let card = v.card;
        if let Some(d) = &self.dialog {
            // Mode 4 over the page loop's last picture: the page darkened.
            if d.over_page { self.draw_page(&mut out, a, v, icon); }
            gui::fill(&mut out, [0, 0, 0, 0x30]);
            if 0 < d.frames {
                if let Some((body, buttons)) = self.dialog_text(card, a) { dialog_box(&mut out, a, &body, &buttons); }
            }
            return out;
        }
        if !self.fading { self.draw_page(&mut out, a, v, icon); }
        out
    }

    fn draw_page(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        let card = v.card;
        match self.page {
            Page::Options => return self.draw_options(out, a, v, icon),
            Page::Toggle(t) => return draw_toggle(out, a, t, toggle_shown(t, v)),
            Page::Port => return self.draw_port(out, a, v),
            Page::Pause => return self.draw_pause(out, a),
            Page::PauseOptions => return self.draw_pause_options(out, a, icon),
            Page::Help => return self.draw_help(out, a, icon),
            Page::HelpTopic(HelpTopic::Moves) => return self.draw_moves(out, a, v),
            Page::HelpTopic(HelpTopic::Controls) => return self.draw_help_controls(out, a, v),
            Page::HelpTopic(t) => return self.draw_help_items(out, a, v, icon, t),
            Page::Sound | Page::Camera | Page::Controls => return self.draw_setting(out, a, v),
            Page::Weapons => return self.draw_weapons(out, a, v, icon),
            Page::Gadgets => return self.draw_gadgets(out, a, v, icon),
            Page::Items => return self.draw_items(out, a, v, icon),
            Page::Special => return self.draw_special(out, a, v, icon),
            Page::SkillPoints => return self.draw_skill_points(out, a, v),
            Page::Cheats => return self.draw_cheats(out, a, v),
            Page::Movies => return self.draw_movies(out, a, v),
            Page::MovieList => return self.draw_movie_list(out, a, v),
            Page::Quit => {
                self.draw_pause_options(out, a, icon);
                gui::fill(out, [0, 0, 0, 0x30]);
                return dialog_box(out, a, a.strings.get(pause::QUIT_TEXT), &[text::YES_CROSS, text::NO_TRIANGLE]);
            }
            _ => {}
        }
        self.draw_window(out, a);
        match self.page {
            Page::NewGame => {
                self.draw_slots(out, a, card, icon);
                self.draw_planet(out, a, card);
                draw_rows(out, a, &NEW_GAME_ROWS);
                self.draw_message(out, a, card);
            }
            Page::Load => {
                self.draw_slots(out, a, card, icon);
                self.draw_planet(out, a, card);
                self.draw_message(out, a, card);
            }
            Page::Overwrite => {
                self.draw_slots(out, a, card, icon);
                draw_question(out, a);
                draw_answers(out, a);
            }
            Page::Save => {
                self.draw_slots(out, a, card, icon);
                self.draw_planet(out, a, card);
                self.draw_message(out, a, card);
            }
            Page::Options | Page::Toggle(_) | Page::Port | Page::Pause | Page::PauseOptions | Page::Quit | Page::Sound | Page::Camera | Page::Controls | Page::Weapons | Page::Gadgets | Page::Items | Page::Help | Page::HelpTopic(_) | Page::Special | Page::SkillPoints | Page::Cheats | Page::Movies | Page::MovieList => {}
        }
    }

    /// The setting pages' draws (`0x434320` Sound, `0x433798` Camera, `0x4349d0` Controls): the window, then the rows
    /// ("<setting>: <value>"; the selected row light, the others grey).
    fn draw_setting(&self, out: &mut Vec<Quad>, a: &Assets, v: &View) {
        use settings::*;
        let (frame, title) = match self.page {
            Page::Sound => (SOUND_FRAME, SOUND_TITLE),
            Page::Camera => (CAMERA_FRAME, CAMERA_TITLE),
            _ => (CONTROLS_FRAME, CONTROLS_TITLE),
        };
        draw_window_page(out, a, frame, title);
        let colour = |row: usize| gui::rgba(if row == self.setting_row { SELECTED } else { OTHER });
        let word = |addr: u32| v.save.i32(Scope::Global, addr);
        let byte = |addr: u32| v.save.u8(Scope::Global, addr);
        let line = |label: u32, value: u32| [a.strings.get(label), b": ", a.strings.get(value)].concat();
        // Font 2 (`0x2ea608` centred, `0x2ea4d8` right-aligned), font 1 (`0x2ea570` centred).
        let font2 = |out: &mut Vec<Quad>, t: &[u8], x: f32, y: f32, c: [u8; 4], right: bool| {
            let w = gui::text_width(&a.glyphs_2, t, 1.0);
            let x = if right { x - w as f32 } else { x - (w >> 1) as f32 };
            gui::text(out, &a.glyphs_2, 2, t, x, y, 1.0, c);
        };
        match self.page {
            Page::Sound => {
                let at = options::TOGGLE_AT;
                for (row, (label, addr)) in [(SFX, opt::SFX), (MUSIC, opt::MUSIC)].into_iter().enumerate() {
                    let y = SOUND_ROWS[row];
                    font2(out, &[a.strings.get(label), b": "].concat(), 256.0, y, colour(row), true);
                    // `0x42d360`: the bar, then the value's part of it.
                    let (x0, y0) = (at[0] + SLIDER_AT[0], at[1] + SLIDER_AT[1 + row]);
                    let [w, h] = SLIDER;
                    gui::rect(out, y0 as i32, (y0 + h) as i32, x0 as i32, (x0 + w) as i32, gui::rgba(SLIDER_BACK));
                    let fill = word(addr).clamp(0, 0x400) as f32 / 1024.0 * w;
                    gui::rect(out, y0 as i32, (y0 + h) as i32, x0 as i32, (x0 + fill) as i32, gui::rgba(SLIDER_FILL));
                }
                let mode = MONO_STEREO[(word(opt::STEREO) != 0) as usize];
                font2(out, &line(STEREO, mode), 256.0, SOUND_ROWS[2], colour(2), false);
            }
            Page::Camera => {
                let rows = [
                    line(UP_DOWN, REVERSED_NORMAL[(word(opt::PITCH_NORMAL) != 0) as usize]),
                    line(LEFT_RIGHT, REVERSED_NORMAL[(word(opt::YAW_NORMAL) != 0) as usize]),
                    line(SPEED, SPEEDS[word(opt::CAM_SPEED).clamp(0, 2) as usize]),
                    line(0x307a, if v.port.get(Setting::Aspect) != 0 { options::ON } else { options::OFF }),
                ];
                for (row, t) in rows.iter().enumerate() { font2(out, t, 256.0, CAMERA_ROWS[row], colour(row), false); }
            }
            _ => {
                let rows = [
                    line(VIBRATION, if byte(opt::VIBRATION) != 0 { options::ON } else { options::OFF }),
                    line(QS_PAUSE, if byte(opt::QS_PAUSE) != 0 { options::ON } else { options::OFF }),
                ];
                for (row, t) in rows.iter().enumerate() {
                    let w = gui::text_width(&a.glyphs, t, 1.0);
                    gui::text(out, &a.glyphs, 1, t, 256.0 - (w >> 1) as f32, CONTROLS_ROWS[row], 1.0, colour(row));
                }
            }
        }
    }

    /// The Weapons page (`0x43e640`): the page's sprites; per cell its sprite (red when the weapon is out of ammo),
    /// the weapon's icon and upgrade bar when had, its frame (light when held); the selection pulsing; the title,
    /// the selected weapon's name and ammo. Not drawn yet: the selected weapon's model (`0x3f9ec`), the mods'
    /// marks (`0x43e1f8`).
    fn draw_weapons(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        use weapons::*;
        let at = |o: [f32; 2]| [AT[0] + o[0], AT[1] + o[1]];
        let sprite = |out: &mut Vec<Quad>, id: u32, p: [f32; 2], c: [u8; 4]| {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, p, 0.0, [1.0, 1.0], c); }
        };
        for (id, c) in SPRITES { sprite(out, id, AT, gui::rgba(c)); }
        let held = self.equipped(v.save, 0);
        for r in 0..ROWS {
            for c in 0..COLS {
                let item = v.tables.grid(Grid::Weapons).get(c + r * COLS).map_or(0, |g| g.item as i32);
                let rec = record(v.tables, v.save, item);
                let (cf, rf) = (c as f32, r as f32);
                let cell = at([CELL_AT[0] + STEP[0] * cf, CELL_AT[1] + STEP[1] * rf]);
                let have = 0 < item && had(v.save, item);
                let empty = have && rec.is_some_and(|r| r.uses_ammo) && ammo(v.save, item) == 0;
                sprite(out, CELL.0, cell, gui::rgba(if empty { CELL_EMPTY } else { CELL.1 }));
                if let (true, Some(rec)) = (have, rec) {
                    let colour = if rec.icon == NO_ICON {
                        0x8080_8080
                    } else if matches!(item, 0xc | 0xe | 0x11 | 0x12 | 0x35) {
                        SPECIAL_COLOURS[(rec.class as usize).min(3)]
                    } else if item == 0x10 && 1 < rec.class {
                        ICON_COLOURS[(rec.class as usize - 2).min(1)]
                    } else {
                        ICON_COLOURS[(rec.class as usize).min(1)]
                    };
                    let [x, y] = at([ICON_AT[0] + STEP[0] * cf, ICON_AT[1] + STEP[1] * rf]);
                    if let Some((tex, [tw, th])) = icon(rec.icon, 0) {
                        out.push(Quad { pos: [[x, y], [x + 32.0, y], [x, y + 32.0], [x + 32.0, y + 32.0]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba: gui::rgba(colour) });
                    }
                    // `0x42d360`: the experience (`0x139868 + 4·item`, ÷ 32) of the upgrade's (`+0x5c`); a weapon
                    // without an upgrade full. Not on a placeholder icon. The New Game+ colours (`0x2f51a0`) not ported.
                    if rec.icon != NO_ICON {
                        let [bx, by] = at([BAR_AT[0] + BAR_STEP[0] * cf, BAR_AT[1] + BAR_STEP[1] * rf]);
                        let xp = v.save.i32(Scope::Global, 0x139868 + 4 * item as u32) >> 5;
                        let fill = if rec.xp_max < 1 { 1.0 } else { (xp.max(0) as f32 / rec.xp_max as f32).min(1.0) };
                        let c = if rec.class == 0 && 0 < rec.xp_max { BAR_UPGRADE } else { BAR_FILL };
                        gui::rect(out, by as i32, (by + BAR[1]) as i32, bx as i32, (bx + BAR[0]) as i32, gui::rgba(BAR_BACK));
                        gui::rect(out, by as i32, (by + BAR[1]) as i32, bx as i32, (bx + BAR[0] * fill) as i32, gui::rgba(c));
                    }
                }
                sprite(out, FRAME.0, cell, gui::rgba(if have && item == held { FRAME_HELD } else { FRAME.1 }));
            }
        }
        let [c, r] = self.weapon_cell;
        sprite(out, SELECTION, at([CELL_AT[0] + STEP[0] * c as f32, CELL_AT[1] + STEP[1] * r as f32]), self.pulse_colour());
        sprite(out, OVERLAY.0, AT, gui::rgba(OVERLAY.1));
        let centred = |out: &mut Vec<Quad>, t: &[u8], p: [f32; 2]| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, p[0] - (w >> 1) as f32, p[1], 1.0, gui::rgba(0x80f0_f0f0));
        };
        centred(out, a.strings.get(TITLE), at(TITLE_AT));
        let item = v.tables.grid(Grid::Weapons).get(c + r * COLS).map_or(0, |g| g.item as i32);
        let rec = record(v.tables, v.save, item);
        if let (true, Some(rec)) = (0 < item && had(v.save, item), rec) {
            centred(out, a.strings.get(rec.name), at(NAME_AT));
            let line = if rec.uses_ammo {
                format!("{}:  {}/{}", String::from_utf8_lossy(a.strings.get(AMMO)), thousands(ammo(v.save, item)), thousands(rec.max_ammo as i32)).into_bytes()
            } else {
                a.strings.get(NO_AMMO).to_vec()
            };
            centred(out, &line, at(AMMO_AT));
        }
        self.draw_picture(out, v, PICTURE);
    }

    /// The Gadgets page (`0x43d568`): the page's sprites, the title, the three grids, the selection in the section
    /// it is in, the labels. Not drawn yet: the selected item's model (`0x3f9ec`).
    fn draw_gadgets(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        use gadgets::*;
        for (id, c) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, 0.0, [1.0, 1.0], gui::rgba(c)); }
        }
        let centred = |out: &mut Vec<Quad>, t: &[u8], o: [f32; 2]| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, AT[0] + o[0] - (w >> 1) as f32, AT[1] + o[1], 1.0, gui::rgba(0x80f0_f0f0));
        };
        centred(out, a.strings.get(TITLE.0), TITLE.1);
        let [c, r] = self.gadget_cell;
        let spec = spec(self.gadget_section);
        let current = v.tables.grid(spec.grid).get(c + r * spec.cols).map_or(0, |g| g.item as i32);
        for s in [&HAND, &PACKS, &BOOTS] {
            self.draw_grid(out, a, v, icon, s, AT, FRAME, current);
        }
        if let Some(s) = a.sprites.get(&SELECTION) { gui::sprite(out, s, spec.frame(AT, c, r), 0.0, [1.0, 1.0], self.pulse_colour()); }
        for (id, o) in LABELS { centred(out, a.strings.get(id), o); }
        self.draw_picture(out, v, PICTURE);
    }

    /// The Items page (`0x43c2d8`): the page's sprites, the title and "Exit", the four grids, the counters' panel
    /// (`0x43b8a8`: in the counters, the one selected, else the platinum bolts), the selection.
    fn draw_items(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        use items::*;
        for (id, c) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, 0.0, [1.0, 1.0], gui::rgba(c)); }
        }
        // `align`: 0 left, 1 centred, 2 right (a text element's `+0x44`).
        let text = |out: &mut Vec<Quad>, t: &[u8], o: [f32; 2], align: i32, scale: f32| {
            let w = gui::text_width(&a.glyphs, t, scale);
            let x = AT[0] + o[0] - (w * align / 2) as f32;
            gui::text(out, &a.glyphs, 1, t, x, AT[1] + o[1], scale, gui::rgba(0x80f0_f0f0));
        };
        text(out, a.strings.get(TITLE.0), TITLE.1, 1, 1.0);
        text(out, a.strings.get(EXIT.0), EXIT.1, 0, 1.0);
        let s = self.items_section;
        let [c, r] = self.items_cell;
        let spec = SPECS[s];
        let current = self.items_current(v.tables);
        for g in SPECS {
            self.draw_grid(out, a, v, icon, g, AT, FRAME, current);
        }
        let counter = if s == 3 { c + r * 2 } else { 0 };
        let g = |addr: u32| v.save.i32(Scope::Global, addr);
        let lines: Vec<(u32, i32)> = match counter {
            0 => {
                let (found, spent) = (platinum_bolts(v.save), v.save.u8(Scope::Global, 0x139648) as i32);
                LABELS.iter().copied().zip([found, spent, (found - spent).clamp(0, 40)]).collect()
            }
            1 => vec![(LABELS[0], v.save.bytes(Scope::Global, 0x1a7a22, 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]) as i32))],
            2 => vec![(LABELS[0], g(0x1a7a24))],
            _ => vec![(LABELS[0], g(0x1a7a04))],
        };
        let below = if counter == 0 { 0.0 } else { 16.0 };
        for (&[x, y], (label, value)) in LINES_AT.iter().zip(&lines) {
            text(out, a.strings.get(*label), [x, y], 0, 1.0);
            text(out, value.to_string().as_bytes(), [x + VALUE_X, y + below], 2, 1.0);
        }
        text(out, a.strings.get(COUNTER_TEXT[counter]), DESCRIPTION_AT, 1, 0.9);
        if current == counter as i32 { text(out, a.strings.get(COUNTER_TEXT[counter]), TITLE_AT, 1, 1.0); }
        if counter == 0 {
            let [x0, y0, x1, y1] = RULE;
            let (bx, by) = (AT[0] as i32, AT[1] as i32);
            gui::rect(out, by + y0, by + y1, bx + x0, bx + x1, gui::rgba(0x55f0_c070));
        }
        if let Some(sp) = a.sprites.get(&SELECTION) { gui::sprite(out, sp, spec.frame(AT, c, r), 0.0, [1.0, 1.0], self.pulse_colour()); }
        self.draw_description(out, a, items::DESCRIPTION);
        self.draw_picture(out, v, PICTURE);
    }

    /// The grid drawer (`0x42e0c8`) for the pages without upgrade bars: per cell not left out, a plain icon (kind 2)
    /// or the item's icon when had (`0x60f0f0b0`; `0xea85` cells keep theirs), the frame sprite (light when the item is
    /// in the spec's body slot), and the selected item's name. Item 7 shows `0xea9a`, or item 0x31's icon when only
    /// that is had. Not drawn: item 0x37's pieces before it is had (`0x13963c`..).
    #[allow(clippy::too_many_arguments)]
    fn draw_grid(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, spec: &GridSpec, base: [f32; 2], frame: u32, current: i32) {
        let cells = v.tables.grid(spec.grid);
        for r in 0..spec.rows {
            for c in 0..spec.cols {
                let k = c + r * spec.cols;
                if spec.skip.contains(&k) { continue; }
                let Some(cell) = cells.get(k) else { continue };
                let item = cell.item as i32;
                let [x, y] = [base[0] + spec.icon_at[0] + spec.icon_step[0] * c as f32, base[1] + spec.icon_at[1] + spec.icon_step[1] * r as f32];
                let mut put = |id: u16, f: u16| {
                    if let Some((tex, [tw, th])) = icon(id, f) {
                        out.push(Quad { pos: [[x, y], [x + 32.0, y], [x, y + 32.0], [x + 32.0, y + 32.0]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba: gui::rgba(0x60f0_f0b0) });
                    }
                };
                let mut colour = 0x30f0_c070;
                if cell.kind == 2 {
                    put(cell.icon, cell.frame);
                } else if 0 < item && (had(v.save, item) || (item == 7 && had(v.save, 0x31))) {
                    let shown = if cell.icon == 0xea85 {
                        Some(0xea85)
                    } else if item == 7 {
                        if had(v.save, 7) { Some(0xea9a) } else { record(v.tables, v.save, 0x31).map(|r| r.icon) }
                    } else {
                        record(v.tables, v.save, item).map(|r| r.icon)
                    };
                    if let Some(id) = shown { put(id, 0); }
                    if spec.slot != 2 && self.equipped(v.save, spec.slot) == item { colour = 0x80ff_de8d; }
                    if item == current && shown.is_some() {
                        if let Some(rec) = record(v.tables, v.save, item) {
                            let t = a.strings.get(rec.name);
                            let w = gui::text_width(&a.glyphs, t, 1.0);
                            gui::text(out, &a.glyphs, 1, t, base[0] + spec.name_at[0] - (w >> 1) as f32, base[1] + spec.name_at[1], 1.0, gui::rgba(0x80f0_f0f0));
                        }
                    }
                }
                if let Some(s) = a.sprites.get(&frame) { gui::sprite(out, s, spec.frame(base, c, r), 0.0, [1.0, 1.0], gui::rgba(colour)); }
            }
        }
    }

    /// The pause list (`0x43fc18`, button rows): per row the main menu's two button sprites (keyframe 0.37; the
    /// selected frame pulsing `0x20fffeed`..`0x70fffeed`) and the label centred 11 below (font 1: yellow when
    /// selected; grey for a disabled row, which on foot there is none); the rows centred on the screen.
    fn draw_pause(&self, out: &mut Vec<Quad>, a: &Assets) {
        use pause::*;
        let rows = pause_rows();
        let n = rows.len() as f32;
        let y0 = (208.0 - (ROW_HEIGHT + 0.5).floor() * n * 0.5) as i32 as f32;
        let k = self.pulse % 40;
        let t = if k < 20 { k as f32 / 20.0 } else { 1.0 - (k - 20) as f32 / 20.0 };
        for (i, &row) in rows.iter().enumerate() {
            let y = y0 + BUTTON[1] + BUTTON[2] * i as f32;
            let at = [AT[0] + BUTTON[0], y];
            if let Some(s) = a.sprites.get(&FILL.0) { gui::sprite(out, s, at, BUTTON_KEY, [1.0, 1.0], gui::rgba(FILL.1)); }
            let frame = if i == self.pause_row { gui::lerp_colour(t, 0x70ff_feed, 0x20ff_feed) } else { gui::rgba(0x55f0_c070) };
            if let Some(s) = a.sprites.get(&FRAME) { gui::sprite(out, s, at, BUTTON_KEY, [1.0, 1.0], frame); }
            let colour = if i == self.pause_row { 0x70ff_feed } else { 0x80f0_f0f0 };
            let label: &[u8] = if row == PauseRow::Port { b"Port Options" } else { a.strings.get(row.text()) };
            let w = gui::text_width(&a.glyphs, label, 1.0);
            gui::text(out, &a.glyphs, 1, label, AT[0] + LABEL[0] - (w >> 1) as f32, y0 + LABEL[1] + LABEL[2] * i as f32, 1.0, gui::rgba(colour));
        }
    }

    /// The in-game Options list (`0x438b48`): the frame (sprites 0x91..0x94), the selection (0x95), the title, the
    /// labels (the front end's Options list's places) and the row icons.
    fn draw_pause_options(&self, out: &mut Vec<Quad>, a: &Assets, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        let rows: Vec<(u32, (u16, u16))> = PauseOption::ALL.iter().enumerate().map(|(i, o)| (o.text(), (pause::OPTIONS_ICON, i as u16))).collect();
        self.draw_list(out, a, icon, pause::OPTIONS_TEXT, 1.0, &rows, self.options_row, list::EXIT_AT);
    }

    /// The Help list (the in-game list in mode 0: seven rows, the frame's first keyframe).
    fn draw_help(&self, out: &mut Vec<Quad>, a: &Assets, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        let rows: Vec<(u32, (u16, u16))> = HelpTopic::ALL.iter().enumerate().map(|(i, t)| (t.text(), (list::HELP_ICON, i as u16))).collect();
        self.draw_list(out, a, icon, list::HELP_TEXT, 0.0, &rows, self.help_row, list::EXIT_AT);
    }

    /// The Help Controls page (see [`help_controls`]).
    fn draw_help_controls(&self, out: &mut Vec<Quad>, a: &Assets, v: &View) {
        use help_controls::*;
        for (id, c, k) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, k, [1.0, 1.0], gui::rgba(c)); }
        }
        for (t, [x, y]) in [(TITLE.0, TITLE.1), (options::EXIT_TEXT, EXIT_AT)] {
            let t = a.strings.get(t);
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, AT[0] + x - (w >> 1) as f32, AT[1] + y, 1.0, gui::rgba(0x80f0_f0f0));
        }
        let want = self.pictures(v);
        for (k, rect) in PICTURES.into_iter().enumerate() { draw_slot(out, v, k, want[k], rect); }
    }

    /// The Moves page (see [`moves`]).
    fn draw_moves(&self, out: &mut Vec<Quad>, a: &Assets, v: &View) {
        use moves::*;
        for (id, c) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, 0.0, [1.0, 1.0], gui::rgba(c)); }
        }
        let text = |out: &mut Vec<Quad>, t: &[u8], [x, y]: [f32; 2], align: i32, colour: u32| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, x - (w * align / 2) as f32, y, 1.0, gui::rgba(colour));
        };
        text(out, a.strings.get(TITLE.0), [AT[0] + TITLE.1[0], AT[1] + TITLE.1[1]], 1, 0x80f0_f0f0);
        text(out, a.strings.get(options::EXIT_TEXT), [AT[0] + EXIT_AT[0], AT[1] + EXIT_AT[1]], 2, 0x80f0_f0f0);
        let [cx, top, h] = LIST;
        for (i, &t) in ROWS.iter().enumerate() {
            let y = top + FIRST + PITCH * i as i32 - self.moves_scroll;
            if y < top + 4 || top + h - 4 < y + LINE { continue; }
            text(out, a.strings.get(t), [cx as f32, y as f32], 1, if i == self.moves_row { SELECTED } else { 0x80f0_f0f0 });
        }
        self.draw_description(out, a, DESCRIPTION);
        self.draw_picture(out, v, PICTURE);
    }

    /// A Help item page (`0x43a820` and the page's panels): see [`help_items`].
    fn draw_help_items(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, t: HelpTopic) {
        use help_items::*;
        for (id, c) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, 0.0, [1.0, 1.0], gui::rgba(c)); }
        }
        let text = |out: &mut Vec<Quad>, t: &[u8], o: [f32; 2], align: i32| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, AT[0] + o[0] - (w * align / 2) as f32, AT[1] + o[1], 1.0, gui::rgba(0x80f0_f0f0));
        };
        let title = [a.strings.get(t.text()), b" ", a.strings.get(HELP)].concat();
        text(out, &title, TITLE_AT, 1);
        let items = help_items_of(t, v.tables, v.save);
        let (px, py) = (AT[0] + LIST_AT[0], AT[1] + LIST_AT[1]);
        // `0x439f90`: the selection's box, its edge pulsing.
        let k = self.pulse % 40;
        let p = if k < 20 { k as f32 / 20.0 } else { 1.0 - (k - 20) as f32 / 20.0 };
        let (x, y) = (px as i32, py as i32);
        gui::rect(out, y - 4, y + 37, x - 4, x + 36, gui::lerp_colour(p, BOX.0, BOX.1));
        gui::rect(out, y - 2, y + 35, x - 2, x + 34, gui::rgba(BOX.0));
        if let Some(sel) = self.help_list.sel.filter(|&s| s < items.len()) {
            let (centre, reach) = (py + ICON / 2.0, ICON / 2.0 + 4.0 * SPACING as f32);
            let alpha = |y: f32| (((1.0 - ((centre - y).abs() * FADE).min(reach) / reach) * 255.0) as i32).min(0x80) as u8;
            let first = sel - sel.min(VISIBLE);
            let last = (sel + VISIBLE).min(items.len() - 1);
            for (i, &item) in items.iter().enumerate().take(last + 1).skip(first) {
                let Some(rec) = record(v.tables, v.save, item) else { continue };
                let y = py + (SPACING * (i as i32 - sel as i32) + self.help_list.offset) as f32;
                let mut c = gui::rgba(COLOURS[(rec.mega && rec.class != 0) as usize]);
                c[3] = alpha(y + ICON / 2.0);
                if let Some((tex, [tw, th])) = icon(rec.icon, 0) {
                    out.push(Quad { pos: [[px, y], [px + ICON, y], [px, y + ICON], [px + ICON, y + ICON]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba: c });
                }
            }
            if let Some(rec) = record(v.tables, v.save, items[sel]) { text(out, a.strings.get(rec.name), NAME_AT, 1); }
        }
        text(out, a.strings.get(options::EXIT_TEXT), EXIT_AT, 2);
        self.draw_description(out, a, DESCRIPTION);
        self.draw_picture(out, v, PICTURE);
    }

    /// The in-game list (`0x438b48`): the frame (sprites 0x91..0x94, the mode's keyframe but 0x94's), the selection
    /// (0x95), the title, the rows' labels and icons; then the page's description panel and "△ Exit".
    #[allow(clippy::too_many_arguments)]
    fn draw_list(&self, out: &mut Vec<Quad>, a: &Assets, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, title: u32, key: f32, rows: &[(u32, (u16, u16))], selected: usize, exit_at: [f32; 2]) {
        use options::{ICONS_AT, ICON_RGBA, LABELS_AT, SELECTION, SELECTION_AT};
        use pause::*;
        let at = OPTIONS_AT;
        for (id, c, k) in OPTIONS_SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, at, if k == 0.0 { 0.0 } else { key }, [1.0, 1.0], gui::rgba(c)); }
        }
        if let Some(s) = a.sprites.get(&SELECTION) {
            let p = [at[0] + SELECTION_AT[0], at[1] + SELECTION_AT[1] + SELECTION_AT[2] * selected as f32];
            gui::sprite(out, s, p, 0.0, [1.0, 1.05], self.pulse_colour());
        }
        let centred = |out: &mut Vec<Quad>, t: &[u8], x: f32, y: f32, c: u32| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, x - (w >> 1) as f32, y, 1.0, gui::rgba(c));
        };
        centred(out, a.strings.get(title), at[0] + OPTIONS_TITLE[0], at[1] + OPTIONS_TITLE[1], 0x80f0_f0f0);
        for (i, &(text, (icon_id, frame))) in rows.iter().enumerate() {
            let c = if i == selected { 0x70ff_feed } else { 0x80f0_f0f0 };
            centred(out, a.strings.get(text), at[0] + LABELS_AT[0], at[1] + LABELS_AT[1] + LABELS_AT[2] * i as f32, c);
            let (x, y) = (at[0] + ICONS_AT[0], at[1] + ICONS_AT[1] + ICONS_AT[2] * i as f32);
            if let Some((tex, [tw, th])) = icon(icon_id, frame) {
                let rgba = gui::rgba(if i == selected { 0x70ff_feed } else { ICON_RGBA });
                out.push(Quad { pos: [[x, y], [x + 32.0, y], [x, y + 32.0], [x + 32.0, y + 32.0]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba });
            }
        }
        self.draw_description(out, a, list::DESCRIPTION);
        let t = a.strings.get(options::EXIT_TEXT);
        let w = gui::text_width(&a.glyphs, t, 1.0);
        gui::text(out, &a.glyphs, 1, t, exit_at[0] - w as f32, exit_at[1], 1.0, gui::rgba(0x80f0_f0f0));
    }

    /// The selection's colour (`0x2aa3f0(0x60442d00, 0x70fffeed, 20)`).
    fn pulse_colour(&self) -> [u8; 4] {
        let k = self.pulse % 40;
        let t = if k < 20 { k as f32 / 20.0 } else { 1.0 - (k - 20) as f32 / 20.0 };
        gui::lerp_colour(t, 0x70ff_feed, 0x6044_2d00)
    }

    /// The Options list's frame (`0x343668`): the two frame sprites at the row count's keyframe and the selection.
    fn draw_list_frame(&self, out: &mut Vec<Quad>, a: &Assets, rows: usize, selected: usize) {
        use options::*;
        let key = KEYFRAME.get(rows.wrapping_sub(1)).copied().unwrap_or(0.0);
        for (id, c) in FRAMES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, key, [1.0, 1.0], gui::rgba(c)); }
        }
        if let Some(s) = a.sprites.get(&SELECTION) {
            let at = [AT[0] + SELECTION_AT[0], AT[1] + SELECTION_AT[1] + SELECTION_AT[2] * selected as f32];
            gui::sprite(out, s, at, 0.0, [1.0, 1.05], self.pulse_colour());
        }
    }

    /// `0x343668`: the frame, the rows' labels (`0x348e70`: font 1 at the row's scale, centred; the selected one
    /// yellow; 16:9's 3 lower) and the rows' icons (32×32).
    fn draw_options(&self, out: &mut Vec<Quad>, a: &Assets, v: &View, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        use options::*;
        self.draw_list_frame(out, a, v.option_rows.len(), self.row);
        for (i, row) in v.option_rows.iter().enumerate() {
            let colour = gui::rgba(if i == self.row { 0x70ff_feed } else { 0x80f0_f0f0 });
            let y = AT[1] + LABELS_AT[1] + LABELS_AT[2] * i as f32;
            let (t, scale, dy): (&[u8], f32, f32) = match *row {
                OptionRow::Game { text, scale, .. } => (a.strings.get(text), scale, if text == 0x307a { 3.0 } else { 0.0 }),
                OptionRow::Port => (b"Port Options", 1.0, 0.0),
            };
            let w = gui::text_width(&a.glyphs, t, scale);
            gui::text(out, &a.glyphs, 1, t, AT[0] + LABELS_AT[0] - (w >> 1) as f32, y + dy, scale, colour);
            if let OptionRow::Game { icon: (id, f), .. } = *row {
                let (x, y) = (AT[0] + ICONS_AT[0], AT[1] + ICONS_AT[1] + ICONS_AT[2] * i as f32);
                if let Some((tex, [tw, th])) = icon(id, f) {
                    out.push(Quad { pos: [[x, y], [x + 32.0, y], [x, y + 32.0], [x + 32.0, y + 32.0]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba: gui::rgba(ICON_RGBA) });
                }
            }
        }
    }

    /// Port Options in the Options list's frame (five rows at a time): the title above, each row's label in the row's
    /// slot and its value in the frame's right panel, the selected row yellow.
    fn draw_port(&self, out: &mut Vec<Quad>, a: &Assets, v: &View) {
        use options::*;
        let shown = PORT_VISIBLE.min(ENTRIES.len());
        self.draw_list_frame(out, a, shown, self.port_row - self.port_top);
        let white = gui::rgba(0x80f0_f0f0);
        let title = b"Port Options";
        let w = gui::text_width(&a.glyphs, title, 1.0);
        gui::text(out, &a.glyphs, 1, title, 256.0 - (w >> 1) as f32, 52.0, 1.0, white);
        // The labels where the Options rows' are; the values centred in the frame's right panel.
        let centred = |out: &mut Vec<Quad>, t: &[u8], x: f32, y: f32, c: [u8; 4]| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, x - (w >> 1) as f32, y, 1.0, c);
        };
        for (k, e) in ENTRIES.iter().enumerate().skip(self.port_top).take(shown) {
            let colour = gui::rgba(if k == self.port_row { 0x70ff_feed } else { 0x80f0_f0f0 });
            let y = AT[1] + LABELS_AT[1] + LABELS_AT[2] * (k - self.port_top) as f32;
            centred(out, e.label.as_bytes(), AT[0] + LABELS_AT[0], y, colour);
            let value = e.values.get(v.port.values.get(k).copied().unwrap_or(0) as usize).copied().unwrap_or("");
            centred(out, value.as_bytes(), AT[0] + PORT_VALUE_X, y, colour);
        }
        for (id, at) in [(options::TOGGLE_TEXT, 309.0), (options::EXIT_TEXT, 335.0)] {
            let t = a.strings.get(id);
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, 256.0 - (w >> 1) as f32, at, 1.0, white);
        }
    }

    /// `0x33a9f8`: the slot column's sprites, its title (not on the overwrite question: `0x2caa38`), Load's labels
    /// (`0x1a8c88` hides them on New Game's page), the selection.
    fn draw_window(&self, out: &mut Vec<Quad>, a: &Assets) {
        use window::*;
        for (id, c) in SPRITES {
            if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, AT, 0.0, [1.0, 1.0], gui::rgba(c)); }
        }
        // `0x3378a0`: font 1, centred.
        let label = |out: &mut Vec<Quad>, id: u32, [dx, dy]: [f32; 2]| {
            let t = a.strings.get(id);
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, AT[0] + dx - (w >> 1) as f32, AT[1] + dy, 1.0, gui::rgba(0x80f0_f0f0));
        };
        let load = self.page == Page::Load || (self.page == Page::Overwrite && self.load);
        if self.page != Page::Overwrite { label(out, if load { LOAD_GAME } else { SAVE_GAME }, TITLE); }
        // `0x33a9f8`: the labels show unless the front end hides them (its New Game page).
        if self.page == Page::Load || (self.in_game && self.page == Page::Save) {
            label(out, SELECT_FILE, SELECT);
            label(out, EXIT_TEXT, EXIT);
        }
        // `0x2aa3f0(0x60442d00, 0x70fffeed, 20)`.
        let k = self.pulse % 40;
        let t = if k < 20 { k as f32 / 20.0 } else { 1.0 - (k - 20) as f32 / 20.0 };
        if let Some(s) = a.sprites.get(&SELECTION) {
            let at = [AT[0] + SELECTION_AT[0], AT[1] + self.slot as f32 * SELECTION_STEP + SELECTION_AT[1]];
            gui::sprite(out, s, at, 0.0, [1.0, 1.0], gui::lerp_colour(t, 0x70ff_feed, 0x6044_2d00));
        }
    }

    /// `0x2de768`: the page's picture, then per slot its play time, bolts and date (or EMPTY).
    fn draw_slots(&self, out: &mut Vec<Quad>, a: &Assets, card: &MemCard, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>) {
        use slots::*;
        if card.status == status::CHECK { return; }
        let [px, py, pw, ph] = PICTURE;
        draw_icon(out, icon, ICON_PICTURE, 0, [px, py, pw, ph], PICTURE_ALPHA);
        let shown = card.idle() && 10 < self.idle && card.cards[0].ty == TYPE_PS2;
        let font = |out: &mut Vec<Quad>, x: i32, y: i32, c: u32, t: &[u8]| gui::text(out, &a.glyphs_2, 2, t, x as f32, y as f32, 1.0, gui::rgba(c));
        let icon_at = |out: &mut Vec<Quad>, id: u16, f: u16, x: i32, y: i32| draw_icon(out, icon, id, f, [x as f32, y as f32, ICON, ICON], 0x80);
        let mut y = SLOTS.y;
        for (i, p) in card.cards[0].previews.iter().enumerate() {
            if !shown {
                y += 3 * LINE;
            } else if p.level != -1 {
                let colour = if self.slot == i { 0x70ff_feed } else { 0x80f0_f0f0 };
                let mut hours = p.word_bc8 / 0x34bc0;
                let mut minutes = p.word_bc8 / 0xe10 - hours * 60;
                if 99 < hours { (hours, minutes) = (99, 59); }
                icon_at(out, ICON_SLOT, 3, X + 4, y + Y);
                font(out, X + ICON as i32 + 6, y + Y, colour, format!("{hours:02}:{minutes:02}").as_bytes());
                if p.byte_12 != 0 {
                    icon_at(out, ICON_SLOT, 4, X + SECOND_ICON, y + Y);
                    font(out, X + ICON as i32 + 2 + SECOND_ICON, y + Y, colour, p.byte_12.min(99).to_string().as_bytes());
                }
                y += LINE;
                let bolts = p.bolts.min(9_999_999);
                let digits = bolts.to_string();
                icon_at(out, ICON_BOLT, 0, X + 4, y + Y);
                let right = X + ICON as i32 + 6 + BOLTS_X;
                let w = gui::text_width(&a.glyphs_2, digits.as_bytes(), 1.0);
                font(out, right - w, y + Y, colour, digits.as_bytes());
                let (mark, (dx, dy)) = if matches!(card_language(), 3..=5) { (".", STOP) } else { (",", COMMA) };
                let mut k = 3.0;
                while k < digits.len() as f32 {
                    let x = right + dx - (DIGIT * k) as i32;
                    let w = gui::text_width(&a.glyphs_2, mark.as_bytes(), 1.0);
                    font(out, x - w, y + Y + dy, colour, mark.as_bytes());
                    k += 3.0;
                }
                y += LINE;
                let c = p.clock;
                icon_at(out, ICON_SLOT, 2, X + 4, y + Y);
                font(out, X + ICON as i32 + 6, y + Y, colour, format!("{:02x}/{:02x}/{:02x}", c[6], c[5], c[7]).as_bytes());
                y += LINE;
            } else {
                y += LINE;
                let t = a.strings.get(text::EMPTY);
                let w = gui::text_width(&a.glyphs_2, t, 1.0);
                font(out, SLOTS.x + SLOTS.w / 2 - (w >> 1), y + Y, 0x80f0_f0f0, t);
                y += 2 * LINE;
            }
            y += GAP;
        }
    }

    /// `0x2dd638`: the selected slot's planet and place, centred on the panel's left edge, or EMPTY.
    fn draw_planet(&self, out: &mut Vec<Quad>, a: &Assets, card: &MemCard) {
        if !(card.idle() && 10 < self.idle && card.cards[0].ty == TYPE_PS2) { return; }
        let level = card.cards[0].previews[self.slot].level % 0x1c;
        let centred = |out: &mut Vec<Quad>, y: i32, t: &[u8]| {
            let w = gui::text_width(&a.glyphs, t, 1.0);
            gui::text(out, &a.glyphs, 1, t, (PLANET.x - (w >> 1)) as f32, y as f32, 1.0, gui::rgba(0x80f0_f0f0));
        };
        let half = 16 / 2;
        if level == -1 {
            centred(out, PLANET.y + half, a.strings.get(text::EMPTY));
            return;
        }
        let Some(&(name, place)) = usize::try_from(level).ok().and_then(|l| PLANETS.get(l)) else { return };
        let name = if matches!(level, 2 | 5 | 10 | 0x17..=0x1a) {
            a.strings.get(name).to_vec()
        } else {
            [a.strings.get(text::PLANET), b" ", a.strings.get(name)].concat()
        };
        centred(out, PLANET.y + if place < 0 { half } else { 0 }, &name);
        if 0 <= place { centred(out, PLANET.y + 16, a.strings.get(place as u32)); }
    }

    /// `0x2db700`: while the card works (or has been idle under 11 frames), its message (checking, or the save's /
    /// load's) in orange over a black shadow, centred in the panel.
    fn draw_message(&self, out: &mut Vec<Quad>, a: &Assets, card: &MemCard) {
        if card.cards[0].ty != TYPE_PS2 || (card.idle() && 10 < self.idle) { return; }
        let t = a.strings.get(if self.waiting { self.message } else { text::CHECKING });
        let r = MESSAGE;
        let mut b = TextBox { top: r.y + 1, bottom: r.y + r.h + 1, left: r.x + 1, right: r.x + r.w + 1, x: r.x + (r.w >> 1), y: r.y + 5, line: 0x10, flags: text_box::CENTRE | text_box::MEASURE, ..Default::default() };
        gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, [0; 4]);
        b.y = r.y + ((r.h - b.height) >> 1);
        b.flags ^= text_box::MEASURE;
        gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, gui::rgba(0x8000_0000));
        (b.top, b.bottom, b.left, b.right, b.x, b.y) = (b.top - 1, b.bottom - 1, b.left - 1, b.right - 1, b.x - 1, b.y - 1);
        gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, gui::rgba(0x80ff_a888));
    }
}

/// Item `item` had (`0x1a7b00`).
fn had(save: &SaveData, item: i32) -> bool { save.u8(Scope::Global, 0x1a7b00 + item as u32) != 0 }

/// Item `item`'s ammo (`0x139688`).
fn ammo(save: &SaveData, item: i32) -> i32 { save.i32(Scope::Global, 0x139688 + 4 * item as u32) }

/// Item `item`'s record: its row `0x139568[item]` (an upgrade moves it; a save without the table: the item's own).
fn record<'a>(tables: &'a MenuTables, save: &SaveData, item: i32) -> Option<&'a rc_formats::disc::menu_tables::ItemRecord> {
    let i = u32::try_from(item).ok()?;
    let row = save.bytes(Scope::Global, 0x139568 + i, 1).map_or(0, |b| b[0]);
    tables.items.get(if row == 0 { i as usize } else { row as usize })
}

/// Picture slot `slot` in `rect` when the engine has `want` there.
fn draw_slot(out: &mut Vec<Quad>, v: &View, slot: usize, want: Option<(PictureTable, u16)>, [x, y, w, h]: [f32; 4]) {
    let Some(p) = want else { return };
    if v.pictures[slot] != Some(p) { return; }
    let th = p.0.height() as f32;
    out.push(Quad { pos: [[x, y], [x + w, y], [x, y + h], [x + w, y + h]], uv: [[0.0, 0.0], [256.0, 0.0], [0.0, th], [256.0, th]], tex: Tex::Picture(gui::Picture::Item(slot as u8)), rgba: [0x80; 4] });
}

/// A Help item page's items: its grid walked (`0x34dcd8`: the Weapons grid; `0x34dd58`: the hand items), those had.
fn help_items_of(t: HelpTopic, tables: &MenuTables, save: &SaveData) -> Vec<i32> {
    let g = if t == HelpTopic::Gadgets { Grid::Hand } else { Grid::Weapons };
    tables.walk(g).iter().map(|&i| i as i32).filter(|&i| had(save, i)).collect()
}

/// `0x327c68`: the platinum bolts found, 4 a level (`0x19b278 + 4·level`, one byte each; level 2 another 4 at
/// `0x19b2e0`), level 0x1a left out; at most 40.
pub fn platinum_bolts(save: &SaveData) -> i32 {
    let found = |at: u32| (0..4).filter(|&k| save.u8(Scope::Global, at + k) != 0).count() as i32;
    (0..0x1c).filter(|&l| l != 0x1a).map(|l| found(0x19b278 + 4 * l) + if l == 2 { found(0x19b2e0) } else { 0 }).sum::<i32>().clamp(0, 40)
}

/// `%d`, or `%d,%03d` from 1000.
fn thousands(n: i32) -> String { if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) } }

/// The pause list's rows on foot.
pub fn pause_rows() -> &'static [PauseRow] { PauseRow::ALL }


/// What the pages show besides their own state: the card, the save data's options, the port's settings, the Options
/// rows.
pub struct View<'a> {
    pub card: &'a MemCard,
    pub save: &'a SaveData,
    pub port: &'a PortValues,
    pub option_rows: &'a [OptionRow],
    pub tables: &'a MenuTables,
    /// The item pictures in [`gui::Picture::Item`]'s slots now ([`Menus::pictures`]', once the engine has them).
    pub pictures: [Option<(PictureTable, u16)>; 2],
}

/// A toggle page's state: 16:9 is the port's aspect being wide; the others their option byte.
fn toggle_on(t: Toggle, cx: &Ctx) -> bool {
    if t == Toggle::Widescreen { cx.port.get(Setting::Aspect) != 0 } else { cx.save.u8(Scope::Global, t.byte()) != 0 }
}

fn toggle_shown(t: Toggle, v: &View) -> bool {
    if t == Toggle::Widescreen { v.port.get(Setting::Aspect) != 0 } else { v.save.u8(Scope::Global, t.byte()) != 0 }
}

/// A toggle page (`0x33d3c0` …): the window (`0x33bf90`: sprites 0x8b..0x8d at the page's keyframe, the title,
/// "✕ Toggle", "△ Exit"), then "<setting>: on / off" centred at (256, 170) in font 1.
fn draw_toggle(out: &mut Vec<Quad>, a: &Assets, t: Toggle, on: bool) {
    use options::*;
    for (id, c) in TOGGLE_SPRITES {
        if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, TOGGLE_AT, t.frame(), [1.0, 1.0], gui::rgba(c)); }
    }
    let centred = |out: &mut Vec<Quad>, text: &[u8], x: f32, y: f32, c: u32| {
        let w = gui::text_width(&a.glyphs, text, 1.0);
        gui::text(out, &a.glyphs, 1, text, x - (w >> 1) as f32, y, 1.0, gui::rgba(c));
    };
    for (id, [dx, dy]) in [(t.title(), TOGGLE_TITLE), (TOGGLE_TEXT, TOGGLE_TOGGLE), (EXIT_TEXT, TOGGLE_EXIT)] {
        centred(out, a.strings.get(id), TOGGLE_AT[0] + dx, TOGGLE_AT[1] + dy, 0x80f0_f0f0);
    }
    let line = [a.strings.get(t.text()), b": ", a.strings.get(if on { ON } else { OFF })].concat();
    centred(out, &line, 256.0, 170.0, if t == Toggle::Subtitles { 0x80d0_d0d0 } else { 0x80f0_f0f0 });
}

/// A setting page's window (`0x431fa8`): sprites 0x8b..0x8d at (255, 195) at the page's keyframe, the title,
/// "✕ Toggle" and "△ Exit".
fn draw_window_page(out: &mut Vec<Quad>, a: &Assets, frame: f32, title: u32) {
    use options::*;
    for (id, c) in TOGGLE_SPRITES {
        if let Some(s) = a.sprites.get(&id) { gui::sprite(out, s, TOGGLE_AT, frame, [1.0, 1.0], gui::rgba(c)); }
    }
    for (id, [dx, dy]) in [(title, TOGGLE_TITLE), (TOGGLE_TEXT, TOGGLE_TOGGLE), (EXIT_TEXT, TOGGLE_EXIT)] {
        let t = a.strings.get(id);
        let w = gui::text_width(&a.glyphs, t, 1.0);
        gui::text(out, &a.glyphs, 1, t, TOGGLE_AT[0] + dx - (w >> 1) as f32, TOGGLE_AT[1] + dy, 1.0, gui::rgba(0x80f0_f0f0));
    }
}

/// The language (`0x1a7bbc`): English until the options are ported.
fn card_language() -> u8 { 0 }

/// `FUN_0028f0d0(frame, x, y, w, h, alpha)`: a GUI image over the box, its colour 0x7f7f7f.
fn draw_icon(out: &mut Vec<Quad>, icon: &dyn Fn(u16, u16) -> Option<(Tex, [f32; 2])>, id: u16, frame: u16, [x, y, w, h]: [f32; 4], alpha: u8) {
    let Some((tex, [tw, th])) = icon(id, frame) else { return };
    out.push(Quad { pos: [[x, y], [x + w, y], [x, y + h], [x + w, y + h]], uv: [[0.0, 0.0], [tw, 0.0], [0.0, th], [tw, th]], tex, rgba: [0x7f, 0x7f, 0x7f, alpha] });
}

/// `0x2d9718` with New Game's rows (flags 0xc141a): font 2, line 14 + 2, centred on half the panel's width, each row
/// under the last from the panel's top + 17 − 7, white.
fn draw_rows(out: &mut Vec<Quad>, a: &Assets, rows: &[u32]) {
    let r = BUTTONS;
    let line = 0xe;
    let mut b = TextBox { top: r.y + 4, bottom: r.y + r.h - 4, left: r.x, right: r.x + r.w - 2, x: r.w >> 1, y: (line + 3) - line / 2 + r.y, line: line + 2, flags: text_box::CENTRE, ..Default::default() };
    for &id in rows {
        gui::text_in_box(out, &a.glyphs_2, 2, &mut b, a.strings.get(id), gui::rgba(0x80f0_f0f0));
        b.y += b.height;
    }
}

/// `0x2dc940`: the overwrite question, centred in its panel over a black shadow.
fn draw_question(out: &mut Vec<Quad>, a: &Assets) {
    let r = QUESTION;
    let t = a.strings.get(text::OVERWRITE);
    let mut b = TextBox { top: r.y, bottom: r.y + r.h + 1, left: r.x, right: r.x + r.w + 1, x: (r.x + r.w) >> 1, y: r.y + 5, line: 0x10, flags: text_box::CENTRE | text_box::MEASURE, ..Default::default() };
    b.width = r.w - 5;
    b.height = r.h - 5;
    gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, [0; 4]);
    b.y = (r.h - b.height) >> 1;
    b.flags ^= text_box::MEASURE;
    gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, gui::rgba(0x8000_0000));
    (b.top, b.bottom, b.left, b.right, b.x, b.y) = (b.top - 1, b.bottom - 1, b.left - 1, b.right - 1, b.x - 1, b.y - 1);
    gui::text_in_box(out, &a.glyphs_2, 2, &mut b, t, gui::rgba(0x80f0_f0f0));
}

/// `0x2caaa8`: "○ Yes" from the panel's left half-width and "△ No" right-aligned at its right.
fn draw_answers(out: &mut Vec<Quad>, a: &Assets) {
    let r = ANSWERS;
    let (x, half) = (r.x, r.w >> 1);
    let white = gui::rgba(0x80f0_f0f0);
    gui::text(out, &a.glyphs_2, 2, a.strings.get(text::YES_CIRCLE), (x - half) as f32, r.y as f32, 1.0, white);
    let no = a.strings.get(text::NO_TRIANGLE);
    let w = gui::text_width(&a.glyphs_2, no, 1.0);
    gui::text(out, &a.glyphs_2, 2, no, (x + half - w) as f32, r.y as f32, 1.0, white);
}

/// `0x338f88(…, box, 0x80f0f0f0, text, font 1, centred on the screen, −1, 0, buttons…)` with mode 4's box (x 96..416,
/// anchor 256, line 16): the text, a blank line and the buttons (two 15 spaces apart), measured, centred
/// vertically on the screen, framed (`0x27f208`: 10 pixels beyond the text's half width, 5 beyond its half height,
/// alpha 0x60, colour 0x442d00), then drawn in font 1.
fn dialog_box(out: &mut Vec<Quad>, a: &Assets, body: &[u8], buttons: &[u32]) {
    let mut t = body.to_vec();
    if !buttons.is_empty() {
        t.extend_from_slice(&[1, 1]);
        for (i, &b) in buttons.iter().enumerate() {
            if i > 0 { t.extend_from_slice(b"               "); }
            t.extend_from_slice(a.strings.get(b));
        }
    }
    let mut b = TextBox { top: 0, bottom: gui::SCREEN_H as i32, left: 0x60, right: 0x1a0, x: 0x100, y: 0x68, line: 0x10, flags: text_box::CENTRE | text_box::MIDDLE | text_box::MEASURE, ..Default::default() };
    gui::text_in_box(out, &a.glyphs, 1, &mut b, &t, [0; 4]);
    let top = (gui::SCREEN_H as i32 - b.height) >> 1;
    (b.top, b.bottom, b.y) = (top, top + b.height, top + (b.height >> 1));
    gui::text_in_box(out, &a.glyphs, 1, &mut b, &t, [0; 4]);
    let (hw, hh) = ((b.width >> 1) + 10, (b.height >> 1) + 5);
    gui::frame(out, b.y - hh, b.y + hh, b.x - hw, b.x + hw, 0x60, 0x442d00);
    b.flags &= !text_box::MEASURE;
    gui::text_in_box(out, &a.glyphs, 1, &mut b, &t, gui::rgba(0x80f0_f0f0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_boxes_come_from_centres() {
        assert_eq!(SLOTS, Rect { x: 34, y: 46, w: 112, h: 23 });
        assert_eq!(MESSAGE, Rect { x: 171, y: 112, w: 307, h: 101 });
    }
}
