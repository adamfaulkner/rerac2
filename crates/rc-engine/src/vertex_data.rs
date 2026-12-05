//! Keep the game's shader-buffer bytes and use integer textures when GL has
//! too few vertex storage blocks. The storage path delegates to Bevy.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::{lifetimeless::SRes, SystemParamItem};
use bevy::prelude::*;
use bevy::render::render_asset::{AssetExtractionError, PrepareAssetError, RenderAsset, RenderAssetPlugin, RenderAssets};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer as BevyShaderBuffer};

#[derive(Asset, TypePath, Debug, Clone, Deref, DerefMut)]
pub struct ShaderBuffer {
    #[deref]
    inner: BevyShaderBuffer,
    uniform: bool,
}

impl ShaderBuffer {
    pub fn new(data: &[u8], usage: RenderAssetUsages) -> Self {
        Self { inner: BevyShaderBuffer::new(data, usage), uniform: false }
    }

    /// The shared fog data fits in a uniform block on the integer-texture path.
    pub fn uniform(data: &[u8], usage: RenderAssetUsages) -> Self {
        Self { inner: BevyShaderBuffer::new(data, usage), uniform: true }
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
    Texture { texture: Texture, view: TextureView, extent: Extent3d },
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
            if data.is_none() && previous.is_some() {
                return Err(AssetExtractionError::AlreadyExtracted);
            }
            BevyShaderBuffer { data, ..source.inner.clone() }
        };
        Ok(ShaderBuffer { inner, uniform: source.uniform })
    }

    fn prepare_asset(
        mut source: ShaderBuffer,
        id: AssetId<ShaderBuffer>,
        params: &mut SystemParamItem<Self::Param>,
        previous: Option<&Self>,
    ) -> Result<Self, PrepareAssetError<ShaderBuffer>> {
        if crate::render_compat::uses_data_textures() && !source.uniform {
            let (device, queue) = &mut *params;
            let data = source.data.as_deref().expect("vertex data assets are backed by CPU bytes");
            let (extent, bytes) = pack(data, device.limits().max_texture_dimension_2d);
            let (texture, view) = match previous {
                Some(Self::Texture { texture, view, extent: old }) if *old == extent => (texture.clone(), view.clone()),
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
                    (texture, view)
                }
            };
            queue.write_texture(
                texture.as_image_copy(),
                &bytes,
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(extent.width * 16), rows_per_image: Some(extent.height) },
                extent,
            );
            return Ok(Self::Texture { texture, view, extent });
        }

        if crate::render_compat::uses_data_textures() && source.uniform {
            source.buffer_description.usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;
        }
        let previous = previous.and_then(Self::buffer);
        GpuShaderBuffer::prepare_asset(source.inner, id.untyped().typed_unchecked(), params, previous)
            .map(Self::Buffer)
            .map_err(|err| match err {
                PrepareAssetError::RetryNextUpdate(inner) => PrepareAssetError::RetryNextUpdate(ShaderBuffer { inner, uniform: source.uniform }),
                PrepareAssetError::AsBindGroupError(err) => PrepareAssetError::AsBindGroupError(err),
            })
    }
}

/// Texture pixel zero contains the source byte length. The rest holds its
/// words in row order, with power-of-two row width and zero-padded tail.
fn pack(bytes: &[u8], limit: u32) -> (Extent3d, Vec<u8>) {
    let len = u32::try_from(bytes.len()).expect("vertex data fits the shader address space");
    assert!(limit.is_power_of_two() || limit >= 2048);
    let pixels = len.div_ceil(16) + 1;
    let width = pixels.min(limit.min(2048)).next_power_of_two();
    let height = pixels.div_ceil(width);
    assert!(height <= limit, "vertex data exceeds the available 2D texture size");
    let mut packed = vec![0; width as usize * height as usize * 16];
    packed[..4].copy_from_slice(&len.to_le_bytes());
    let complete_bytes = bytes.len() / 4 * 4;
    packed[16..16 + complete_bytes].copy_from_slice(&bytes[..complete_bytes]);
    (Extent3d { width, height, depth_or_array_layers: 1 }, packed)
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
        let (extent, packed) = pack(&bytes, 4);
        assert_eq!((extent.width, extent.height), (4, 2));
        assert_eq!(packed[..4], 69u32.to_le_bytes());
        assert_eq!(packed[4..16], [0; 12]);
        assert_eq!(packed[16..84], bytes[..68]);
        assert!(packed[84..].iter().all(|&b| b == 0));
    }
}
