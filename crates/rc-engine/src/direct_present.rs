//! Copy the finished native-size game frame to the RG40XX H swapchain in one render pass.

use bevy::camera::{CameraMainTextureUsages, CameraOutputMode, ClearColorConfig, NormalizedRenderTarget, RenderTarget};
use bevy::core_pipeline::FullscreenShader;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::camera::{CameraRenderGraph, ExtractedCamera};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendState,
    CachedRenderPipelineId, ColorTargetState, ColorWrites, FragmentState, PipelineCache,
    RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, TextureFormat,
    TextureSampleType, TextureViewId, VertexState,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, Msaa, ViewTarget, prepare_view_targets};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::display::{GameFrame, PresentCamera};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct DirectPresent;

pub struct DirectPresentPlugin;

impl Plugin for DirectPresentPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn);
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.init_resource::<PresentSource>()
            .add_systems(RenderStartup, init)
            .add_schedule(Schedule::new(DirectPresent))
            .add_systems(DirectPresent, draw);
        if std::env::var("RC_DIRECT_VIEW").as_deref() == Ok("1")
            && !crate::determinism::deterministic()
            && crate::determinism::dump_frames().is_none()
            && std::env::var_os("RC_SCREENSHOT").is_none() {
            // Keep Bevy's output attachment during view preparation so cameras that
            // clear the shared scene colour and depth still get a view target.
            render.add_systems(Render, use_main_view.in_set(RenderSystems::PrepareViews).after(prepare_view_targets));
        }
    }
}

fn spawn(mut commands: Commands, #[cfg(feature = "qa")] output: Option<Res<crate::display::QaPresentation>>) {
    let target = RenderTarget::default();
    #[cfg(feature = "qa")]
    let target = output.map_or(target, |output| RenderTarget::Image(output.0.clone().into()));
    commands.spawn((
        Camera { order: 1000, ..default() },
        target,
        Projection::default(),
        CameraRenderGraph::new(DirectPresent),
        bevy::camera::visibility::RenderLayers::none(),
        Msaa::Off,
        PresentCamera,
        crate::level_switch::KeepAcrossLevels,
        Name::new("direct present camera"),
    ));
}

#[derive(Resource, Default)]
struct PresentSource(Option<Entity>);

/// Read the shared main attachment when every camera drawing into it uses full-size replace output.
fn use_main_view(
    frame: Res<GameFrame>,
    images: Res<RenderAssets<GpuImage>>,
    mut source: ResMut<PresentSource>,
    mut views: Query<(Entity, &mut ExtractedCamera, &ExtractedView, &CameraMainTextureUsages, &Msaa)>,
) {
    source.0 = None;
    let Some(image) = images.get(&frame.image) else { return };
    let target = NormalizedRenderTarget::Image(frame.image.clone().into());
    let mut shared_usage = None;
    let mut last_writer = None;
    for (entity, camera, view, usages, msaa) in &views {
        if camera.target.as_ref() != Some(&target) { continue; }
        if camera.viewport.is_some() || camera.compositing_space.is_some() || *msaa != Msaa::Off
            || camera.physical_target_size != Some(frame.size) || view.target_format != image.texture_descriptor.format
            || !usages.0.contains(wgpu::TextureUsages::TEXTURE_BINDING) { return; }
        if shared_usage.replace(usages.0).is_some_and(|usage| usage != usages.0) { return; }
        match camera.output_mode {
            CameraOutputMode::Skip => {},
            CameraOutputMode::Write { blend_state: Some(BlendState::REPLACE), clear_color: ClearColorConfig::None } => {
                if last_writer.is_none_or(|(order, _)| camera.order > order) {
                    last_writer = Some((camera.order, entity));
                }
            }
            _ => return,
        }
    }
    let Some((_, entity)) = last_writer else { return };
    for (_, mut camera, _, _, _) in &mut views {
        if camera.target.as_ref() == Some(&target) { camera.output_mode = CameraOutputMode::Skip; }
    }
    source.0 = Some(entity);
    bevy::log::info_once!("direct present: sharing the native main colour attachment");
}

#[derive(Resource)]
struct PresentPipeline {
    layout: BindGroupLayoutDescriptor,
    vertex: VertexState,
    shader: Handle<Shader>,
    cached: Option<(TextureFormat, CachedRenderPipelineId)>,
}

fn init(mut commands: Commands, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>) {
    commands.insert_resource(PresentPipeline {
        layout: BindGroupLayoutDescriptor::new("direct present texture", &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT, texture_2d(TextureSampleType::Float { filterable: false }))),
        vertex: fullscreen.to_vertex_state(),
        shader: assets.load("shaders/direct_present.wgsl"),
        cached: None,
    });
}

#[allow(clippy::too_many_arguments)]
fn draw(
    view: ViewQuery<(&ExtractedCamera, &ViewTarget)>,
    frame: Res<GameFrame>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    mut present: ResMut<PresentPipeline>,
    source: Res<PresentSource>,
    targets: Query<&ViewTarget>,
    mut binding: Local<Option<(TextureViewId, BindGroup)>>,
    mut ctx: RenderContext,
) {
    let (camera, target) = view.into_inner();
    if camera.physical_target_size != Some(frame.size) { return; }
    let Some(format) = target.out_texture_view_format() else { return };
    let Some(image) = images.get(&frame.image) else { return };
    let id = match present.cached {
        Some((old_format, id)) if old_format == format => id,
        _ => {
            let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some("direct present".into()),
                layout: vec![present.layout.clone()],
                vertex: present.vertex.clone(),
                fragment: Some(FragmentState {
                    shader: present.shader.clone(),
                    targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                    ..default()
                }),
                ..default()
            });
            present.cached = Some((format, id));
            id
        }
    };
    let Some(pipeline) = cache.get_render_pipeline(id) else { return };
    let source_view = source.0.and_then(|e| targets.get(e).ok())
        .map_or(&image.texture_view, ViewTarget::main_texture_view);
    let texture = source_view.id();
    if binding.as_ref().is_none_or(|(old, _)| *old != texture) {
        let group = device.create_bind_group("direct present", &cache.get_bind_group_layout(&present.layout),
            &BindGroupEntries::single(source_view));
        *binding = Some((texture, group));
    }
    let Some(attachment) = target.out_texture_color_attachment(Some(LinearRgba::BLACK)) else { return };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("direct present"), color_attachments: &[Some(attachment)], ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &binding.as_ref().unwrap().1, &[]);
    pass.draw(0..3, 0..1);
}
