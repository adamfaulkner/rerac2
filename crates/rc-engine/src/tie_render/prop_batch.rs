//! Batch fixed-LOD opaque props while retaining each prop's cull and live shader records.

use super::*;
use crate::world_indices::{IndexGroup, WorldIndices};

type MaterialKey = (AssetId<TieMaterial>, Option<u8>, bool);

#[derive(Default)]
pub(super) struct PropBatches(BTreeMap<MaterialKey, (Handle<TieMaterial>, Vec<Batch>)>);

#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    info: Vec<u32>,
    morph: Vec<u32>,
    metadata: Vec<u32>,
    instances: Vec<u32>,
    indices: Vec<u32>,
    groups: Vec<IndexGroup>,
}

impl PropBatches {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn append(
        &mut self, material: &Handle<TieMaterial>, matrix: Option<u8>, mesh: &Mesh, instance: usize, lod: u32,
        colours: &[[u8; 4]], animated_colour: Option<u32>, baked_model: Option<Mat4>,
    ) -> bool {
        let (
            Some(VertexAttributeValues::Float32x3(positions)),
            Some(VertexAttributeValues::Float32x2(uvs)),
            Some(VertexAttributeValues::Uint32(info)),
            Some(VertexAttributeValues::Uint32(morph)),
            Some(VertexAttributeValues::Uint32(metadata)),
            Some(Indices::U32(indices)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            mesh.attribute(ATTRIBUTE_TIE_INFO), mesh.attribute(ATTRIBUTE_TIE_MORPH),
            mesh.attribute(ATTRIBUTE_TIE_TEXTURE), mesh.indices(),
        ) else { return false };
        let (_, chunks) = self.0.entry((material.id(), matrix, baked_model.is_some())).or_insert_with(|| (material.clone(), Vec::new()));
        if chunks.last().is_none_or(|batch| batch.positions.len() + positions.len() > 16_384) {
            chunks.push(Batch::default());
        }
        let batch = chunks.last_mut().unwrap();
        let base = batch.positions.len() as u32;
        let start = batch.indices.len();
        if let Some(model) = baked_model {
            batch.positions.extend(positions.iter().map(|&p| model.transform_point3(Vec3::from_array(p)).to_array()));
        } else {
            batch.positions.extend_from_slice(positions);
        }
        batch.uvs.extend_from_slice(uvs);
        for (&info, &morph) in info.iter().zip(morph) {
            let slots = [info & 0x3ff, (info >> 10) & 0x3ff, morph & 0x3ff, (morph >> 16) & 0x3ff];
            let mut sum = [0u32; 3];
            let mut dynamic = 0;
            for slot in slots {
                if Some(slot) == animated_colour {
                    dynamic += 1;
                } else if let Some(colour) = colours.get(slot as usize) {
                    for (sum, lane) in sum.iter_mut().zip(colour) { *sum += *lane as u32; }
                }
            }
            batch.info.push((info & 0xfff0_0000) | animated_colour.unwrap_or(0) | dynamic << 10);
            batch.morph.push(sum[0] | sum[1] << 10 | sum[2] << 20 | lod << 30);
        }
        batch.metadata.extend_from_slice(metadata);
        batch.instances.resize(batch.positions.len(), instance as u32);
        batch.indices.extend(indices.iter().map(|&i| base + i));
        batch.groups.push(IndexGroup { range: start..batch.indices.len(), instance, lod });
        true
    }

    pub(super) fn spawn(
        self, commands: &mut Commands, meshes: &mut Assets<Mesh>, lods: &Handle<ShaderBuffer>,
        draws: &mut HashSet<(AssetId<Mesh>, AssetId<TieMaterial>)>,
    ) -> usize {
        let mut parts = 0;
        let mut batches = 0;
        let narrow = std::env::var("RC_U16_PROP_INDICES").as_deref() != Ok("0");
        for ((_, matrix, baked), (material, chunks)) in self.0 {
            let instance = if baked { ATTRIBUTE_TIE_BAKED_INSTANCE } else { ATTRIBUTE_TIE_INSTANCE };
            for chunk in chunks {
                parts += chunk.groups.len();
                batches += 1;
                let indices = if narrow && chunk.positions.len() <= usize::from(u16::MAX) + 1 {
                    Indices::U16(chunk.indices.into_iter().map(|i| i as u16).collect())
                } else { Indices::U32(chunk.indices) };
                let mesh = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, chunk.positions)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, chunk.uvs)
                    .with_inserted_attribute(ATTRIBUTE_TIE_INFO, VertexAttributeValues::Uint32(chunk.info))
                    .with_inserted_attribute(ATTRIBUTE_TIE_MORPH, VertexAttributeValues::Uint32(chunk.morph))
                    .with_inserted_attribute(ATTRIBUTE_TIE_TEXTURE, VertexAttributeValues::Uint32(chunk.metadata))
                    .with_inserted_attribute(instance, VertexAttributeValues::Uint32(chunk.instances))
                    .with_inserted_indices(indices.clone()));
                let source = WorldIndices::ties(&mesh, lods, indices, chunk.groups);
                draws.insert((mesh.id(), material.id()));
                let mut entity = commands.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), source,
                    WorldDrawOrder([WorldDrawOrder::TIE, 0, 0, 0, 0]),
                    NoFrustumCulling, Visibility::Hidden, Name::new("opaque tie batch")));
                if let Some(matrix) = matrix { entity.insert(TieTexMatrix(matrix)); }
            }
        }
        println!("opaque ties: {parts} prop parts in {batches} batches");
        batches
    }
}
