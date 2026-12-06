//! The local map's exploration mask (Aranos v1.01 0x3080d0) and its on-card encodings.

use rc_formats::disc::level_map::{MapFile, MASK_BYTES, PIXELS, SIDE};

pub const SAVE_BYTES: usize = 0x800;
pub const LEVELS: usize = rc_formats::disc::save_game::LEVEL_SLOTS;
pub type SavedMask = Box<[u8; SAVE_BYTES]>;

pub struct Exploration {
    pub file: MapFile,
    mask: Box<[u8; MASK_BYTES]>,
    last_center: Option<[i32; 2]>,
}

impl Exploration {
    pub fn new(file: MapFile, saved: Option<&[u8; SAVE_BYTES]>) -> Self {
        let mask = saved.and_then(|s| unpack(s, file.runs())).unwrap_or_else(|| {
            let mut mask = Box::new([0; MASK_BYTES]);
            for (i, &zone) in file.zones.iter().enumerate() {
                if zone != 0 { mask[i / 8] |= 1 << (i % 8); }
            }
            mask
        });
        Self { file, mask, last_center: None }
    }

    pub fn mask(&self) -> &[u8; MASK_BYTES] { &self.mask }

    /// The level marks pixels in the player's current authored zone inside a 32-pixel circular brush.
    pub fn reveal(&mut self, [x, y]: [f32; 2]) -> bool {
        if !(-1.0..511.0).contains(&x) || !(-1.0..511.0).contains(&y) { return false; }
        let (x, y) = (x as i32 + 1, y as i32 + 1);
        if self.last_center.replace([x, y]) == Some([x, y]) { return false; }
        let zone = self.file.zones[y as usize * SIDE + x as usize];
        if zone == 0 { return false; }
        let mut changed = false;
        let (left, right) = ((x - 16).max(0), (x + 16).min(511));
        for py in (y - 16).max(0)..(y + 16).min(511) {
            let offset_y = 2 * (py - y) + 1;
            let base = py as usize * (SIDE / 8);
            for col in left / 8..=(right - 1) / 8 {
                let offset = base + col as usize;
                let mut fogged = self.mask[offset];
                while fogged != 0 {
                    let bit = fogged.trailing_zeros();
                    fogged &= fogged - 1;
                    let px = col * 8 + bit as i32;
                    if !(left..right).contains(&px) { continue; }
                    let offset_x = 2 * (px - x) + 1;
                    let i = offset * 8 + bit as usize;
                    if offset_x * offset_x + offset_y * offset_y <= 1024 && self.file.zones[i] == zone {
                        self.mask[offset] &= !(1 << bit);
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// Scripted arena and convoy reveals clear the entire authored rectangle.
    pub fn reveal_rectangle(&mut self, [x, y, width, height]: [usize; 4]) -> bool {
        let mut changed = false;
        for row in y..(y + height).min(SIDE) {
            for col in x..(x + width).min(SIDE) {
                let i = row * SIDE + col;
                let bit = 1 << (i % 8);
                changed |= self.mask[i / 8] & bit != 0;
                self.mask[i / 8] &= !bit;
            }
        }
        changed
    }

    pub fn pack(&self) -> SavedMask {
        pack_runs(&self.mask, self.file.runs()).unwrap_or_else(|| pack_coarse(&self.mask))
    }
}

/// The run table's {skip, count} pairs select map pixels in row-major order.
fn coded_pixels(runs: &[u8]) -> impl Iterator<Item = usize> + '_ {
    let mut pos = 0;
    runs.as_chunks::<2>().0.iter().flat_map(move |&[skip, count]| {
        let start = pos + usize::from(skip);
        pos = start + usize::from(count);
        start..pos.min(PIXELS)
    })
}

fn unpack(saved: &[u8; SAVE_BYTES], runs: &[u8]) -> Option<Box<[u8; MASK_BYTES]>> {
    let mut mask = Box::new([0; MASK_BYTES]);
    if saved[0] & 1 == 0 {
        for (i, byte) in saved.iter().copied().enumerate() {
            let x = 4 * (i % 16);
            let y = 4 * (i / 16);
            for line in 0..4 {
                for k in 0..4 {
                    let lo = if byte & (1 << (2 * k)) != 0 { 0x0f } else { 0 };
                    let hi = if byte & (2 << (2 * k)) != 0 { 0xf0 } else { 0 };
                    mask[(y + line) * (SIDE / 8) + x + k] = lo | hi;
                }
            }
        }
    } else {
        let mut lengths = saved[1..].iter().copied();
        let mut left = saved[0] >> 1;
        let mut fogged = true;
        for i in coded_pixels(runs) {
            while left == 0 {
                left = lengths.next()?;
                fogged = !fogged;
            }
            if fogged { mask[i / 8] |= 1 << (i % 8); }
            left -= 1;
        }
    }
    Some(mask)
}

fn pack_runs(mask: &[u8; MASK_BYTES], runs: &[u8]) -> Option<SavedMask> {
    let mut out = Box::new([0; SAVE_BYTES]);
    let (mut pos, mut count, mut limit, mut fogged) = (0, 0u8, 127, true);
    for i in coded_pixels(runs) {
        let bit = mask[i / 8] & (1 << (i % 8)) != 0;
        if bit != fogged || count == limit {
            *out.get_mut(pos)? = count;
            pos += if bit == fogged { 2 } else { 1 };
            count = 0;
            limit = 255;
            fogged = bit;
        }
        count += 1;
    }
    *out.get_mut(pos)? = count;
    out[0] = (out[0] << 1) | 1;
    Some(out)
}

fn pack_coarse(mask: &[u8; MASK_BYTES]) -> SavedMask {
    let mut out = Box::new([0; SAVE_BYTES]);
    for (i, byte) in out.iter_mut().enumerate() {
        let x = 4 * (i % 16);
        let y = 4 * (i / 16);
        for k in 0..8 {
            let mut count = 0;
            for line in 0..4 {
                let texels = mask[(y + line) * (SIDE / 8) + x + k / 2];
                count += ((texels >> (4 * (k % 2))) & 15).count_ones();
            }
            *byte |= u8::from(count >= 8) << k;
        }
    }
    out[0] &= !1;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_run_encoding_and_coarse_fallback() {
        let runs = [0, 255].repeat(10);
        let mut mask = [0xff; MASK_BYTES];
        let packed = pack_runs(&mask, &runs).unwrap();
        assert_eq!(&packed[..5], &[255, 0, 255, 0, 255]);
        let expanded = unpack(&packed, &runs).unwrap();
        assert_eq!(&expanded[..318], &[255; 318]);
        assert_eq!(expanded[318], 0x3f);
        mask.fill(0x55);
        assert!(pack_runs(&mask, &runs).is_none());
        let coarse = pack_coarse(&mask);
        assert_eq!(coarse[0], 0xfe);
        assert_eq!(&coarse[1..], &[255; SAVE_BYTES - 1]);
        let expanded = unpack(&coarse, &runs).unwrap();
        assert_eq!(&expanded[..2], &[0xf0, 255]);
    }
}
