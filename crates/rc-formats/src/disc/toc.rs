//! `RC2.HDR`: the table of contents at disc sector 1001 (docs/formats/disc_layout.md §2.10). It starts with the
//! global WAD headers back to back, each `{s32 header size, s32 absolute sector, …}`, in the order of
//! [`Global`]; the boot ELF reads it to 0x14b540 and addresses the headers there (`MPEG` at 0x14b540, `MISC` at
//! 0x14b868, `HUD` at 0x14b8a8).

use crate::buf::{invalid, Buf, Result};

/// The global WAD headers, in their order in `RC2.HDR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global { Mpeg, Misc, Hud, Bonus, Audio, Space, Scene, Gadget, Armor }

/// `MISC.WAD`'s part holding the front end (`FUN_0026ede8`: sector `0x14b890` + `0x14b86c`, 0x14b894 sectors).
pub const MISC_FRONT_END: usize = 4;

/// The GUI sprite block's `{sector, sectors}` pair: `HUD` header + 0x1350 (`FUN_0034f308`: `0x14cbf8` / `0x14cbfc`).
const HUD_GUI_BLOCK: usize = 0x1350;

/// The pause pages' item pictures (the picture panel `0x3548f0`'s tables, `{sector, sectors}` pairs, sectors from
/// `HUD.WAD`'s start `0x14b8ac`, or `BONUS.WAD`'s `0x14d11c` with the panel's flag 0x10000): per page, its table in
/// the WAD's header and its rows. An unused row has no sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureTable {
    /// `0x14cea8`.
    Gadgets,
    /// `0x14cf08`.
    Weapons,
    /// `0x14d070`.
    Items,
    /// The Help pages' (256 × 128): Moves `0x14c360`, Weapons `0x14c3f0`, Gadgets `0x14c558`.
    HelpMoves,
    HelpWeapons,
    HelpGadgets,
    /// The Help Controls page's two halves of the pad (`0x14c310` / `0x14c338`), by controller configuration.
    ControlsLeft,
    ControlsRight,
    /// The ship's map page's backdrop (`0x14c950`, a row per level: the picture widget `0x286fd8`, flags 0x40022,
    /// streams the selected level's photo, 256 × 128, drawn over the whole screen by `0x3546e0`).
    Galaxy,
    /// The Skill Points page's (`0x14d920` in the `BONUS` header, a row per point: the panel `0x284ad8`, flags
    /// 0x10221).
    SkillPoints,
    /// The Movies page's (`0x14d7f0` in the `BONUS` header, a row per page row: the panel `0x284c70`) and its movie
    /// list's (`0x14d818`, a row per movie: the panel `0x284e08`), as the Skill Points page's.
    Movies,
    MovieList,
}

impl PictureTable {
    pub const ALL: [PictureTable; 12] = [
        PictureTable::Gadgets,
        PictureTable::Weapons,
        PictureTable::Items,
        PictureTable::HelpMoves,
        PictureTable::HelpWeapons,
        PictureTable::HelpGadgets,
        PictureTable::ControlsLeft,
        PictureTable::ControlsRight,
        PictureTable::Galaxy,
        PictureTable::SkillPoints,
        PictureTable::Movies,
        PictureTable::MovieList,
    ];

    fn table(self) -> (usize, usize) {
        match self {
            PictureTable::Gadgets => (0x1600, 12),
            PictureTable::Weapons => (0x1660, 45),
            PictureTable::Items => (0x17c8, 21),
            PictureTable::HelpMoves => (0xab8, 18),
            PictureTable::HelpWeapons => (0xb48, 45),
            PictureTable::HelpGadgets => (0xcb0, 12),
            PictureTable::ControlsLeft => (0xa68, 5),
            PictureTable::ControlsRight => (0xa90, 5),
            PictureTable::Galaxy => (0x10a8, 28),
            PictureTable::SkillPoints => (0x808, 30),
            PictureTable::Movies => (0x6d8, 5),
            PictureTable::MovieList => (0x700, 33),
        }
    }

    /// The global WAD holding the table and its pictures.
    pub fn global(self) -> Global { if self.bonus() { Global::Bonus } else { Global::Hud } }

    /// The tables in `BONUS.WAD`'s header (the Specials Menu's pages).
    fn bonus(self) -> bool { matches!(self, PictureTable::SkillPoints | PictureTable::Movies | PictureTable::MovieList) }

    /// The file of [`PictureTable::global`].
    pub fn file(self) -> &'static str { if self.bonus() { "G/BONUS.WAD" } else { "G/HUD.WAD" } }

    /// The pictures' height (their panel's `+0x3c`; all are 256 wide).
    pub fn height(self) -> u32 {
        match self {
            PictureTable::HelpMoves | PictureTable::HelpWeapons | PictureTable::HelpGadgets | PictureTable::Galaxy => 128,
            _ => 256,
        }
    }

    pub fn rows(self) -> usize { self.table().1 }
}

/// The disc's movie files, back to back on the disc: a movie's sector counts from the first one's start.
pub const MOVIE_FILES: [&str; 3] = ["G/MPEG.WAD", "G/MPEG1.WAD", "G/MPEG2.WAD"];

/// A run of sectors inside one global WAD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Sectors from the WAD's start.
    pub sector: u32,
    pub sectors: u32,
}

impl Part {
    pub fn bytes(&self) -> std::ops::Range<usize> { self.sector as usize * 2048..(self.sector + self.sectors) as usize * 2048 }
}

/// A movie: its bytes from the start of [`MOVIE_FILES`] taken as one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Movie {
    pub sector: u32,
    pub bytes: u32,
}

pub struct Toc<'a> {
    hdr: Buf<'a>,
    /// Offset of each global header in `RC2.HDR`.
    globals: Vec<usize>,
}

impl<'a> Toc<'a> {
    pub fn parse(hdr: &'a [u8]) -> Result<Toc<'a>> {
        let b = Buf(hdr);
        let mut globals = Vec::new();
        let mut o = 0;
        for _ in 0..9 {
            let size = b.i32(o)?;
            if size <= 8 || o + size as usize > hdr.len() { return invalid(format!("RC2.HDR: global header {} at {o:#x} has size {size:#x}", globals.len())); }
            globals.push(o);
            o += size as usize;
        }
        Ok(Toc { hdr: b, globals })
    }

    /// The header of a global WAD.
    pub(crate) fn header(&self, g: Global) -> Result<Buf<'a>> {
        let o = self.globals[g as usize];
        self.hdr.sub(o, self.hdr.u32(o)? as usize, "RC2.HDR global header")
    }

    /// `MISC.WAD` part `i`: the header's `{sector, sectors}` pairs from +8.
    pub fn misc_part(&self, i: usize) -> Result<Part> {
        let h = self.header(Global::Misc)?;
        Ok(Part { sector: h.u32(8 + i * 8)?, sectors: h.u32(12 + i * 8)? })
    }

    /// The GUI sprite block in `HUD.WAD`.
    pub fn gui_block(&self) -> Result<Part> {
        let h = self.header(Global::Hud)?;
        Ok(Part { sector: h.u32(HUD_GUI_BLOCK)?, sectors: h.u32(HUD_GUI_BLOCK + 4)? })
    }

    /// Row `i` of item picture table `t` in its WAD ([`PictureTable::file`]: a WAD stream of an
    /// [`crate::disc::item_picture`]); `None` past the table or for an unused row.
    pub fn item_picture(&self, t: PictureTable, i: usize) -> Result<Option<Part>> {
        let h = self.header(t.global())?;
        let (at, rows) = t.table();
        if rows <= i { return Ok(None); }
        let o = at + i * 8;
        let p = Part { sector: h.u32(o)?, sectors: h.u32(o + 4)? };
        Ok((p.sectors > 0).then_some(p))
    }

    /// Planet `level`'s local map and globe lump in `HUD.WAD`: the header's rows at +0x1188
    /// (`0x14ca30`), or the alternate set at +0x1268 (`0x14cb10`) with `alt`; `None` for an empty row.
    pub fn planet_picture(&self, level: usize, alt: bool) -> Result<Option<Part>> {
        let h = self.header(Global::Hud)?;
        if 0x1c <= level { return Ok(None); }
        let o = if alt { 0x1268 } else { 0x1188 } + level * 8;
        if o + 8 > h.len() { return Ok(None); }
        let p = Part { sector: h.u32(o)?, sectors: h.u32(o + 4)? };
        Ok((p.sectors > 0).then_some(p))
    }

    /// Movie row `row` (`FUN_002f6e10`: `0x14b550 + 16·row` = `{sector, bytes}`); `None` for an empty row.
    pub fn movie(&self, row: usize) -> Result<Option<Movie>> {
        let h = self.header(Global::Mpeg)?;
        let o = 0x10 + row * 16;
        if o + 8 > h.len() { return Ok(None); }
        let (sector, bytes) = (h.u32(o)?, h.u32(o + 4)?);
        Ok((bytes > 0).then_some(Movie { sector, bytes }))
    }
}

/// `FUN_002efe68`: the movie row of a movie id: the story movies below 0x20 are their row, ids above 0xb0 count from
/// 0x91 (0x20..=0xb0 are in-engine scenes).
pub fn movie_row(id: u32) -> Option<usize> {
    match id {
        0..0x20 => Some(id as usize),
        0xb1.. => Some((id - 0x91) as usize),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_ids() {
        assert_eq!(movie_row(0xb2), Some(33));
        assert_eq!(movie_row(0xb9), Some(40));
        assert_eq!(movie_row(0x20), None);
        assert_eq!(movie_row(0x15), Some(0x15));
    }

    #[test]
    fn walks_the_global_headers() {
        let mut hdr = Vec::new();
        for (i, size) in [0x328usize, 0x40, 0x1870, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10].into_iter().enumerate() {
            let mut h = vec![0u8; size];
            h[..4].copy_from_slice(&(size as u32).to_le_bytes());
            h[4..8].copy_from_slice(&(1000 + i as u32).to_le_bytes());
            hdr.extend(h);
        }
        // MISC part 4 and the GUI block.
        hdr[0x328 + 8 + 32..0x328 + 8 + 40].copy_from_slice(&[0x03, 0x05, 0, 0, 0x55, 0x04, 0, 0]);
        hdr[0x368 + 0x1350..0x368 + 0x1358].copy_from_slice(&[0x1f, 0x40, 0, 0, 0x40, 0, 0, 0]);
        // Movie row 33.
        hdr[0x10 + 33 * 16..0x18 + 33 * 16].copy_from_slice(&[1, 0, 0, 0, 2, 0, 0, 0]);
        let t = Toc::parse(&hdr).unwrap();
        assert_eq!(t.misc_part(MISC_FRONT_END).unwrap(), Part { sector: 1283, sectors: 1109 });
        assert_eq!(t.gui_block().unwrap(), Part { sector: 16415, sectors: 64 });
        assert_eq!(t.movie(33).unwrap(), Some(Movie { sector: 1, bytes: 2 }));
        assert_eq!(t.movie(32).unwrap(), None);
    }
}
