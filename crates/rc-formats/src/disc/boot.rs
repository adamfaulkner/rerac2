//! Reads from the boot ELF's loaded image (`SCUS_972.68`): the bytes at a virtual address of a `PT_LOAD`
//! segment's file data. The front end keeps its constant tables there: the font's glyph table (0x263b10) and the
//! menu definitions (the main menu: 0x261520).

use crate::buf::{invalid, Buf, Result};

/// The glyph table of the font in texture slot 1 (`FUN_003377b0`: the menus' text objects use 0x263b10).
pub const GLYPHS: u32 = 0x263b10;
/// The glyph table of the font in texture slot 2 (`FUN_0027fc28`: "Press START", the subtitles).
pub const GLYPHS_2: u32 = 0x263eb0;
/// The glyph table of the font in texture slot 3 (the in-game HUD's FX texture 3: the arena's counters, `0x2ee4f0`).
pub const GLYPHS_3: u32 = 0x264250;
/// The main menu's definition (`FUN_002d63b0` → `FUN_00342dc0(gui, 0x261520)`).
pub const MAIN_MENU: u32 = 0x261520;
/// The front end's Options page rows (`0x2d6508`).
pub const OPTIONS_MENU: u32 = 0x261570;

/// The exact North American 1.01 boot ELF supported by the extractor.
pub const US_101_ELF_SIZE: usize = 2_618_684;
pub const US_101_ELF_SHA1: &str = "bacda860cbd6723142e86db56f197e47e728970f";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootRevision { Us101, Us200 }

impl BootRevision {
    fn detect(elf: &[u8]) -> Self {
        if elf.len() == US_101_ELF_SIZE && crate::sha1::hex(&crate::sha1::sha1(elf)) == US_101_ELF_SHA1 {
            Self::Us101
        } else {
            Self::Us200
        }
    }

    pub fn glyph_tables(self) -> [u32; 3] {
        match self {
            Self::Us101 => [0x263b50, 0x263ef0, 0x264290],
            Self::Us200 => [GLYPHS, GLYPHS_2, GLYPHS_3],
        }
    }

    fn front_menu_tables(self) -> [u32; 2] {
        match self {
            Self::Us101 => [0x261540, 0x261590],
            Self::Us200 => [MAIN_MENU, OPTIONS_MENU],
        }
    }
}

pub struct BootElf<'a> {
    elf: &'a [u8],
    pub revision: BootRevision,
    /// `(vaddr, file offset, file size)` of each `PT_LOAD` segment.
    loads: Vec<(u32, usize, usize)>,
}

impl<'a> BootElf<'a> {
    pub fn parse(elf: &'a [u8]) -> Result<BootElf<'a>> {
        let b = Buf(elf);
        if b.u32(0)? != 0x464c_457f { return invalid("boot ELF: no ELF magic"); }
        let (phoff, phnum) = (b.u32(0x1c)? as usize, b.u16(0x2c)? as usize);
        let mut loads = Vec::new();
        for i in 0..phnum {
            let o = phoff + i * 32;
            if b.u32(o)? == 1 { loads.push((b.u32(o + 8)?, b.u32(o + 4)? as usize, b.u32(o + 16)? as usize)); }
        }
        Ok(BootElf { elf, loads, revision: BootRevision::detect(elf) })
    }

    /// `n` bytes at `vaddr` (they must lie in one segment's file data).
    pub(crate) fn read(&self, vaddr: u32, n: usize) -> Result<&'a [u8]> {
        for &(va, off, size) in &self.loads {
            if vaddr >= va && (vaddr - va) as usize + n <= size {
                let o = off + (vaddr - va) as usize;
                return Buf(self.elf).sub(o, n, "boot ELF read").map(|s| s.bytes());
            }
        }
        invalid(format!("boot ELF: {vaddr:#x}+{n:#x} is not in a loaded segment"))
    }

    /// A glyph table (`GLYPHS`, `GLYPHS_2`): 256 × `{u, v, y offset (signed), advance}` (`FUN_0027fcb0`). The tables
    /// lie 0x3a0 bytes apart, so the first one's characters past 0xe7 read the second's (no string uses them).
    pub fn glyphs(&self, table: u32) -> Result<[Glyph; 256]> {
        let t = self.read(table, 256 * 4)?;
        Ok(std::array::from_fn(|c| Glyph { u: t[c * 4], v: t[c * 4 + 1], y: t[c * 4 + 2] as i8, advance: t[c * 4 + 3] }))
    }

    /// Front-end rows normalized to the port's 2.00 text IDs and page addresses.
    pub fn front_menus(&self) -> Result<(Vec<MenuRow>, Vec<MenuRow>)> {
        let [main, options] = self.revision.front_menu_tables();
        let mut main = self.menu(main)?;
        let mut options = self.menu(options)?;
        if self.revision == BootRevision::Us101 {
            for row in main.iter_mut().chain(&mut options) {
                row.text -= 0x16a;
                row.target -= 0x20;
            }
        }
        Ok((main, options))
    }

    /// The boot's 20 front-end sound definitions (both NTSC revisions). Their indices already address bank 0.
    pub fn front_sound_defs(&self) -> Result<Vec<crate::sound_bank::SoundDef>> {
        let at = match self.revision {
            BootRevision::Us101 => 0x238c80,
            BootRevision::Us200 => 0x238c00,
        };
        Buf(self.read(at, 20 * 0x20)?).pod_slice(0, 20, "front-end sound definitions")
    }

    /// A menu definition: rows of 0x14 bytes `{f32 scale, text id, kind, target, 0}` up to the first row whose
    /// scale is not positive, at most 16 (`FUN_00348da0`).
    pub fn menu(&self, vaddr: u32) -> Result<Vec<MenuRow>> {
        let b = Buf(self.read(vaddr, 16 * 0x14)?);
        let mut rows = Vec::new();
        for i in 0..16 {
            let scale = b.f32(i * 0x14)?;
            if scale <= 0.0 { break; }
            rows.push(MenuRow { scale, text: b.u32(i * 0x14 + 4)?, kind: b.u32(i * 0x14 + 8)?, target: b.u32(i * 0x14 + 12)? });
        }
        Ok(rows)
    }
}

/// One character of the font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    /// Top-left texel of the 16×16 cell.
    pub u: u8,
    pub v: u8,
    /// Drawn this many pixels (× scale) lower.
    pub y: i8,
    /// Pixels (× scale) to the next character; 0 = not drawn.
    pub advance: u8,
}

/// A menu row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuRow {
    pub scale: f32,
    /// Text id ([`super::front_end::Strings`]).
    pub text: u32,
    pub kind: u32,
    /// What the row opens (a page or a menu definition; by kind).
    pub target: u32,
}
