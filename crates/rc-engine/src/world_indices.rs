//! Select terrain and prop indices on the CPU using the same LOD decisions as the shader.
//! The original port used this to keep culled triangles off the Mali while
//! retaining immutable vertices and the original GS draw order.

use crate::vertex_data::ShaderBuffer;
use bevy::camera::visibility::VisibilitySystems;
use bevy::mesh::Indices;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::{
    extract_resource::{ExtractResource, ExtractResourcePlugin},
    mesh::{allocator::MeshAllocator, RenderMesh, RenderMeshBufferInfo},
    render_asset::RenderAssets,
    render_resource::IndexFormat,
    renderer::RenderQueue,
    Render, RenderApp, RenderSystems,
};
use std::{collections::{BTreeMap, HashMap}, ops::Range, sync::Arc};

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

#[derive(Clone)]
struct IndexStream {
    bytes: Arc<[u8]>,
    count: usize,
    width: usize,
}

impl IndexStream {
    fn new(indices: Indices) -> Self {
        let count = indices.len();
        match indices {
            Indices::U16(v) => Self { bytes: Arc::from(bytemuck::cast_slice(&v)), count, width: 2 },
            Indices::U32(v) => Self { bytes: Arc::from(bytemuck::cast_slice(&v)), count, width: 4 },
        }
    }

    fn select(&self, groups: &[IndexGroup], selected: &[bool], count: usize) -> Self {
        let padded = (count * self.width).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT as usize);
        let mut bytes = Vec::with_capacity(padded);
        for (group, &show) in groups.iter().zip(selected) {
            if show {
                bytes.extend_from_slice(&self.bytes[group.range.start * self.width..group.range.end * self.width]);
            }
        }
        bytes.resize(padded, 0);
        Self { bytes: bytes.into(), count, width: self.width }
    }
}

#[derive(Component)]
pub struct WorldIndices {
    mesh: AssetId<Mesh>,
    source: GeometrySource,
    indices: IndexStream,
    groups: Vec<IndexGroup>,
    dependencies: Vec<(usize, u64)>,
    active: bool,
    selected: Vec<bool>,
    published: IndexStream,
}

impl WorldIndices {
    pub fn terrain(mesh: &Handle<Mesh>, modes: &Handle<ShaderBuffer>, indices: Indices, groups: Vec<IndexGroup>) -> Self {
        Self::new(mesh, GeometrySource::Terrain(modes.id()), indices, groups)
    }

    pub fn ties(mesh: &Handle<Mesh>, modes: &Handle<ShaderBuffer>, indices: Indices, groups: Vec<IndexGroup>) -> Self {
        Self::new(mesh, GeometrySource::Tie(modes.id()), indices, groups)
    }

    fn new(mesh: &Handle<Mesh>, source: GeometrySource, indices: Indices, groups: Vec<IndexGroup>) -> Self {
        let indices = IndexStream::new(indices);
        let published = IndexStream { bytes: Arc::from([]), count: 0, width: indices.width };
        let mut dependencies = BTreeMap::new();
        for group in &groups {
            *dependencies.entry(group.instance / 64).or_insert(0) |= 1 << (group.instance % 64);
        }
        Self {
            mesh: mesh.id(), source, indices,
            selected: vec![false; groups.len()], groups, published,
            dependencies: dependencies.into_iter().collect(), active: false,
        }
    }

    fn update(&mut self, selection: &IndexSelection) {
        let asset = match self.source {
            GeometrySource::Terrain(asset) | GeometrySource::Tie(asset) => asset,
        };
        let active = selection.asset == Some(asset);
        let changed = active && self.dependencies.iter().any(|&(i, mask)| {
            selection.changed.get(i).is_some_and(|bits| bits & mask != 0)
        });
        if changed || active != self.active {
            self.compact(if active { &selection.lods } else { &[] });
            self.active = active;
        }
    }

    fn compact(&mut self, lods: &[Option<u32>]) {
        let mut changed = false;
        let mut count = 0;
        for (group, selected) in self.groups.iter().zip(&mut self.selected) {
            let show = lods.get(group.instance).copied().flatten() == Some(group.lod);
            changed |= show != *selected;
            *selected = show;
            if show { count += group.range.len(); }
        }
        if changed {
            self.published = self.indices.select(&self.groups, &self.selected, count);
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

/// Compare the triangle-list selection once per instance. A mesh can share
/// these changes with all other materials that draw the same instances.
#[derive(Default)]
struct IndexSelection {
    asset: Option<AssetId<ShaderBuffer>>,
    lods: Vec<Option<u32>>,
    changed: Vec<u64>,
}

impl IndexSelection {
    fn update(&mut self, input: Option<(AssetId<ShaderBuffer>, &[u32])>, select: impl Fn(u32) -> Option<u32>) {
        let (asset, modes) = input.map_or((None, &[][..]), |(asset, modes)| (Some(asset), modes));
        let old_count = self.lods.len();
        self.changed.clear();
        self.changed.resize(old_count.max(modes.len()).div_ceil(64), 0);
        self.lods.resize(modes.len(), None);
        for (i, (lod, &mode)) in self.lods.iter_mut().zip(modes).enumerate() {
            let next = select(mode);
            if next != *lod {
                self.changed[i / 64] |= 1 << (i % 64);
                *lod = next;
            }
        }
        for i in self.lods.len()..old_count {
            self.changed[i / 64] |= 1 << (i % 64);
        }
        self.asset = asset;
    }
}

#[derive(Default)]
struct CompactionState {
    terrain: IndexSelection,
    ties: IndexSelection,
    live: HashSet<AssetId<Mesh>>,
}

#[derive(Clone, Resource, Default, ExtractResource)]
struct VisibleIndices(HashMap<AssetId<Mesh>, IndexStream>);

fn compact(
    terrain: Option<Res<crate::tfrag_lod::TfragLodState>>,
    ties: Option<Res<crate::tie_lod::TieLodState>>,
    mut sources: Query<(&mut WorldIndices, &mut Visibility)>,
    mut visible: ResMut<VisibleIndices>,
    mut draws: Query<(&Mesh3d, &mut Visibility), (With<MeshMaterial3d<crate::tfrag_render::TfragMaterial>>, Without<WorldIndices>)>,
    mut state: Local<CompactionState>,
) {
    let _timing = crate::benchmark::scope(crate::benchmark::Phase::Indices);
    let state = &mut *state;
    state.terrain.update(terrain.as_ref().map(|t| (t.modes.id(), t.cpu_modes())), drawn_list);
    state.ties.update(ties.as_ref().map(|t| (t.buffer.id(), t.cpu_lods())), |lod| {
        (lod != crate::tie_lod::LOD_CULLED).then_some(lod)
    });
    state.live.clear();
    for (mut source, mut visibility) in &mut sources {
        state.live.insert(source.mesh);
        let selection = match source.source {
            GeometrySource::Terrain(_) => &state.terrain,
            GeometrySource::Tie(_) => &state.ties,
        };
        source.update(selection);
        // A dormant prop batch retains WorldIndices while Mesh3d is suspended.
        // Update its visibility here so the dormant-mesh system can restore it.
        visibility.set_if_neq(if source.published.count == 0 { Visibility::Hidden } else { Visibility::Inherited });
        if visible.0.get(&source.mesh).is_none_or(|old| !Arc::ptr_eq(&old.bytes, &source.published.bytes)) {
            visible.0.insert(source.mesh, source.published.clone());
        }
    }
    if visible.0.len() != state.live.len() { visible.0.retain(|mesh, _| state.live.contains(mesh)); }
    for (mesh, mut visibility) in &mut draws {
        if let Some(indices) = visible.0.get(&mesh.id()) {
            visibility.set_if_neq(if indices.count == 0 { Visibility::Hidden } else { Visibility::Inherited });
        }
    }
}

type Uploaded = HashMap<AssetId<Mesh>, (Arc<[u8]>, bevy::render::render_resource::BufferId, u32)>;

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
        let RenderMeshBufferInfo::Indexed { count, index_format } = &mut mesh.buffer_info else { continue; };
        assert_eq!(indices.width, if *index_format == IndexFormat::Uint16 { 2 } else { 4 });
        *count = indices.count as u32;
        if indices.count == 0 {
            uploaded.remove(id);
            continue;
        }
        let Some(slice) = allocator.mesh_index_slice(id) else { continue; };
        let buffer = slice.buffer.id();
        let offset = slice.range.start;
        if uploaded.get(id).is_some_and(|(old, prior_buffer, prior_offset)|
            Arc::ptr_eq(old, &indices.bytes) && *prior_buffer == buffer && *prior_offset == offset) { continue; }
        // The reported element range excludes the aligned upload padding.
        assert!(indices.count <= slice.range.len());
        queue.write_buffer(slice.buffer, u64::from(offset) * indices.width as u64, &indices.bytes);
        uploaded.insert(*id, (indices.bytes.clone(), buffer, offset));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_triangle_list_changes_invalidate_a_mesh() {
        let asset = AssetId::default();
        let mesh = Handle::<Mesh>::default();
        let mut source = WorldIndices::new(&mesh, GeometrySource::Terrain(asset), Indices::U16(vec![1, 2, 3]),
            vec![IndexGroup { range: 0..3, instance: 1, lod: 1 }]);
        let mut selected = IndexSelection::default();
        selected.update(Some((asset, &[0, 8])), drawn_list);
        source.update(&selected);
        assert_eq!(source.published.count, 3);
        let first = source.published.bytes.clone();

        selected.update(Some((asset, &[6, 10])), drawn_list);
        assert_eq!(selected.changed, [1]);
        source.update(&selected);
        assert!(Arc::ptr_eq(&source.published.bytes, &first));

        selected.update(Some((asset, &[6])), drawn_list);
        source.update(&selected);
        assert_eq!(source.published.count, 0);
    }

    #[test]
    fn odd_u16_selection_pads_the_upload_but_keeps_the_draw_count() {
        let source = IndexStream::new(Indices::U16(vec![1, 2, 3, 4, 5, 6]));
        let groups = [
            IndexGroup { range: 0..3, instance: 0, lod: 0 },
            IndexGroup { range: 3..6, instance: 1, lod: 0 },
        ];
        let selected = source.select(&groups, &[false, true], 3);
        assert_eq!(selected.count, 3);
        assert_eq!(selected.bytes.len(), 8);
        assert_eq!(&*selected.bytes, bytemuck::cast_slice::<u16, u8>(&[4, 5, 6, 0]));
    }
}
