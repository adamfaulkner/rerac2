//! Keep the game's shader-buffer bytes and use integer textures when GL has
//! too few vertex storage blocks. The storage path delegates to Bevy.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::{lifetimeless::SRes, SystemParamItem};
use bevy::prelude::*;
use bevy::render::render_asset::{AssetExtractionError, PrepareAssetError, RenderAsset, RenderAssetPlugin, RenderAssets};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer as BevyShaderBuffer};
use std::ops::Range;
use std::sync::{Arc, Weak};

/// Immutable texture bytes and the intervals changed since the previous upload.
#[derive(Clone, Debug)]
struct StreamFrame {
    bytes: Arc<[u8]>,
    previous: Option<Weak<[u8]>>,
    changed: Vec<Range<usize>>,
}

#[derive(Asset, TypePath, Debug, Clone, Deref, DerefMut)]
pub struct ShaderBuffer {
    #[deref]
    inner: BevyShaderBuffer,
    uniform: bool,
    sparse: bool,
    stream: Option<StreamFrame>,
    texture_capacity: Option<usize>,
}

impl ShaderBuffer {
    pub fn new(data: &[u8], usage: RenderAssetUsages) -> Self {
        Self { inner: BevyShaderBuffer::new(data, usage), uniform: false, sparse: false, stream: None, texture_capacity: None }
    }

    pub fn palette(data: &[u8]) -> Self {
        let mut buffer = Self::new(data, RenderAssetUsages::default());
        buffer.sparse = cfg!(feature = "rg40xxh") && std::env::var("RC_SPARSE_PALETTES").as_deref() != Ok("0");
        buffer
    }

    pub fn streamed_palette(data: &[u8]) -> Self {
        if !cfg!(feature = "rg40xxh") || !crate::render_compat::uses_data_textures()
            || std::env::var("RC_STREAMED_PALETTE").as_deref() == Ok("0")
        {
            return Self::palette(data);
        }
        Self::palette(data).stream_updates()
    }

    pub fn streamed_records(data: &[u8]) -> Self {
        let buffer = Self::dynamic(data);
        if buffer.sparse && crate::render_compat::uses_data_textures()
            && std::env::var("RC_STREAMED_RECORDS").as_deref() != Ok("0")
        {
            buffer.stream_updates()
        } else {
            buffer
        }
    }

    fn stream_updates(mut self) -> Self {
        let bytes = self.inner.data.take().expect("new shader buffer has data").into();
        self.stream = Some(StreamFrame { bytes, previous: None, changed: Vec::new() });
        self
    }

    pub fn streams_updates(&self) -> bool { self.stream.is_some() }

    pub fn write_ranges(&mut self, bytes: &[u8], changed: &[Range<usize>]) {
        let stream = self.stream.as_mut().expect("shader buffer tracks changed ranges");
        stream.previous = Some(Arc::downgrade(&stream.bytes));
        stream.bytes = Arc::from(bytes);
        stream.changed.clear();
        stream.changed.extend_from_slice(changed);
    }

    /// A fixed GLES texture whose uploaded bytes are its live prefix.
    pub fn bounded_texture(data: &[u8], capacity: usize) -> Self {
        assert!(crate::render_compat::uses_data_textures() && data.len() <= capacity);
        let mut buffer = Self::new(data, RenderAssetUsages::default());
        buffer.texture_capacity = Some(capacity);
        buffer
    }

    pub fn dynamic(data: &[u8]) -> Self {
        let mut buffer = Self::new(data, RenderAssetUsages::default());
        buffer.sparse = cfg!(feature = "rg40xxh") && std::env::var("RC_SPARSE_RECORDS").as_deref() == Ok("1");
        buffer
    }

    /// The shared fog data fits in a uniform block on the integer-texture path.
    pub fn uniform(data: &[u8], usage: RenderAssetUsages) -> Self {
        Self { inner: BevyShaderBuffer::new(data, usage), uniform: true, sparse: false, stream: None, texture_capacity: None }
    }
}

pub struct VertexDataPlugin;

impl Plugin for VertexDataPlugin {
    fn build(&self, app: &mut App) {
        let shader = app.world().resource::<AssetServer>().load("shaders/vertex_data.wgsl");
        app.init_asset::<ShaderBuffer>()
            .insert_resource(ReaderShader(shader))
            .add_plugins(RenderAssetPlugin::<GpuVertexData>::default());
    }
}

#[derive(Resource)]
struct ReaderShader(#[allow(dead_code)] Handle<bevy::shader::Shader>);

pub enum GpuVertexData {
    Buffer(GpuShaderBuffer),
    Texture { texture: Texture, view: TextureView, extent: Extent3d, snapshot: Option<TextureBytes> },
}

pub enum TextureBytes {
    Owned(Vec<u8>),
    Shared(Arc<[u8]>),
}

impl TextureBytes {
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Shared(bytes) => bytes,
        }
    }
}

impl GpuVertexData {
    fn buffer(&self) -> Option<&GpuShaderBuffer> {
        match self {
            Self::Buffer(buffer) => Some(buffer),
            Self::Texture { .. } => None,
        }
    }
}

impl RenderAsset for GpuVertexData {
    type SourceAsset = ShaderBuffer;
    type Param = (SRes<RenderDevice>, SRes<RenderQueue>);

    fn asset_usage(source: &ShaderBuffer) -> RenderAssetUsages {
        source.asset_usage
    }

    fn take_gpu_data(source: &mut ShaderBuffer, previous: Option<&Self>) -> Result<ShaderBuffer, AssetExtractionError> {
        let previous_buffer = previous.and_then(Self::buffer);
        let inner = if !crate::render_compat::uses_data_textures() || source.uniform {
            GpuShaderBuffer::take_gpu_data(&mut source.inner, previous_buffer)?
        } else {
            let data = source.data.take();
            if source.stream.is_none() && data.is_none() && previous.is_some() {
                return Err(AssetExtractionError::AlreadyExtracted);
            }
            BevyShaderBuffer { data, ..source.inner.clone() }
        };
        Ok(ShaderBuffer {
            inner, uniform: source.uniform, sparse: source.sparse, stream: source.stream.clone(),
            texture_capacity: source.texture_capacity,
        })
    }

    fn prepare_asset(
        mut source: ShaderBuffer,
        id: AssetId<ShaderBuffer>,
        params: &mut SystemParamItem<Self::Param>,
        previous: Option<&Self>,
    ) -> Result<Self, PrepareAssetError<ShaderBuffer>> {
        let _timing = crate::benchmark::scope(crate::benchmark::Phase::VertexDataUpload);
        if crate::render_compat::uses_data_textures() && !source.uniform {
            let (device, queue) = &mut *params;
            let stream = source.stream.take();
            let bytes = match &stream {
                Some(stream) => TextureBytes::Shared(stream.bytes.clone()),
                None => TextureBytes::Owned(source.data.take().expect("vertex data assets are backed by CPU bytes")),
            };
            let data = bytes.as_bytes();
            let limit = device.limits().max_texture_dimension_2d;
            let extent = if let Some(capacity) = source.texture_capacity {
                assert!(data.len() <= capacity);
                bounded_extent(capacity, limit)
            } else {
                texture_extent(data.len(), limit)
            };
            let (texture, view, snapshot) = match previous {
                Some(Self::Texture { texture, view, extent: old, snapshot }) if *old == extent =>
                    (texture.clone(), view.clone(), snapshot.as_ref()),
                _ => {
                    let texture = device.create_texture(&TextureDescriptor {
                        label: Some("ReRAC2 vertex data"),
                        size: extent,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba32Uint,
                        usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    });
                    let view = texture.create_view(&TextureViewDescriptor::default());
                    (texture, view, None)
                }
            };
            let sparse = source.sparse && data.len() <= 4 * 1024 * 1024;
            let regions = if sparse {
                snapshot.and_then(|old| {
                    match (stream.as_ref(), old) {
                        (Some(stream), TextureBytes::Shared(old))
                            if old.len() == data.len() && stream.previous.as_ref().is_some_and(|base| base.ptr_eq(&Arc::downgrade(old))) =>
                        {
                            stream_rows(&stream.changed, data.len(), extent)
                        }
                        _ => changed_rows(old.as_bytes(), data, extent.width),
                    }
                })
            } else { None };
            if let Some(regions) = regions {
                for region in regions {
                    let physical = (region.start / 16 + 1) as u32;
                    let width = (region.len() / 16) as u32;
                    let complete = data.len() / 4 * 4;
                    let tail;
                    let bytes = if region.end <= complete {
                        &data[region]
                    } else {
                        let mut padded = data[region.start..complete].to_vec();
                        padded.resize(region.len(), 0);
                        tail = padded;
                        &tail
                    };
                    queue.write_texture(
                        TexelCopyTextureInfo { texture: &texture, mip_level: 0, aspect: TextureAspect::All,
                            origin: Origin3d { x: physical % extent.width, y: physical / extent.width, z: 0 } },
                        bytes,
                        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 16), rows_per_image: Some(1) },
                        Extent3d { width, height: 1, depth_or_array_layers: 1 },
                    );
                }
            } else {
                let upload_extent = if source.texture_capacity.is_some() {
                    Extent3d { height: (data.len() as u32 + 16).div_ceil(extent.width * 16), ..extent }
                } else { extent };
                let bytes = pack(data, upload_extent);
                queue.write_texture(
                    texture.as_image_copy(),
                    &bytes,
                    TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(upload_extent.width * 16), rows_per_image: Some(upload_extent.height) },
                    upload_extent,
                );
            }
            return Ok(Self::Texture { texture, view, extent, snapshot: sparse.then_some(bytes) });
        }

        if crate::render_compat::uses_data_textures() && source.uniform {
            source.buffer_description.usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;
        }
        let previous = previous.and_then(Self::buffer);
        GpuShaderBuffer::prepare_asset(source.inner, id.untyped().typed_unchecked(), params, previous)
            .map(Self::Buffer)
            .map_err(|err| match err {
                PrepareAssetError::RetryNextUpdate(inner) => PrepareAssetError::RetryNextUpdate(ShaderBuffer {
                    inner, uniform: source.uniform, sparse: source.sparse,
                    stream: source.stream, texture_capacity: source.texture_capacity,
                }),
                PrepareAssetError::AsBindGroupError(err) => PrepareAssetError::AsBindGroupError(err),
            })
    }
}

/// Texture pixel zero contains the source byte length. The rest holds its
/// words in row order, with power-of-two row width and zero-padded tail.
fn texture_extent(bytes: usize, limit: u32) -> Extent3d {
    let len = u32::try_from(bytes).expect("vertex data fits the shader address space");
    assert!(limit.is_power_of_two() || limit >= 2048);
    let pixels = len.div_ceil(16) + 1;
    let width = pixels.min(limit.min(2048)).next_power_of_two();
    let height = pixels.div_ceil(width);
    assert!(height <= limit, "vertex data exceeds the available 2D texture size");
    Extent3d { width, height, depth_or_array_layers: 1 }
}

fn bounded_extent(capacity: usize, limit: u32) -> Extent3d {
    let pixels = u32::try_from(capacity).expect("vertex data fits the shader address space").div_ceil(16) + 1;
    // Small live sets need less upload padding with a narrower row.
    let width = pixels.min(limit.min(256)).next_power_of_two();
    let height = pixels.div_ceil(width);
    if height > limit { return texture_extent(capacity, limit); }
    Extent3d { width, height, depth_or_array_layers: 1 }
}

fn pack(bytes: &[u8], extent: Extent3d) -> Vec<u8> {
    let mut packed = vec![0; extent.width as usize * extent.height as usize * 16];
    packed[..4].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    let complete_bytes = bytes.len() / 4 * 4;
    packed[16..16 + complete_bytes].copy_from_slice(&bytes[..complete_bytes]);
    packed
}

/// Preserve the upload footprint of the original handheld port. Ranges
/// cannot cross rows, and the first texel holds the unchanged byte length.
fn changed_rows(previous: &[u8], current: &[u8], width: u32) -> Option<Vec<Range<usize>>> {
    if previous.len() != current.len() { return None; }
    // The shader reads complete u32s. Pad the last upload's texel as a full pack does.
    let len = current.len() / 4 * 4;
    let mut regions = Vec::new();
    let mut start = 0;
    let mut written = 0;
    while start < len {
        let physical = start / 16 + 1;
        let end = (((physical / width as usize + 1) * width as usize - 1) * 16).min(len);
        let before = &previous[start..end];
        let after = &current[start..end];
        if before != after {
            let mut changed = before.chunks(16).zip(after.chunks(16));
            let first = changed.clone().position(|(a, b)| a != b).expect("row differs");
            let last = changed.rposition(|(a, b)| a != b).expect("row differs");
            let region = start + first * 16..start + (last + 1) * 16;
            written += region.len();
            regions.push(region);
            if regions.len() > 8 || written * 10 > len.next_multiple_of(16) * 9 { return None; }
        }
        start = end;
    }
    Some(regions)
}

/// Expand the dirty intervals to one upload per touched texture row.
fn stream_rows(changes: &[Range<usize>], len: usize, extent: Extent3d) -> Option<Vec<Range<usize>>> {
    let row_bytes = extent.width as usize * 16;
    let mut rows = vec![None::<Range<usize>>; extent.height as usize];
    for changed in changes {
        if changed.end > len || changed.start % 16 != 0 || changed.end % 16 != 0 { return None; }
        let mut start = changed.start;
        while start < changed.end {
            let row = (start + 16) / row_bytes;
            let end = changed.end.min((row + 1) * row_bytes - 16);
            match rows[row].as_mut() {
                Some(span) => *span = span.start.min(start)..span.end.max(end),
                None => rows[row] = Some(start..end),
            }
            start = end;
        }
    }
    let regions: Vec<_> = rows.into_iter().flatten().collect();
    let bytes: usize = regions.iter().map(Range::len).sum();
    (regions.len() <= 48 && bytes * 10 <= len * 9).then_some(regions)
}

pub(crate) fn layout_entry(binding: u32, visibility: ShaderStages, uniform: bool) -> BindGroupLayoutEntry {
    let ty = if crate::render_compat::uses_data_textures() && !uniform {
        BindingType::Texture { sample_type: TextureSampleType::Uint, view_dimension: TextureViewDimension::D2, multisampled: false }
    } else {
        let ty = if crate::render_compat::uses_data_textures() { BufferBindingType::Uniform } else { BufferBindingType::Storage { read_only: true } };
        BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }
    };
    BindGroupLayoutEntry { binding, visibility, ty, count: None }
}

pub(crate) fn append_binding(
    group: &mut UnpreparedBindGroup,
    binding: u32,
    handle: &Handle<ShaderBuffer>,
    assets: &RenderAssets<GpuVertexData>,
) -> Result<(), AsBindGroupError> {
    let data = assets.get(handle).ok_or(AsBindGroupError::RetryNextUpdate)?;
    let resource = match data {
        GpuVertexData::Buffer(buffer) => OwnedBindingResource::Buffer(buffer.buffer.clone()),
        GpuVertexData::Texture { view, .. } => OwnedBindingResource::TextureView(TextureViewDimension::D2, view.clone()),
    };
    group.bindings.0.push((binding, resource));
    Ok(())
}

/// Derive the ordinary sampler, image and encase-uniform bindings, and append
/// the shader-data bindings using the layout selected at renderer startup.
macro_rules! vertex_data_material {
    ($material:ty, $base:ident, $key:ty, $key_value:expr,
     { $($(#[$attribute:meta])* $field:ident: $field_type:ty),* $(,)? },
     { $($binding:literal => $buffer:ident: ($visibility:expr, $uniform:literal)),* $(,)? }) => {
        #[derive(bevy::render::render_resource::AsBindGroup)]
        pub struct $base { $($(#[$attribute])* $field: $field_type),* }

        impl bevy::render::render_resource::AsBindGroup for $material {
            type Data = $key;
            type Param = (
                <$base as bevy::render::render_resource::AsBindGroup>::Param,
                bevy::ecs::system::lifetimeless::SRes<bevy::render::render_asset::RenderAssets<$crate::vertex_data::GpuVertexData>>,
            );

            fn label() -> &'static str { stringify!($material) }
            fn bind_group_data(&self) -> Self::Data { ($key_value)(self) }

            fn unprepared_bind_group(
                &self,
                layout: &bevy::render::render_resource::BindGroupLayout,
                device: &bevy::render::renderer::RenderDevice,
                param: &mut bevy::ecs::system::SystemParamItem<'_, '_, Self::Param>,
                force_no_bindless: bool,
            ) -> Result<bevy::render::render_resource::UnpreparedBindGroup, bevy::render::render_resource::AsBindGroupError> {
                let base = $base { $($field: self.$field.clone()),* };
                let mut group = base.unprepared_bind_group(layout, device, &mut param.0, force_no_bindless)?;
                $($crate::vertex_data::append_binding(&mut group, $binding, &self.$buffer, &param.1)?;)*
                group.bindings.0.sort_by_key(|entry| entry.0);
                Ok(group)
            }

            fn bind_group_layout_entries(
                device: &bevy::render::renderer::RenderDevice,
                force_no_bindless: bool,
            ) -> Vec<bevy::render::render_resource::BindGroupLayoutEntry> {
                let mut entries = <$base as bevy::render::render_resource::AsBindGroup>::bind_group_layout_entries(device, force_no_bindless);
                $(entries.push($crate::vertex_data::layout_entry($binding, $visibility, $uniform));)*
                entries.sort_by_key(|entry| entry.binding);
                entries
            }
        }
    };
}
pub(crate) use vertex_data_material;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_texture_has_a_length_header_and_zeroes_partial_words() {
        let bytes: Vec<u8> = (0..69u8).collect();
        let extent = texture_extent(bytes.len(), 4);
        let packed = pack(&bytes, extent);
        assert_eq!((extent.width, extent.height), (4, 2));
        assert_eq!(packed[..4], 69u32.to_le_bytes());
        assert_eq!(packed[4..16], [0; 12]);
        assert_eq!(packed[16..84], bytes[..68]);
        assert!(packed[84..].iter().all(|&b| b == 0));
    }

    #[test]
    fn sparse_changes_respect_the_header_and_row_boundaries() {
        let previous = [0; 160];
        let mut current = previous;
        current[46] = 1;
        current[48] = 2;
        current[159] = 3;
        assert_eq!(changed_rows(&previous, &current, 4), Some(vec![32..48, 48..64, 144..160]));
        assert_eq!(changed_rows(&previous, &previous, 4), Some(vec![]));
        assert_eq!(changed_rows(&previous, &[1; 160], 4), None);
    }

    #[test]
    fn sparse_changes_keep_partial_texels_and_ignore_partial_words() {
        let previous = [0; 73];
        let mut current = previous;
        current[69] = 1;
        current[72] = 2;
        assert_eq!(changed_rows(&previous, &current, 4), Some(vec![64..80]));
        current[69] = 0;
        assert_eq!(changed_rows(&previous, &current, 4), Some(vec![]));
    }

    #[test]
    fn dirty_pose_regions_join_within_a_row_and_split_at_the_texture_header_offset() {
        let extent = texture_extent(240, 4);
        assert_eq!(stream_rows(&[16..64, 80..96, 128..144], 240, extent), Some(vec![16..48, 48..96, 128..144]));
        assert_eq!(stream_rows(&[16..256], 240, extent), None);
        assert_eq!(stream_rows(&[0..240], 240, extent), None);
    }
}
