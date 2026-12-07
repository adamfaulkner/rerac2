//! Publish a newly loaded world only once its first frame can draw with all its pipelines.
//!
//! Bevy queues pipelines as assets and views become ready, and silently omits draws whose pipeline
//! is still being created. Keep the loading screen black while the renderer prepares the level.
//! The render graph still runs, so lazily requested pipelines can be found, and both the window and
//! offscreen output expose the same loading state to capture. Normal gameplay, the front end and
//! the QA controller wait for a complete frame. Explicit frame-number captures keep the replay's
//! authored ticks tied to update numbers.

use bevy::camera::NormalizedRenderTarget;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor};
use bevy::render::renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue};
use bevy::render::view::ViewTargetAttachments;
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, RenderApp};
use bevy::shader::ShaderCacheError;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

use crate::{display::GameFrame, front_end::FrontEndState, level_switch::LevelGeneration};

pub struct PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractResourcePlugin::<GameFrame>::default(), ExtractResourcePlugin::<PresentedScene>::default()))
            .init_resource::<PresentedScene>();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.init_gpu_resource::<LevelPresentation>()
                .add_systems(ExtractSchedule, extract_scene)
                .add_systems(RenderGraph, (
                    begin_frame.in_set(RenderGraphSystems::Begin),
                    finish_frame.in_set(RenderGraphSystems::Finish),
                ));
        }
    }
}

/// The game's startup systems have installed the objects needed by its first draw.
/// An application without `PlayPlugin` can draw its world straight away.
#[derive(Resource, Default)]
pub(crate) struct PreparedWorld(pub bool);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scene { Loading, FrontEnd, World }

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
struct RenderScene {
    level: LevelGeneration,
    scene: Scene,
}

impl RenderScene {
    fn id(self) -> u64 { (self.level.0 << 2) | self.scene as u64 }
}

#[derive(Resource, Clone, bevy::render::extract_resource::ExtractResource)]
pub(crate) struct PresentedScene {
    ready: Arc<AtomicU64>,
    exact_capture: bool,
}

impl Default for PresentedScene {
    fn default() -> Self {
        let exact_capture = crate::determinism::screenshot_frame().is_some()
            || (crate::determinism::dump_frames().is_some() && crate::determinism::deterministic());
        Self { ready: Arc::new(AtomicU64::new(u64::MAX)), exact_capture }
    }
}

impl PresentedScene {
    fn is_presented(&self, level: LevelGeneration, scene: Scene) -> bool {
        self.exact_capture || self.ready.load(Ordering::Acquire) == (RenderScene { level, scene }).id()
    }

    pub(crate) fn front_end_ready(&self, level: LevelGeneration) -> bool { self.is_presented(level, Scene::FrontEnd) }
}

#[derive(SystemParam)]
pub(crate) struct PlayPresentation<'w> {
    front: Option<Res<'w, FrontEndState>>,
    prepared: ResMut<'w, PreparedWorld>,
    presented: Res<'w, PresentedScene>,
    level: Res<'w, LevelGeneration>,
}

impl PlayPresentation<'_> {
    pub(crate) fn front_end_active(&self) -> bool { self.front.as_ref().is_some_and(|front| !front.done()) }
    pub(crate) fn prepare_world(&mut self) { self.prepared.0 = true; }
    pub(crate) fn gameplay_ready(&self) -> bool { self.presented.is_presented(*self.level, Scene::World) }
}

fn extract_scene(
    mut commands: Commands,
    level: Extract<Res<LevelGeneration>>,
    front: Extract<Option<Res<FrontEndState>>>,
    world: Extract<Option<Res<PreparedWorld>>>,
) {
    let scene = if front.as_ref().is_some_and(|front| !front.done()) { Scene::FrontEnd }
        else if world.as_ref().is_none_or(|world| world.0) { Scene::World }
        else { Scene::Loading };
    commands.insert_resource(RenderScene { level: **level, scene });
}

#[derive(Resource, Default)]
struct LevelPresentation {
    scene: Option<RenderScene>,
    ready: bool,
    draw_with: Option<usize>,
}

/// A runtime swap happens in `Last`, after the new world's camera, transforms and
/// asset events would have been updated. Give those systems their first turn.
fn begin_frame(
    scene: Res<RenderScene>,
    presented: Res<PresentedScene>,
    mut presentation: ResMut<LevelPresentation>,
    cache: Res<PipelineCache>,
) {
    if presentation.scene != Some(*scene) {
        presented.ready.store(u64::MAX, Ordering::Release);
        *presentation = LevelPresentation { scene: Some(*scene), ..default() };
        return;
    }
    if presentation.ready || scene.scene == Scene::Loading { return; }
    let total = cache.pipelines().count();
    presentation.draw_with = (total > 0 && !cache.pipelines().any(pipeline_pending)).then_some(total);
}

fn pipeline_pending(pipeline: &bevy::render::render_resource::CachedPipeline) -> bool {
    let pending = matches!(pipeline.state, CachedPipelineState::Queued | CachedPipelineState::Creating(_)
        | CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable));
    pending && !matches!(&pipeline.descriptor, PipelineDescriptor::ComputePipelineDescriptor(d)
        if d.label.as_deref() == Some("sparse buffer update pipeline")
            && d.shader == Handle::<Shader>::default() && d.layout.is_empty())
}

fn finish_frame(
    mut presentation: ResMut<LevelPresentation>,
    scene: Res<RenderScene>,
    presented: Res<PresentedScene>,
    mut cache: ResMut<PipelineCache>,
    frame: Res<GameFrame>,
    attachments: Res<ViewTargetAttachments>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    if presentation.ready { return; }
    let game = NormalizedRenderTarget::Image(frame.image.clone().into());
    if let Some(drawn_with) = presentation.draw_with {
        // Pipelines can also be queued from a camera graph. A draw this frame
        // could not have used any of those, even if they finish processing now.
        cache.process_queue();
        if cache.pipelines().count() == drawn_with && attachments.contains_key(&game) {
            presentation.ready = true;
            presented.ready.store(scene.id(), Ordering::Release);
            let level = crate::level_load::level_index();
            info!(?level, generation = scene.level.0, scene = ?scene.scene, "presentation ready");
            if scene.scene == Scene::World { crate::benchmark::milestone("level_presented", level as i32); }
            return;
        }
    }

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("level loading") });
    for (target, output) in attachments.iter() {
        if *target != game && !matches!(target, NormalizedRenderTarget::Window(_)) { continue; }
        let mut attachment = output.get_attachment(None);
        attachment.ops.load = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("level loading"), color_attachments: &[Some(attachment)], ..default()
        });
    }
    queue.submit([encoder.finish()]);
}
