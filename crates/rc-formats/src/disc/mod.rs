//! Readers for the NTSC-U `SCUS_972.68` v1.01 and v2.00 disc files. The extractor copies the ISO files
//! (`RC2.HDR`, `G/*.WAD`) as they are (docs/plan/bringup.md §2). The boot ELF layouts in §5 of that plan
//! use v2.00 addresses.
//!
//! - [`toc`]: `RC2.HDR`, the table of contents (global WAD headers: the movies, `MISC.WAD`'s parts, the GUI block).
//! - [`front_end`]: the front-end blob (`MISC.WAD` part 4): splash screens, the menu backdrop, the texture set
//!   (the font), the text tables.
//! - [`gui_sprite`]: the GUI sprite block (`BE_H`, `HUD.WAD`): the menus' vector sprites.
//! - [`item_picture`]: the pause pages' item pictures (`HUD.WAD`).
//! - [`level`]: a level file `G/LEVELn.WAD` and its lumps; [`gameplay`]: its gameplay file.
//! - [`armor`]: `ARMOR.WAD`, Ratchet's mesh and textures for level class 0.
//! - [`scene`]: `SCENEn.WAD`, a level's in-engine scenes.
//! - [`space`]: `SPACE.WAD`, the ship's paint.
//! - [`boot`]: reads from the boot ELF's loaded image (the font's glyph table, the menu definitions).

pub mod armor;
pub mod boot;
pub mod front_end;
pub mod gadget;
pub mod gameplay;
pub mod gui_sprite;
pub mod item_picture;
pub mod level;
pub mod level_map;
pub mod menu_tables;
pub mod planet_picture;
pub mod save_game;
pub mod scene;
pub mod space;
pub mod toc;

/// A picture as the GS holds it: RGBA bytes, alpha 0x80 = opaque (not scaled).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
