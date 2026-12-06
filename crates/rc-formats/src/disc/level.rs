//! A Going Commando level file, `G/LEVELn.WAD`: the 0x60-byte level header, then its parts by sector. The data part
//! starts with its own table of `{offset, size}` byte ranges (0x80 bytes), the lumps the level overlay and
//! `LoadLevelCoreData` read. The lumps that R&C1 kept as separate files (`levels/NN/core_index.bin`, `gs_ram.bin`,
//! `core_data.bin`, `gameplay_ntsc.bin`, …) are slices of this one file, and where their layout matches R&C1's the
//! shared readers take them as they are (docs/plan/bringup.md §6).

use crate::buf::{invalid, Buf, Result};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

/// The level header's parts (`{s32 sector, s32 sectors}` from +0x10, sectors from the file's start). A level in
/// chunks (Oozla) has each chunk's data at +0x30 + 8k (`0x150808`, the chunk switch `0x2f9bd8`) and its sound bank at
/// +0x48 + 8k (`0x150820`): chunk k's bank is bank handle k + 1 (`0x32e4a0` / `0x323ca0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Data = 0, CoreBank = 1, Gameplay = 2, Occlusion = 3, Chunk0 = 4, Chunk1 = 5, Chunk2 = 6, ChunkBank0 = 7, ChunkBank1 = 8, ChunkBank2 = 9 }

/// The flight's arrival pictures of a planet ([`LevelWad::planet_pictures`]): the planet seen from space (the quad
/// the ship flies toward) and its name as a picture per language (English first).
#[derive(Clone, Debug)]
pub struct PlanetPictures {
    pub picture: Option<crate::texture::Texture>,
    pub captions: Vec<crate::texture::Texture>,
}

/// The data part's lumps, in its table's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lump {
    Overlay = 0,
    CoreIndex = 1,
    GsRam = 2,
    /// 0xfdc bytes on level 0; not mapped yet.
    Lump3 = 3,
    HudHeader = 4,
    HudBank0 = 5,
    HudBank1 = 6,
    HudBank2 = 7,
    HudBank3 = 8,
    /// WAD-compressed (the core index's `assets_compressed_size`).
    CoreData = 9,
    Transition = 10,
}

/// A level chunk's world ([`LevelWad::chunk`]): its tfrags and its collision.
pub struct Chunk {
    pub tfrags: Vec<crate::tfrag::Tfrag>,
    pub collision: crate::collision::Collision,
}

pub struct LevelWad<'a> {
    file: &'a [u8],
    /// The level number the header carries (+8).
    pub id: i32,
    data: Range<usize>,
}

fn data_part(header: &[u8], file_len: usize) -> Result<Range<usize>> {
    let size = Buf(header).u32(0)?;
    if size != 0x60 { return invalid(format!("level WAD header size {size:#x}, 0x60 expected")); }
    part_range(header, file_len, Part::Data)?.ok_or_else(|| crate::buf::FormatError::Invalid("level WAD without a data part".into()))
}

fn part_range(header: &[u8], file_len: usize, p: Part) -> Result<Option<Range<usize>>> {
    let b = Buf(header);
    let o = 0x10 + 8 * p as usize;
    let (sector, sectors) = (u64::from(b.u32(o)?), u64::from(b.u32(o + 4)?));
    if sectors == 0 { return Ok(None); }
    let start = sector * 2048;
    if start >= file_len as u64 { return invalid(format!("level WAD part {p:?} starts past the file")); }
    Ok(Some(start as usize..((sector + sectors) * 2048).min(file_len as u64) as usize))
}

fn lump_range(table: &[u8], data_len: usize, l: Lump) -> Result<Option<Range<usize>>> {
    let b = Buf(table);
    let o = 8 * l as usize;
    let (off, size) = (b.i32(o)?, b.i32(o + 4)?);
    if off < 0 || size <= 0 { return Ok(None); }
    let range = off as usize..off as usize + size as usize;
    if range.end > data_len { return invalid(format!("level lump {l:?} runs past the data part")); }
    Ok(Some(range))
}

/// Read individual data lumps without pulling the world and other unrelated parts into memory.
pub struct LevelWadReader {
    file: File,
    data: Range<usize>,
    table: Vec<u8>,
}

impl LevelWadReader {
    pub fn new(mut file: File) -> io::Result<Self> {
        let file_len = usize::try_from(file.metadata()?.len()).map_err(io::Error::other)?;
        let mut header = [0; 0x60];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut header)?;
        let data = data_part(&header, file_len).map_err(io::Error::other)?;
        let mut table = vec![0; data.len().min(0x80)];
        file.seek(SeekFrom::Start(data.start as u64))?;
        file.read_exact(&mut table)?;
        Ok(Self { file, data, table })
    }

    pub fn lump(&mut self, l: Lump) -> io::Result<Option<Vec<u8>>> {
        let Some(range) = lump_range(&self.table, self.data.len(), l).map_err(io::Error::other)? else { return Ok(None) };
        self.file.seek(SeekFrom::Start((self.data.start + range.start) as u64))?;
        let mut bytes = vec![0; range.len()];
        self.file.read_exact(&mut bytes)?;
        Ok(Some(bytes))
    }

    /// Decode the arrival pictures without reading the rest of the level.
    pub fn planet_pictures(&mut self) -> io::Result<Option<PlanetPictures>> {
        let Some(lump) = self.lump(Lump::Transition)? else { return Ok(None) };
        decode_planet_pictures(&lump).map(Some).map_err(io::Error::other)
    }
}

impl<'a> LevelWad<'a> {
    pub fn parse(file: &'a [u8]) -> Result<LevelWad<'a>> {
        let data = data_part(file, file.len())?;
        Ok(LevelWad { file, id: Buf(file).i32(8)?, data })
    }

    /// A part's byte range in the file (sector sized), `None` when empty.
    pub(crate) fn part(&self, p: Part) -> Result<Option<Range<usize>>> {
        part_range(self.file, self.file.len(), p)
    }

    pub fn part_bytes(&self, p: Part) -> Result<Option<&'a [u8]>> { Ok(self.part(p)?.map(|r| &self.file[r])) }

    /// Chunk `k`'s world (the chunk switch, L01 `0x2f9bd8` / L02 `0x3082e0`): its part (`+0x30 + 8k`) starts with the
    /// offsets of two WAD-compressed blocks, the tfrags and the collision, which the switch decompresses over the
    /// level's (`0x313878`) and sets up (`0x304df8`, `0x3050e0`). `None` for a chunk the level does not have.
    pub fn chunk(&self, k: usize) -> Result<Option<Chunk>> {
        let p = match k { 0 => Part::Chunk0, 1 => Part::Chunk1, 2 => Part::Chunk2, _ => return Ok(None) };
        let Some(bytes) = self.part_bytes(p)? else { return Ok(None) };
        let b = Buf(bytes);
        let (t, c) = (b.u32(0)? as usize, b.u32(4)? as usize);
        let blob = |o: usize| -> Result<Vec<u8>> {
            let Some(src) = bytes.get(o..) else { return invalid(format!("chunk {k}: block at {o:#x} past its part")) };
            crate::wad::decompress(src)
        };
        let tfrags = crate::tfrag::parse_tfrags(&blob(t)?)?;
        let collision = crate::collision::parse_collision_block(&blob(c)?)?;
        Ok(Some(Chunk { tfrags, collision }))
    }

    /// The planet's arrival pictures (the flight's variant 4, `0x363360` / `0x3630a8`): the loader `0x304420` reads
    /// the destination's data part (the boot's `0x294310`: the level header's `+0x10` / `+0x14` plus the file's disc
    /// sector, into `0x1a7288`), and `0x3630a8` takes the lump at its table's `+0x50` — lump 10, [`Lump::Transition`],
    /// WAD-compressed — whose words `+4` and `+8 + 4·(language − 1)` are the offsets of the planet's picture and of
    /// its caption (PIFs, `0x2fe120`'s TEX0). `None` without the lump.
    pub fn planet_pictures(&self) -> Result<Option<PlanetPictures>> {
        let Some(lump) = self.lump(Lump::Transition)? else { return Ok(None) };
        decode_planet_pictures(lump).map(Some)
    }

    /// A lump of the data part (exact size), `None` when empty.
    pub fn lump(&self, l: Lump) -> Result<Option<&'a [u8]>> {
        let data = &self.file[self.data.clone()];
        Ok(lump_range(data, data.len(), l)?.map(|range| &data[range]))
    }
}

fn decode_planet_pictures(lump: &[u8]) -> Result<PlanetPictures> {
    let block = crate::wad::decompress(lump)?;
    let w = |o: usize| Buf(&block).i32(o);
    let pif = |o: i32| -> Result<Option<crate::texture::Texture>> {
        if o <= 0 || block.len() <= o as usize { return Ok(None); }
        Ok(Some(crate::pif::Pif::parse_at(&block, o as usize)?.decode()?))
    };
    let picture = pif(w(4)?)?;
    let mut captions = Vec::new();
    for k in 0..6 {
        match pif(w(8 + 4 * k)?)? {
            Some(t) => captions.push(t),
            None => break,
        }
    }
    Ok(PlanetPictures { picture, captions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_lump_reads_match_the_full_wad() {
        let root = crate::test_data::root();
        for index in [0, 2, 7] {
            let path = root.join(format!("G/LEVEL{index}.WAD"));
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let wad = LevelWad::parse(&bytes).unwrap();
            let mut reader = LevelWadReader::new(File::open(&path).unwrap()).unwrap();
            for lump in [Lump::Overlay, Lump::CoreIndex, Lump::CoreData, Lump::Lump3, Lump::HudHeader,
                Lump::HudBank0, Lump::HudBank1, Lump::HudBank2, Lump::HudBank3, Lump::Transition] {
                assert_eq!(reader.lump(lump).unwrap().as_deref(), wad.lump(lump).unwrap(), "level {index}, {lump:?}");
            }
        }
    }

    #[test]
    fn planet_pictures_of_a_level_decode() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extracted");
        let Ok(file) = std::fs::read(root.join("G/LEVEL3.WAD")) else { return };
        let w = LevelWad::parse(&file).unwrap();
        let p = w.planet_pictures().unwrap().expect("part 1");
        let pic = p.picture.expect("a planet picture");
        println!("planet picture {}x{}, {} captions: {:?}", pic.width, pic.height, p.captions.len(), p.captions.iter().map(|c| (c.width, c.height)).collect::<Vec<_>>());
        // A look at the data: the decoded pictures as raw RGBA (passing tests' output is captured).
        let dir = std::path::Path::new("/private/tmp/claude-501/-Users-aslanhud-Repos-randcre/780d5ae9-5d6d-4c3e-9999-b946bde12c64/scratchpad");
        let _ = std::fs::write(dir.join(format!("planet3_{}x{}.rgba", pic.width, pic.height)), &pic.rgba);
        if let Some(c) = p.captions.first() { let _ = std::fs::write(dir.join(format!("caption3_{}x{}.rgba", c.width, c.height)), &c.rgba); }
        assert!(!p.captions.is_empty());
    }
}
