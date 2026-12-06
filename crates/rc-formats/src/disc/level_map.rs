//! The local map at the start of each HUD.WAD planet lump. The same lump ends with the globe PIFs.

use crate::buf::{invalid, Buf, Result};
use crate::disc::boot::BootRevision;
use crate::font::{parse_overlay_sections, read_overlay};
use crate::texture::{clut_index, Texture};

pub const SIDE: usize = 512;
pub const PIXELS: usize = SIDE * SIDE;
pub const MASK_BYTES: usize = PIXELS / 8;
pub const PLACEMENT_LEVELS: usize = 21;
const TILE_SIDE: usize = 32;
const TILES: usize = (SIDE / TILE_SIDE) * (SIDE / TILE_SIDE);

/// The authored pair of world points and corresponding map pixels. The last planet has a pair per side.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    origin: [f32; 2],
    scale: [f32; 2],
}

impl Placement {
    pub fn pixel(self, point: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| self.origin[i] + self.scale[i] * point[i])
    }

    /// Projects a world direction into the map's orientation, including any reversed axes.
    pub fn direction(self, direction: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| self.scale[i] * direction[i])
    }
}

/// The world-to-map tables read by the level-entry routine (Aranos v1.01 0x305978).
pub fn placements(aranos: &[u8], revision: BootRevision) -> Result<[[Placement; 2]; PLACEMENT_LEVELS]> {
    let sections = parse_overlay_sections(aranos)?;
    let table = match revision {
        BootRevision::Us101 => 0x27e670,
        BootRevision::Us200 => 0x27e5f0,
    };
    let read = |address| -> Result<Placement> {
        let Some(bytes) = read_overlay(&sections, address, 32) else {
            return invalid("missing local map placement");
        };
        let mut p = [0.0; 8];
        for (i, bytes) in bytes.as_chunks::<4>().0.iter().enumerate() {
            p[i] = f32::from_le_bytes(*bytes);
        }
        let scale = std::array::from_fn(|i| (p[4 + i] - p[6 + i]) / (p[i] - p[2 + i]));
        let origin = std::array::from_fn(|i| p[4 + i] - scale[i] * p[i]);
        if !origin.iter().chain(&scale).all(|x| x.is_finite()) || scale.contains(&0.0) {
            return invalid("invalid local map placement");
        }
        Ok(Placement { origin, scale })
    };
    let mut placements = [[read(table)?; 2]; PLACEMENT_LEVELS];
    for (level, pair) in placements[..20].iter_mut().enumerate().skip(1) {
        *pair = [read(table + 32 * level as u32)?; 2];
    }
    placements[20] = [read(0x1a9710)?, read(0x1a9730)?];
    Ok(placements)
}

#[derive(Debug)]
pub struct MapFile {
    bytes: Vec<u8>,
    offsets: [usize; 8],
    /// The authored exploration zone at each of the map's pixels.
    pub zones: Box<[u8]>,
}

impl MapFile {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let bytes = if crate::wad::is_wad(raw) { crate::wad::decompress(raw)? } else { raw.to_vec() };
        let b = Buf(&bytes);
        let mut offsets = [0; 8];
        for (i, offset) in offsets.iter_mut().enumerate() {
            *offset = b.u32(i * 4)? as usize;
        }
        let [tiles, runs, fogged, revealed, globe, _, _, end] = offsets;
        if tiles < 32 || end > bytes.len() || offsets.windows(2).any(|pair| pair[0] > pair[1])
            || runs - tiles < 8 + TILES * 2 || revealed - fogged < PIXELS
            || globe - revealed < PIXELS || end - globe < 0x420
            || b.u32(tiles)? as usize != TILES || b.u32(tiles + 4)? as usize != TILE_SIDE
        {
            return invalid("invalid local map section layout");
        }
        let tile_bytes = &bytes[tiles + 8..runs];
        let tile = Buf(tile_bytes);
        let mut zones = vec![0; PIXELS];
        let mut start = TILES * 2;
        for i in 0..TILES {
            let end = tile.u16(i * 2)? as usize;
            if end < start || end > tile_bytes.len() {
                return invalid("invalid local map zone tile offset");
            }
            let data = &tile_bytes[start..end];
            let nibble = |i: usize| (data[i / 2] >> (4 * (i % 2))) & 15;
            let (x, y) = ((i % 16) * TILE_SIDE, (i / 16) * TILE_SIDE);
            let mut pixel = 0;
            // Each run holds a 4-bit zone and an 8-bit length, low nibble first. A length of zero means 256.
            for n in (0..(data.len() * 2 / 3) * 3).step_by(3) {
                let zone = nibble(n);
                let length = usize::from(nibble(n + 1) | (nibble(n + 2) << 4));
                let length = if length == 0 { 256 } else { length };
                if pixel + length > TILE_SIDE * TILE_SIDE {
                    return invalid("local map zone tile exceeds its dimensions");
                }
                for p in pixel..pixel + length {
                    zones[(y + p / TILE_SIDE) * SIDE + x + p % TILE_SIDE] = zone;
                }
                pixel += length;
            }
            if pixel != TILE_SIDE * TILE_SIDE {
                return invalid("incomplete local map zone tile");
            }
            start = end;
        }
        Ok(Self { bytes, offsets, zones: zones.into_boxed_slice() })
    }

    pub fn runs(&self) -> &[u8] {
        &self.bytes[self.offsets[1]..self.offsets[2]]
    }

    /// Composes the two authored images. The renderer uses the grid HUD frame's palette when present.
    pub fn picture(&self, mask: &[u8; MASK_BYTES], palette: Option<&[u8; 1024]>) -> Texture {
        let palette = palette.unwrap_or_else(|| self.bytes[self.offsets[4] + 0x20..self.offsets[4] + 0x420].try_into().unwrap());
        let fogged = &self.bytes[self.offsets[2]..][..PIXELS];
        let revealed = &self.bytes[self.offsets[3]..][..PIXELS];
        let mut rgba = Vec::with_capacity(PIXELS * 4);
        for pixel in 0..PIXELS {
            let index = if mask[pixel / 8] & (1 << (pixel % 8)) != 0 { fogged[pixel] } else { revealed[pixel] };
            let offset = clut_index(u32::from(index)) as usize * 4;
            rgba.extend_from_slice(&palette[offset..offset + 4]);
        }
        Texture { width: SIDE as u32, height: SIDE as u32, rgba }
    }
}
