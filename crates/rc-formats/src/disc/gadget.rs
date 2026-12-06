//! `G/GADGET.WAD`: the hand gadgets and weapons (the Lancer, class 0x5d2, …), streamed one at a time by L00 `0x306018`
//! into one of three 0xc800-byte slots. `RC2.HDR`'s gadget header: `s32 size`, a word, then 0x30 entries of `{o_class,
//! part A sector, part A sectors, part B sector, part B sectors}` (sectors from the file's start; `0x150080`).
//!
//! * **Part A** (`0x305d50`): `{class offset, class size, texture offset, texture size}` (byte offsets in the file),
//!   each a WAD stream: the moby class blob (Going Commando's format) and its texture list (as the armours',
//!   [`crate::disc::armor::read_textures`]; size 0: none).
//! * **Part B** (`0x305810`): the gadget's sound bank (an `SBlk` after a small header).

use super::toc::{Global, Toc};
use crate::buf::{invalid, Buf, Result};
use crate::texture::Texture;
use std::ops::Range;

/// One entry of the gadget header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GadgetEntry {
    pub o_class: i32,
    pub(crate) a: (usize, usize),
    pub(crate) b: (usize, usize),
}

/// The gadget header's entries (class 0: unused).
pub fn gadgets(toc: &Toc) -> Result<Vec<GadgetEntry>> {
    let h = toc.header(Global::Gadget)?;
    let n = (h.len().saturating_sub(8)) / 0x14;
    (0..n)
        .map(|i| {
            let o = 8 + 0x14 * i;
            let w = |k: usize| -> Result<usize> { Ok(h.u32(o + 4 * k)? as usize) };
            Ok(GadgetEntry { o_class: h.i32(o)?, a: (w(1)?, w(2)?), b: (w(3)?, w(4)?) })
        })
        .collect()
}

/// A gadget's class blob and textures (part A).
pub struct Gadget {
    pub class: Vec<u8>,
    pub textures: Vec<Texture>,
}

/// Part B of `e` from `GADGET.WAD`'s bytes: the gadget's sound bank (`0x306018` loads it as bank 4), None without one.
pub fn sound_bank(wad: &[u8], e: &GadgetEntry) -> Result<Option<crate::sound_bank::Bank>> {
    if e.b.1 == 0 { return Ok(None); }
    let f = Buf(wad);
    let b = f.sub(e.b.0 * 2048, e.b.1 * 2048, "gadget sound bank")?;
    crate::sound_bank::parse_bank(b.bytes()).map(Some)
}

fn parts(wad: &[u8], e: &GadgetEntry) -> Result<(Range<usize>, Range<usize>)> {
    let at = e.a.0 * 2048;
    let w = |k: usize| -> Result<usize> { Ok(Buf(wad).u32(at + 4 * k)? as usize) };
    let (co, cs, to, ts) = (w(0)?, w(1)?, w(2)?, w(3)?);
    if cs == 0 { return invalid(format!("gadget {:#x}: no class", e.o_class)); }
    Ok((co..co + cs, to..to + ts))
}

/// The class blob in part A, for callers that only need collision, joints or sound definitions.
pub fn read_class(wad: &[u8], e: &GadgetEntry) -> Result<Vec<u8>> {
    let (class, _) = parts(wad, e)?;
    crate::wad::decompress(Buf(wad).sub(class.start, class.len(), "gadget class")?.bytes())
}

/// Part A of `e` from `GADGET.WAD`'s bytes.
pub fn read(wad: &[u8], e: &GadgetEntry) -> Result<Gadget> {
    let f = Buf(wad);
    let (mesh, tex) = parts(wad, e)?;
    let class = crate::wad::decompress(f.sub(mesh.start, mesh.len(), "gadget class")?.bytes())?;
    let textures = if tex.is_empty() { Vec::new() } else { super::armor::read_textures(&crate::wad::decompress(f.sub(tex.start, tex.len(), "gadget textures")?.bytes())?)? };
    Ok(Gadget { class, textures })
}
