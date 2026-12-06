//! Array textures for grouping the first port's static world materials.
//! The handheld uses 64-pixel prop layers and retains the source mip chain's
//! level selection, GS alpha range and per-triangle wrap state.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use rc_formats::texture::Texture;
use std::collections::{BTreeMap, HashMap};

const SIDE: u32 = 64;
const LEVELS: u32 = SIDE.ilog2() + 1;

pub struct Entry {
    pub metadata: u32,
    pub alpha: crate::gs_state::AlphaRange,
}

pub struct WorldAtlas {
    pub image: Handle<Image>,
    pub entries: BTreeMap<usize, Entry>,
}

pub fn build(mips: &HashMap<usize, Vec<Texture>>, images: &mut Assets<Image>) -> Option<WorldAtlas> {
    let chains: BTreeMap<_, _> = mips.iter().collect();
    if chains.is_empty() || chains.len() > 256 { return None; }
    let layers = crate::render_compat::array_texture_layers(chains.len() as u32);
    let layer_bytes = (0..LEVELS).map(|mip| (SIDE >> mip).pow(2) as usize * 4).sum::<usize>();
    let mut entries = BTreeMap::new();
    let mut bytes = Vec::with_capacity(layers as usize * layer_bytes);
    for (&id, chain) in chains {
        let original = chain.first()?;
        let bias = SIDE.ilog2() as i32 - original.width.max(original.height).checked_ilog2()? as i32;
        if !(-8..=7).contains(&bias) { return None; }
        let maximum = (chain.len() as i32 - 1 + bias).clamp(0, LEVELS as i32 - 1) as u32;
        let alpha = crate::gs_state::AlphaRange::of(chain.iter().flat_map(|m|
            m.rgba.iter().skip(3).step_by(4).copied()).map(gs_alpha));
        let layer = entries.len() as u32;
        entries.insert(id, Entry { metadata: (1 << 31) | layer | ((bias + 8) as u32) << 10 | maximum << 14, alpha });
        for mip in 0..LEVELS {
            let source = &chain[((mip as i32 - bias).max(0) as usize).min(chain.len() - 1)];
            resize(source, SIDE >> mip, &mut bytes);
        }
    }
    bytes.resize(layers as usize * layer_bytes, 0);
    let mut image = Image::new_uninit(
        Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: layers },
        TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = LEVELS;
    image.data_order = wgpu::util::TextureDataOrder::LayerMajor;
    image.data = Some(bytes);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest, ..default()
    });
    array_view(&mut image);
    println!("tie texture array: {} source textures, {layers} layers, {SIDE}px", entries.len());
    Some(WorldAtlas { image: images.add(image), entries })
}

/// Also uses an array view for missing textures or levels over the layer limit.
pub fn array_view(image: &mut Image) {
    if image.texture_descriptor.size.depth_or_array_layers == 1 {
        image.texture_descriptor.size.depth_or_array_layers = 2;
        if let Some(data) = &mut image.data { data.resize(data.len() * 2, 0); }
    }
    image.data_order = wgpu::util::TextureDataOrder::LayerMajor;
    image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
}

fn gs_alpha(alpha: u8) -> u8 { if alpha == 255 { 128 } else { alpha / 2 } }

fn resize(source: &Texture, side: u32, destination: &mut Vec<u8>) {
    for y in 0..side {
        let y0 = y * source.height / side;
        let y1 = ((y + 1) * source.height / side).max(y0 + 1);
        for x in 0..side {
            let x0 = x * source.width / side;
            let x1 = ((x + 1) * source.width / side).max(x0 + 1);
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = ((sy * source.width + sx) * 4) as usize;
                    for (lane, total) in sum.iter_mut().enumerate() {
                        let value = source.rgba[at + lane];
                        *total += u32::from(if lane == 3 { gs_alpha(value) } else { value });
                    }
                }
            }
            let count = (y1 - y0) * (x1 - x0);
            destination.extend(sum.map(|value| ((value + count / 2) / count) as u8));
        }
    }
}
