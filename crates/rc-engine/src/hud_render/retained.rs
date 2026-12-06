//! Retain the HUD texture between draws when its inputs are unchanged.

use bevy::asset::{AssetEvent, AssetId};
use bevy::camera::RenderTarget;
use bevy::prelude::*;

pub(crate) fn enabled() -> bool {
    cfg!(feature = "rg40xxh") && super::fast_hud() && std::env::var("RC_RETAIN_HUD").as_deref() == Ok("1")
}

#[derive(Component)]
pub(crate) struct Retained {
    mesh: AssetId<Mesh>,
    atlas: AssetId<Image>,
    target: Option<AssetId<Image>>,
    ready: bool,
    pub requested: bool,
}

impl Retained {
    pub(super) fn new(mesh: AssetId<Mesh>, atlas: AssetId<Image>) -> Self {
        Self { mesh, atlas, target: None, ready: false, requested: true }
    }
}

/// Keep requested layers active through visibility checks, even if their previous frame was reused.
pub(super) fn prepare_visibility(mut cameras: Query<(&mut Camera, &Retained)>) {
    for (mut camera, layer) in &mut cameras {
        if camera.is_active != layer.requested { camera.is_active = layer.requested; }
    }
}

fn changed<T: Asset>(reader: &mut MessageReader<AssetEvent<T>>, indices: &mut Vec<AssetId<T>>) {
    indices.clear();
    indices.extend(reader.read().map(|event| match event {
        AssetEvent::Added { id } | AssetEvent::Modified { id } | AssetEvent::Removed { id }
            | AssetEvent::Unused { id } | AssetEvent::LoadedWithDependencies { id } => *id,
    }));
}

pub(super) fn reuse_unchanged(
    mut cameras: Query<(&mut Camera, &RenderTarget, &mut Retained, Option<Ref<super::MovieUpload>>)>,
    mut images: MessageReader<AssetEvent<Image>>,
    mut meshes: MessageReader<AssetEvent<Mesh>>,
    mut changed_images: Local<Vec<AssetId<Image>>>,
    mut changed_meshes: Local<Vec<AssetId<Mesh>>>,
    status: Res<crate::determinism::PipelineStatus>,
) {
    changed(&mut images, &mut changed_images);
    changed(&mut meshes, &mut changed_meshes);
    let (known, waiting) = status.get();
    let ready = known > 0 && waiting == 0;
    for (mut camera, target, mut layer, movie) in &mut cameras {
        let RenderTarget::Image(image) = target else { continue };
        let target = image.handle.id();
        let dirty = layer.target != Some(target) || changed_meshes.contains(&layer.mesh)
            || changed_images.contains(&layer.atlas) || changed_images.contains(&target)
            || movie.is_some_and(|movie| movie.is_changed());
        let render = layer.requested && (dirty || !ready || !layer.ready);
        layer.ready = ready && layer.requested;
        layer.target = Some(target);
        if camera.is_active != render { camera.is_active = render; }
    }
}
