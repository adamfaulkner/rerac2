//! Select terrain and prop indices on the CPU using the same LOD decisions as the shader.
//! The original port used this to keep culled triangles off the Mali while
//! retaining immutable vertices and the original GS draw order.

use crate::vertex_data::ShaderBuffer;
use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;
use bevy::render::{
    extract_resource::{ExtractResource, ExtractResourcePlugin},
    mesh::{allocator::MeshAllocator, RenderMesh, RenderMeshBufferInfo},
    render_asset::RenderAssets,
    renderer::RenderQueue,
    Render, RenderApp, RenderSystems,
};
use std::{collections::HashMap, ops::Range, sync::Arc};

pub struct WorldIndicesPlugin;

impl Plugin for WorldIndicesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisibleIndices>()
            .add_plugins(ExtractResourcePlugin::<VisibleIndices>::default())
            .add_systems(PostUpdate, compact.after(crate::tfrag_lod::update_tfrag_modes)
                .after(crate::tie_lod::update_tie_lods)
                .before(VisibilitySystems::VisibilityPropagate));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(Render, upload.after(RenderSystems::PrepareAssets)
                .after(RenderSystems::PrepareMeshes).before(RenderSystems::Queue));
        }
    }
}

pub fn enabled() -> bool {
    crate::render_compat::uses_data_textures()
        && std::env::var("RC_WORLD_INDICES").as_deref() != Ok("0")
}

pub struct IndexGroup {
    pub range: Range<usize>,
    pub instance: usize,
    pub lod: u32,
}

enum GeometrySource {
    Terrain(AssetId<ShaderBuffer>),
    Tie(AssetId<ShaderBuffer>),
}

#[derive(Component)]
pub struct WorldIndices {
    mesh: AssetId<Mesh>,
    source: GeometrySource,
    indices: Vec<u32>,
    groups: Vec<IndexGroup>,
    selected: Vec<bool>,
    published: Arc<[u32]>,
}

impl WorldIndices {
    pub fn terrain(mesh: &Handle<Mesh>, modes: &Handle<ShaderBuffer>, indices: Vec<u32>, groups: Vec<IndexGroup>) -> Self {
        Self::new(mesh, GeometrySource::Terrain(modes.id()), indices, groups)
    }

    pub fn ties(mesh: &Handle<Mesh>, modes: &Handle<ShaderBuffer>, indices: Vec<u32>, groups: Vec<IndexGroup>) -> Self {
        Self::new(mesh, GeometrySource::Tie(modes.id()), indices, groups)
    }

    fn new(mesh: &Handle<Mesh>, source: GeometrySource, indices: Vec<u32>, groups: Vec<IndexGroup>) -> Self {
        Self {
            mesh: mesh.id(), source, indices,
            selected: vec![false; groups.len()], groups, published: Arc::from([]),
        }
    }

    fn compact(&mut self, selected_lods: &[u32], terrain: bool) {
        let mut changed = false;
        let mut count = 0;
        for (group, selected) in self.groups.iter().zip(&mut self.selected) {
            let lod = selected_lods.get(group.instance).copied();
            let show = (if terrain { lod.and_then(drawn_list) } else { lod }) == Some(group.lod);
            changed |= show != *selected;
            *selected = show;
            if show { count += group.range.len(); }
        }
        if changed {
            let mut indices = Vec::with_capacity(count);
            for (group, &selected) in self.groups.iter().zip(&self.selected) {
                if selected { indices.extend_from_slice(&self.indices[group.range.clone()]); }
            }
            self.published = indices.into();
        }
    }
}

fn drawn_list(mode: u32) -> Option<u32> {
    match mode {
        0 => None,
        6 => Some(2),
        8 | 10 => Some(1),
        _ => Some(0),
    }
}

#[derive(Clone, Resource, Default, ExtractResource)]
struct VisibleIndices(HashMap<AssetId<Mesh>, Arc<[u32]>>);

fn compact(
    terrain: Option<Res<crate::tfrag_lod::TfragLodState>>,
    ties: Option<Res<crate::tie_lod::TieLodState>>,
    mut sources: Query<&mut WorldIndices>,
    mut visible: ResMut<VisibleIndices>,
    mut draws: Query<(&Mesh3d, &mut Visibility), Or<(With<MeshMaterial3d<crate::tfrag_render::TfragMaterial>>, With<WorldIndices>)>>,
) {
    use bevy::platform::collections::HashSet;
    let mut live = HashSet::with_capacity(sources.iter().len());
    for mut source in &mut sources {
        live.insert(source.mesh);
        match source.source {
            GeometrySource::Terrain(modes) => source.compact(terrain.as_ref().filter(|state| state.modes.id() == modes)
                .map_or(&[], |state| state.cpu_modes()), true),
            GeometrySource::Tie(lods) => source.compact(ties.as_ref().filter(|state| state.buffer.id() == lods)
                .map_or(&[], |state| state.cpu_lods()), false),
        }
        if visible.0.get(&source.mesh).is_none_or(|old| !Arc::ptr_eq(old, &source.published)) {
            visible.0.insert(source.mesh, source.published.clone());
        }
    }
    if visible.0.len() != live.len() { visible.0.retain(|mesh, _| live.contains(mesh)); }
    for (mesh, mut visibility) in &mut draws {
        if let Some(indices) = visible.0.get(&mesh.id()) {
            visibility.set_if_neq(if indices.is_empty() { Visibility::Hidden } else { Visibility::Inherited });
        }
    }
}

type Uploaded = HashMap<AssetId<Mesh>, (Arc<[u32]>, bevy::render::render_resource::BufferId, u32)>;

fn upload(
    visible: Res<VisibleIndices>,
    allocator: Res<MeshAllocator>,
    mut meshes: ResMut<RenderAssets<RenderMesh>>,
    queue: Res<RenderQueue>,
    mut uploaded: Local<Uploaded>,
) {
    uploaded.retain(|mesh, _| visible.0.contains_key(mesh));
    for (id, indices) in &visible.0 {
        let Some(mesh) = meshes.get_mut(*id) else { continue; };
        let RenderMeshBufferInfo::Indexed { count, .. } = &mut mesh.buffer_info else { continue; };
        *count = indices.len() as u32;
        if indices.is_empty() {
            uploaded.remove(id);
            continue;
        }
        let Some(slice) = allocator.mesh_index_slice(id) else { continue; };
        let buffer = slice.buffer.id();
        let offset = slice.range.start;
        if uploaded.get(id).is_some_and(|(old, prior_buffer, prior_offset)|
            Arc::ptr_eq(old, indices) && *prior_buffer == buffer && *prior_offset == offset) { continue; }
        assert!(indices.len() <= slice.range.len());
        queue.write_buffer(slice.buffer, u64::from(offset) * 4, bytemuck::cast_slice(indices));
        uploaded.insert(*id, (indices.clone(), buffer, offset));
    }
}
