//! Tie (instanced static prop) renderer: every gameplay tie instance, drawn with the class LOD `TieProc`
//! picks for it this frame (crate::tie_lod), its own 4×4 matrix, the class textures (full mip chain, GS mip rule) and the colours
//! the game's light pass computes for its colour slots (`rc_formats::tie_light`).
//!
//! Geometry: per class, one mesh per (tie texture, CLAMP wrap state) holding the triangles of all three
//! LODs (`tie::tie_triangles`), in class space (`position × scale / 1024`, game axes). Each vertex carries
//! its UV, its morph delta (same scale; 0 for dinky vertices), and the four colour slots whose average is its colour
//! (`rc_formats::tie::TieVertex::colors`, by the class's colour program): one u32 with two of them (bits 0..9,
//! 10..19) and the ad-gif's TEX1 K (s12 in 1/16, bits 20..31, as the tfrag renderer does), one u32 with the other two
//! (bits 0..9, 16..25), a black flag (bit 10: the program zeroes the vertex), a fat flag and its LOD
//! (`ATTRIBUTE_TIE_MORPH`). The vertex shader drops the vertices of the LODs the instance does not use this frame, so
//! the draw count is the same as with one LOD.
//!
//! Instances: one entity per (instance, class part) with `MeshTag(instance index)`, so Bevy batches
//! every instance of a part into one instanced draw. The vertex shader reads the instance's record
//! from one storage buffer: the class→Bevy-world matrix (`game_to_bevy` applied after the game's
//! column-major instance matrix, `[3][3]` = 1; it can hold scale, shear and mirroring, so the shader
//! uses it instead of the entity transform), the bounding-sphere centre and radius, the draw distance, and where its
//! colours start in a second buffer (binding 6): per instance its class's slots, lit at load, then the self-lit
//! colour (slot 511's, which the level's light objects recolour, crate::tie_lod). The game also adds point lights per
//! slot every frame (VU0 0x580); not ported. The entity `Transform` is only for Bevy's frustum culling
//! (`Transform::from_matrix`; instances it cannot represent exactly, i.e. sheared ones, get
//! `NoFrustumCulling`).
//!
//! Per-instance rules from `TieProc` (boot 0x235be8, level01 0x2a9a90), evaluated on the CPU each frame
//! by `tie_lod::update_tie_lods` into a second storage buffer (binding 5), which also hides the part
//! entities of instances it does not draw (see tie_lod.rs, "CPU culling"):
//! * cull: the view depth of the bounding-sphere centre exceeds `min(draw_distance, 720.0)` (instance
//!   +0x04 is an **s32**, converted to float at load; 720.0 = 0x44340000 is the global cap set by the
//!   level loader; 0 = never drawn), the sphere is wholly in front of the near plane or outside a side plane;
//! * LOD and morph factor k from the centre depth and the class `near/mid/far_dist` (tie_lod.rs);
//! * fog: one F per instance (qw 5.w) from the **centre** depth (clamped at 0) with the level fog line;
//! * wind sway: a class with `flags_24 & 9 == 0` and `(flags_24 & 6) >> 1` ≠ 0 is sheared by `TieProc` exactly
//!   like a swaying shrub (`rc_formats::tie::wind_sway`, the same table and `vf8` / `vf9`, phased by
//!   `(matrix block address >> 9) & 0x1ff`). `tie_lod` writes the per-frame shear next to the LOD word and the
//!   vertex shader applies it about the instance origin; `RC_SWAY=0` disables it (the shrub switch);
//! * before all of these, the occlusion word (+0x18/+0x19) against this frame's mask (crate::occlusion).
//!
//! GS state and MODULATE / alpha as for tfrags (`TfragMaterial::alpha_mode`): TEST_1 = 0x5360b is inherited
//! by the main tie list, so a part whose As can differ from 0x80 is drawn twice with the AREF 0x60 split
//! (crate::gs_state). The second (clipping) list's TEST_1 = 0x5340b (AREF 0x40) is not modelled.

use crate::gs_state::{self, AlphaRange, GsPass};
use crate::level_load::LoadedLevel;
use crate::pre_shadow::WorldDrawOrder;
use crate::tfrag_render::game_to_bevy;
use anyhow::{Context, Result};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, MeshTag, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexAttributeValues, VertexFormat};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use crate::vertex_data::ShaderBuffer;
use bevy::shader::ShaderRef;
use rc_formats::level::LevelCore;
use rc_formats::texture::{self, LevelTexture, Texture, TextureTable};
use rc_formats::tie::{self, LevelTieClass, TieAdGifs, TieInstance};
use rc_formats::tie::{BLACK, SELF_LIT};
use rc_formats::tie_light::instance_centre;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

const SHADER_PATH: &str = "shaders/tie.wgsl";

/// Global tie draw-distance cap: boot `fun_001e9b10` stores 0x44340000 (720.0) in the word `TieProc`
/// `pminw`s every instance distance with (boot gp−0x5c90 = 0x160f70).
pub const DRAW_DISTANCE_CAP: f32 = 720.0;

/// Per vertex: light slot | TEX1 K (s12, 1/16 units) << 20.
pub const ATTRIBUTE_TIE_INFO: MeshVertexAttribute = MeshVertexAttribute::new("TieInfo", 0x5449_4549, VertexFormat::Uint32);
/// Per vertex: morph colour slot 1 | slot 2 << 6 | fat << 12 | LOD << 13.
pub const ATTRIBUTE_TIE_MORPH: MeshVertexAttribute = MeshVertexAttribute::new("TieMorph", 0x5449_454d, VertexFormat::Uint32);
/// Per vertex: class-space morph delta (world units; fat vertices are drawn at position + k·delta).
pub const ATTRIBUTE_TIE_DELTA: MeshVertexAttribute = MeshVertexAttribute::new("TieDelta", 0x5449_4544, VertexFormat::Float32x3);
const ATTRIBUTE_TIE_TEXTURE: MeshVertexAttribute = MeshVertexAttribute::new("TieTexture", 0x5449_4554, VertexFormat::Uint32);
const ATTRIBUTE_TIE_INSTANCE: MeshVertexAttribute = MeshVertexAttribute::new("TieInstance", 0x5449_4553, VertexFormat::Uint32);
const ATTRIBUTE_TIE_BAKED_INSTANCE: MeshVertexAttribute = MeshVertexAttribute::new("BakedTieInstance", 0x5449_4542, VertexFormat::Uint32);

mod prop_batch;

fn aranos_ladder(level: u32, class: &LevelTieClass) -> bool {
    cfg!(feature = "rg40xxh") && level == 0 && class.o_class == 2845
}

fn strip_triangle(triangle: &tie::TieTriangle) -> bool {
    triangle.a != triangle.b && triangle.b != triangle.c && triangle.c != triangle.a
}

fn grelbin_spire(level: u32, class: i32) -> bool {
    matches!((level, class), (19, 3718..=3720))
}

/// The last mesh cuts away part of the playable surface or covers the path.
/// Let these classes switch to their distant meshes at the authored distances.
fn needs_near_mesh(level: u32, class: i32) -> bool {
    grelbin_spire(level, class) || matches!((level, class),
        (1, 2570..=2572 | 2574 | 2817) // Oozla trees and layered cliffs
        | (4 | 6, 2239) // Barlow and Notak ledges
        | (4, 2318) // Barlow platform rim
        | (7, 2935) // Siberius snow shelf
        | (8, 4076) // Tabora lava crossing
        | (9, 3187) // Dobbo cliff top
        | (18, 3679) // Damosel waterside walkway
        | (19, 3688) // Grelbin snow ridges
    )
}

// The spires use a dark ice texture at the base. On the handheld the shaded
// side loses the ice grain and the outline of Ratchet's boots. Mix in half
// the instance's sunlit colour once at load, before building any LOD.
fn fill_ice_shadows(colours: &mut [[u8; 4]]) {
    let Some((_self_lit, slots)) = colours.split_last_mut() else { return };
    let mut sun = [0; 3];
    for slot in slots.iter() {
        for i in 0..3 { sun[i] = sun[i].max(slot[i]); }
    }
    for slot in slots {
        for i in 0..3 { slot[i] = slot[i].midpoint(sun[i]); }
    }
}

fn coarse_lod(level: u32, class: &LevelTieClass) -> Option<usize> {
    static COARSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*COARSE.get_or_init(|| std::env::var("RC_COARSE_TIES").as_deref() == Ok("1")) {
        return None;
    }
    // Keep the full rung geometry on Aranos's first ladder.
    if aranos_ladder(level, class) { return Some(0); }
    if cfg!(feature = "rg40xxh") && needs_near_mesh(level, class.o_class) { return None; }
    class.class.lods.iter().rposition(|packets| packets.iter().any(|packet|
        tie::tie_triangles(packet).iter().any(|triangle|
            strip_triangle(triangle) && class.texture_table_index(triangle.ad_gif).is_some())))
}

/// Tie classes, instances and their lit colour tables after load.
pub struct LevelTies {
    pub classes: Vec<LevelTieClass>,
    /// Fixed handheld mesh per class, shared by texture decode and mesh creation.
    fixed_lods: Vec<Option<usize>>,
    pub instances: Vec<TieInstance>,
    /// Per instance: its class (index into `classes`).
    pub class_of: Vec<Option<usize>>,
    /// Per instance: its lit colour slots, then the self-lit colour ([`colour_index`]; empty without a class).
    pub colors: Vec<Vec<[u8; 4]>>,
    /// Tie texture index → mip chain (level 0 first).
    pub mips: HashMap<usize, Vec<Texture>>,
    /// Textures whose mip chain did not decode (drawn with level 0 only).
    pub mip_fallbacks: usize,
    pub parse_time: Duration,
    pub light_time: Duration,
    pub texture_time: Duration,
}

/// A vertex's colour slot as an index into its instance's colours: the class's slots, then the self-lit colour. Slot
/// 511 is the self-lit colour when the class has one (the light pass writes it over the lit slot); a slot past the
/// class's reads that last colour too (the game's scratchpad holds a previous tie's there).
pub fn colour_index(slot: u16, c: &rc_formats::tie::TieColours) -> u32 {
    if slot < c.slots && !(slot == SELF_LIT && c.self_lit.is_some()) { slot as u32 } else { c.slots as u32 }
}

/// Parses the tie classes and instances, lights every instance (`lights`: the level's light bank and the normal
/// table; `None` leaves the slots at 0x80) and decodes the tie textures.
pub fn load_ties(index: u32, core: &LevelCore, core_data: &[u8], gs_ram: &[u8], gameplay: &[u8], textures: &[LevelTexture], lights: Option<&crate::moby_light::MobyLighting>) -> Result<LevelTies> {
    let t0 = Instant::now();
    let classes = tie::parse_level_ties(core, core_data).context("parsing tie classes")?;
    let instances = rc_formats::disc::gameplay::tie_instances(gameplay)
    .context("parsing tie instances")?;
    let by_class: HashMap<i32, usize> = classes.iter().enumerate().map(|(i, c)| (c.o_class, i)).collect();
    let class_of: Vec<Option<usize>> = instances.iter().map(|i| by_class.get(&i.o_class).copied()).collect();
    let parse_time = t0.elapsed();

    let t0 = Instant::now();
    let slot_colours = rc_formats::disc::gameplay::tie_colours(gameplay, instances.len()).context("parsing tie colours")?;
    let colors = instances
        .iter()
        .zip(&class_of)
        .zip(&slot_colours)
        .map(|((inst, ci), sc)| {
            let Some(c) = ci.map(|ci| &classes[ci].class) else { return Vec::new() };
            match lights {
                Some(l) => {
                    let mut lit = rc_formats::tie_light::light_instance(c, inst, sc.as_ref(), &l.bank, &l.table);
                    if cfg!(feature = "rg40xxh") && grelbin_spire(index, inst.o_class) {
                        fill_ice_shadows(&mut lit);
                    }
                    lit
                }
                None => {
                    let mut v = vec![[0x80; 4]; c.colours.slots as usize];
                    v.push(c.colours.self_lit.unwrap_or([0; 4]));
                    v
                }
            }
        })
        .collect();
    let light_time = t0.elapsed();

    // Tie textures get the same load-time ad-gif conversion as tfrags (boot fun_00203730: TEX0 from the
    // texture entry, MXL = ty − 1, MIPTBP1 from mipmap / pad) and the same paging layout (fun_002370c0:
    // square base level, mip 1 right after it), so the tfrag mip decoder applies.
    let t0 = Instant::now();
    let fixed_lods: Vec<_> = classes.iter().map(|class| coarse_lod(index, class)).collect();
    let used: HashSet<usize> = classes.iter().zip(&fixed_lods).flat_map(|(class, &lod)| {
        if let Some(lod) = lod {
            class.class.lods[lod].iter().flat_map(tie::tie_triangles)
                .filter_map(|triangle| class.texture_table_index(triangle.ad_gif)).collect::<Vec<_>>()
        } else {
            (0..class.class.ad_gifs.len()).filter_map(|a| class.texture_table_index(a as u16)).collect()
        }
    }).collect();
    let mut mips = HashMap::new();
    let mut mip_fallbacks = 0;
    for idx in used {
        let Some(e) = core.tie_textures.get(idx) else { continue };
        match texture::decode_tfrag_mip_levels(core, core_data, gs_ram, e) {
            Ok(levels) => { mips.insert(idx, levels); }
            Err(_) => {
                if let Some(t) = textures.iter().find(|t| t.table == TextureTable::Tie && t.index == idx) {
                    mip_fallbacks += 1;
                    mips.insert(idx, vec![t.texture.clone()]);
                }
            }
        }
    }
    Ok(LevelTies { classes, fixed_lods, instances, class_of, colors, mips, mip_fallbacks, parse_time, light_time, texture_time: t0.elapsed() })
}

/// Material uniform: x = near (32; GS Q = n / z), y = MXL, z = 1 to tint by LOD (`RC_TIE_LOD_TINT=1`). `st.xy`: the
/// ST offset of the parts' texture matrix ([`TieTexMatrix`]).
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct TieParams {
    pub misc: Vec4,
    pub st: Vec4,
}

/// A tie part whose packets go through texture matrix `k` of the 64-entry table (`$gp−0x1ba0`, L09 `0x1ad450`; every
/// entry the identity at the level's start, `0x3692c8`): its material follows the entry's ST offset, which a level's
/// class scrolls (rc_game::moby::MobyWorld::tex_matrices).
#[derive(Component, Clone, Copy, Debug)]
pub struct TieTexMatrix(pub u8);

/// The texture matrices' ST offsets into the materials of the parts that use them (each changed one only).
fn tie_tex_matrices(play: Option<Res<crate::play::Play>>, parts: Query<(&TieTexMatrix, &MeshMaterial3d<TieMaterial>)>, mut materials: ResMut<Assets<TieMaterial>>) {
    let Some(world) = play.as_ref().and_then(|p| p.mobys.as_ref()).map(|m| &m.world) else { return };
    for (k, mat) in &parts {
        let st = world.tex_matrices.get(k.0 as usize).copied().unwrap_or([0.0; 2]);
        let want = Vec4::new(st[0], st[1], 0.0, 0.0);
        if materials.get(&mat.0).is_some_and(|m| m.params.st != want) {
            if let Some(mut m) = materials.get_mut(&mat.0) { m.params.st = want; }
        }
    }
}

/// Tie material: texture × slot colour (GS MODULATE), per-instance fog, per-instance data in storage.
#[derive(Asset, TypePath, Debug, Clone)]
pub struct TieMaterial {
    pub texture: Handle<Image>,
    /// The shared fog buffer (crate::game_camera::fog_buffer).
    pub fog: Handle<crate::vertex_data::ShaderBuffer>,
    pub params: TieParams,
    /// One `TieInst` per gameplay instance (see tie.wgsl), indexed by `MeshTag`.
    pub instances: Handle<ShaderBuffer>,
    /// One `vec4<u32>` per instance, rewritten every frame (`tie_lod::TieLodState`).
    pub lods: Handle<ShaderBuffer>,
    /// The instances' colours, packed RGBA8 (`TieInst::misc.y` is an instance's first).
    pub colors: Handle<ShaderBuffer>,
    /// This draw's GS state (crate::gs_state).
    pub pass: GsPass,
}

crate::vertex_data::vertex_data_material!(TieMaterial, TieMaterialBase, GsPass, |m: &TieMaterial| GsPass::from(m),
    {
        #[cfg_attr(not(feature = "rg40xxh"), texture(0))]
        #[cfg_attr(feature = "rg40xxh", texture(0, dimension = "2d_array"))]
        #[sampler(1)] texture: Handle<Image>,
        #[uniform(3)] params: TieParams,
    },
    {
        2 => fog: (bevy::render::render_resource::ShaderStages::VERTEX_FRAGMENT, true),
        4 => instances: (bevy::render::render_resource::ShaderStages::VERTEX, false),
        5 => lods: (bevy::render::render_resource::ShaderStages::VERTEX, false),
        6 => colors: (bevy::render::render_resource::ShaderStages::VERTEX, false),
    }
);

impl From<&TieMaterial> for GsPass {
    fn from(m: &TieMaterial) -> Self { m.pass }
}

impl Material for TieMaterial {
    fn vertex_shader() -> ShaderRef { SHADER_PATH.into() }
    fn fragment_shader() -> ShaderRef { SHADER_PATH.into() }
    fn alpha_mode(&self) -> AlphaMode { self.pass.alpha_mode() }
    /// The GS does not cull and instance matrices can mirror (12 Novalis instances have det < 0).
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        crate::render_compat::specialize(descriptor);
        descriptor.primitive.cull_mode = None;
        key.bind_group_data.specialize_world(descriptor);
        gs_state::specialize_world_sampling(descriptor);
        let mut attributes = vec![
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
            ATTRIBUTE_TIE_INFO.at_shader_location(2),
            ATTRIBUTE_TIE_MORPH.at_shader_location(3),
            ATTRIBUTE_TIE_DELTA.at_shader_location(4),
        ];
        if cfg!(feature = "rg40xxh") {
            attributes.push(ATTRIBUTE_TIE_TEXTURE.at_shader_location(5));
            descriptor.vertex.shader_defs.push("RERAC_TIE_TEXTURE_ARRAY".into());
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment.shader_defs.push("RERAC_TIE_TEXTURE_ARRAY".into());
                if key.bind_group_data == GsPass::Opaque { fragment.shader_defs.push("RERAC_WORLD_OPAQUE".into()); }
            }
        }
        let baked = layout.0.contains(ATTRIBUTE_TIE_BAKED_INSTANCE);
        if baked || layout.0.contains(ATTRIBUTE_TIE_INSTANCE) {
            attributes.retain(|attribute| attribute.shader_location != 4);
            let instance = if baked { ATTRIBUTE_TIE_BAKED_INSTANCE } else { ATTRIBUTE_TIE_INSTANCE };
            attributes.push(instance.at_shader_location(6));
            descriptor.vertex.shader_defs.push("RERAC_TIE_INDEX_BATCH".into());
            if baked { descriptor.vertex.shader_defs.push("RERAC_TIE_BAKED".into()); }
        }
        if crate::tie_lod::compact_records() {
            descriptor.vertex.shader_defs.push("RERAC_TIE_NO_SWAY".into());
            descriptor.vertex.shader_defs.push("RERAC_COMPACT_TIE_LOD".into());
        }
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

pub struct TieRenderPlugin;

impl Plugin for TieRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<TieMaterial>::default())
            .add_systems(crate::level_switch::LevelStartup, spawn_system)
            .add_systems(crate::level_switch::LevelUnload, crate::level_switch::remove::<crate::tie_lod::TieLodState>)
            .add_systems(
                PostUpdate,
                // Before visibility propagation: the Visibility it writes applies to this frame (tie_lod.rs).
                crate::tie_lod::update_tie_lods
                    .after(crate::occlusion::OcclusionSet)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(PostUpdate, tie_tex_matrices);
    }
}

/// CLAMP_1 wrap state of a tie ad-gif (qword 3: `data_lo` = WMS, `data_hi` = WMT, 0 repeat / 1 clamp,
/// copied into the register by the load-time conversion like the tfrag one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct SamplerKey {
    clamp_s: bool,
    clamp_t: bool,
}

impl SamplerKey {
    fn of(ad: &TieAdGifs) -> Self { SamplerKey { clamp_s: ad.clamp.data_lo & 1 != 0, clamp_t: ad.clamp.data_hi & 1 != 0 } }
    /// TEX1: MMAG = LINEAR, MMIN = TEX1.hi = 4 (LINEAR_MIPMAP_NEAREST) on every retail tie ad-gif.
    fn descriptor(self) -> ImageSamplerDescriptor {
        let wrap = |clamp: bool| if clamp { ImageAddressMode::ClampToEdge } else { ImageAddressMode::Repeat };
        ImageSamplerDescriptor {
            address_mode_u: wrap(self.clamp_s),
            address_mode_v: wrap(self.clamp_t),
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            // Linear between levels and anisotropic: the shader picks the level (an integer one is read alone, the GS's
            // LINEAR_MIPMAP_NEAREST); the texture option (crate::graphics) blends or lets the GPU choose.
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 16,
            ..default()
        }
    }
}

/// One class mesh: (tie texture index, wrap), the mesh, triangles per LOD, light slots used.
struct Part {
    texture: usize,
    skey: SamplerKey,
    mesh: Handle<Mesh>,
    /// The texture matrix of its packets ([`TieTexMatrix`]).
    tex_matrix: Option<u8>,
    triangles: [usize; 3],
    /// The colour indices its vertices read ([`colour_index`]), and whether a vertex is black.
    slots: BTreeSet<u32>,
    black: bool,
    atlas_alpha: Option<AlphaRange>,
}

#[derive(Default)]
struct Stats {
    placed: usize,
    no_class: usize,
    zero_distance: usize,
    classes_used: usize,
    meshes: usize,
    entities: usize,
    draw_batches: usize,
    /// Per LOD, summed over the placed instances.
    triangles: [usize; 3],
    vertices: usize,
    untextured: usize,
    sheared: usize,
    mirrored: usize,
    /// Instances of a wind-sway class.
    sway: usize,
    images: usize,
    blended_materials: usize,
    clamped_slots: usize,
    build: Duration,
}

fn build_parts(c: &LevelTieClass, fixed: Option<usize>, meshes: &mut Assets<Mesh>, untextured: &mut usize, atlas: Option<&crate::world_atlas::WorldAtlas>) -> Vec<Part> {
    #[derive(Default)]
    struct B {
        pos: Vec<[f32; 3]>,
        delta: Vec<[f32; 3]>,
        uv: Vec<[f32; 2]>,
        info: Vec<u32>,
        morph: Vec<u32>,
        metadata: Vec<u32>,
        idx: Vec<u32>,
        remap: HashMap<(usize, usize, u16, u32), u32>,
        tris: [usize; 3],
        slots: BTreeSet<u32>,
        black: bool,
        atlas_alpha: Option<AlphaRange>,
    }
    let mut by_key: BTreeMap<(usize, SamplerKey, Option<u8>, bool), B> = BTreeMap::new();
    let scale = c.class.header.scale;
    let n = &c.class.colours;
    for (lod, packets) in c.class.lods.iter().enumerate() {
        if fixed.is_some_and(|selected| selected != lod) { continue; }
        for (pi, pk) in packets.iter().enumerate() {
            for tri in tie::tie_triangles(pk) {
                if !strip_triangle(&tri) { continue; }
                let Some(tex) = c.texture_table_index(tri.ad_gif) else { *untextured += 1; continue };
                let Some(ad) = c.class.ad_gifs.get(tri.ad_gif as usize) else { *untextured += 1; continue };
                let k12 = ad.tex1.data_lo as u32 & 0xfff;
                let key = SamplerKey::of(ad);
                let b = by_key.entry((tex, key, pk.tex_matrix(), false)).or_default();
                let metadata = atlas.and_then(|a| a.entries.get(&tex)).map_or(0, |entry|
                    entry.metadata | u32::from(key.clamp_s) << 8 | u32::from(key.clamp_t) << 9);
                b.tris[lod] += 1;
                for vi in [tri.a, tri.b, tri.c] {
                    let v = *b.remap.entry((lod, pi, vi, k12)).or_insert_with(|| {
                        let vx = &pk.vertices[vi as usize];
                        b.pos.push(vx.class_position(scale));
                        b.delta.push(vx.class_morph_delta(scale));
                        b.uv.push(vx.uv());
                        let black = vx.colors[0] == BLACK;
                        let [c0, c1, c2, c3] = if black { [0; 4] } else { vx.colors.map(|s| colour_index(s, n)) };
                        b.info.push(c0 | c1 << 10 | k12 << 20);
                        b.morph.push(c2 | (black as u32) << 10 | (vx.is_fat() as u32) << 12 | (lod as u32) << 13 | c3 << 16);
                        if cfg!(feature = "rg40xxh") { b.metadata.push(metadata); }
                        if black { b.black = true; } else { b.slots.extend([c0, c1, c2, c3]); }
                        (b.pos.len() - 1) as u32
                    });
                    b.idx.push(v);
                }
            }
        }
    }
    let by_key = if let Some(atlas) = atlas {
        let mut merged: BTreeMap<_, B> = BTreeMap::new();
        for ((texture, _, matrix, _), part) in by_key {
            let alpha = atlas.entries[&texture].alpha;
            let key = (usize::MAX, SamplerKey { clamp_s: false, clamp_t: false }, matrix,
                (alpha.min, alpha.max) == (0x80, 0x80));
            let result = merged.entry(key).or_default();
            let base = result.pos.len() as u32;
            result.pos.extend(part.pos);
            result.delta.extend(part.delta);
            result.uv.extend(part.uv);
            result.info.extend(part.info);
            result.morph.extend(part.morph);
            result.metadata.extend(part.metadata);
            result.idx.extend(part.idx.into_iter().map(|i| i + base));
            for (total, count) in result.tris.iter_mut().zip(part.tris) { *total += count; }
            result.slots.extend(part.slots);
            result.black |= part.black;
            result.atlas_alpha = Some(result.atlas_alpha.map_or(alpha, |prior| prior.union(alpha)));
        }
        merged
    } else { by_key };
    by_key
        .into_iter()
        .map(|((texture, skey, tex_matrix, _), b)| {
            let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
                .with_inserted_attribute(ATTRIBUTE_TIE_INFO, VertexAttributeValues::Uint32(b.info))
                .with_inserted_attribute(ATTRIBUTE_TIE_MORPH, VertexAttributeValues::Uint32(b.morph))
                .with_inserted_attribute(ATTRIBUTE_TIE_DELTA, b.delta)
                .with_inserted_indices(Indices::U32(b.idx));
            let mesh = if cfg!(feature = "rg40xxh") {
                mesh.with_inserted_attribute(ATTRIBUTE_TIE_TEXTURE, VertexAttributeValues::Uint32(b.metadata))
            } else { mesh };
            Part { texture, skey, mesh: meshes.add(mesh), tex_matrix, triangles: b.tris, slots: b.slots, black: b.black,
                atlas_alpha: b.atlas_alpha }
        })
        .collect()
}

/// `game_to_bevy` as a 4×4 (columns = images of game x, y, z).
/// Game axes to Bevy's (the instance model's left factor).
pub(crate) fn axes() -> Mat4 { Mat4::from_mat3(Mat3::from_cols(Vec3::X, Vec3::NEG_Z, Vec3::Y)) }

/// The static storage record (`TieInst` in tie.wgsl): model (16 f32), centre xyz + draw distance, misc
/// (bounding radius, start of the instance's static colour table, self-lit slot, live RGBA).
fn write_record(
    out: &mut Vec<u8>, model: &Mat4, centre: Vec3, dist: f32, radius: f32,
    first_colour: u32, self_lit: Option<(u32, [u8; 4])>,
) {
    for v in model.to_cols_array() { out.extend_from_slice(&v.to_le_bytes()); }
    for v in [centre.x, centre.y, centre.z, dist, radius] { out.extend_from_slice(&v.to_le_bytes()); }
    out.extend_from_slice(&first_colour.to_le_bytes());
    let (slot, colour) = self_lit.unwrap_or((u32::MAX, [0; 4]));
    out.extend_from_slice(&slot.to_le_bytes());
    out.extend_from_slice(&colour);
}

fn spawn_system(
    mut commands: Commands,
    level: Res<crate::Level>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TieMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    // `RC_NO_TIES=1`: draw no ties (for comparisons).
    if std::env::var("RC_NO_TIES").is_ok_and(|v| v.trim() == "1") { return; }
    let s = spawn_ties(&mut commands, &level.0, &mut meshes, &mut images, &mut materials, &mut buffers);
    let t = &level.0.ties;
    println!(
        "ties: {} instances ({} placed, {} without class, {} with draw distance 0; {} mirrored, {} sheared, {} with wind sway), {} classes ({} used); \
         LOD 0/1/2 triangles over all placed instances {:?} ({} untextured skipped per class), {} meshes ({} vertices), {} entities, <= {} instanced draws, \
         {} images ({} mip fallbacks), {} blended materials; {} lit slots at the 243 clamp",
        t.instances.len(), s.placed, s.no_class, s.zero_distance, s.mirrored, s.sheared, s.sway, t.classes.len(), s.classes_used,
        s.triangles, s.untextured, s.meshes, s.vertices, s.entities, s.draw_batches, s.images, t.mip_fallbacks, s.blended_materials, s.clamped_slots
    );
    println!(
        "ties: parse {:.1} ms, LightTies {:.1} ms, textures {:.1} ms, mesh build + spawn {:.1} ms",
        t.parse_time.as_secs_f64() * 1e3, t.light_time.as_secs_f64() * 1e3, t.texture_time.as_secs_f64() * 1e3, s.build.as_secs_f64() * 1e3
    );
}

fn spawn_ties(
    commands: &mut Commands,
    level: &LoadedLevel,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<TieMaterial>,
    buffers: &mut Assets<ShaderBuffer>,
) -> Stats {
    spawn_ties_on(commands, level, meshes, images, materials, buffers, None)
}

fn spawn_ties_on(
    commands: &mut Commands,
    level: &LoadedLevel,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<TieMaterial>,
    buffers: &mut Assets<ShaderBuffer>,
    layer: Option<&bevy::camera::visibility::RenderLayers>,
) -> Stats {
    let t0 = Instant::now();
    let ties = &level.ties;
    let mut st = Stats::default();

    // Class meshes, only for classes something instances, in class order (asset ids follow it).
    let used: BTreeSet<usize> = ties.class_of.iter().flatten().copied().collect();
    st.classes_used = used.len();
    // Missing retail textures still use the magenta fallback. Only merge
    // classes whose selected mesh textures all have atlas entries.
    let atlas = if cfg!(feature = "rg40xxh") && std::env::var("RC_TIE_ATLAS").as_deref() != Ok("0") {
        crate::world_atlas::build(&ties.mips, images)
    } else { None };
    let mut parts: HashMap<usize, Vec<Part>> = HashMap::new();
    let mut mesh_lods = vec![0u8; ties.classes.len()];
    for &ci in &used {
        let class = &ties.classes[ci];
        let lod = ties.fixed_lods[ci];
        let supported = atlas.as_ref().filter(|atlas| class.class.lods.iter().enumerate()
            .filter(|(i, _)| lod.is_none_or(|lod| lod == *i))
            .flat_map(|(_, packets)| packets.iter().flat_map(tie::tie_triangles))
            .filter_map(|triangle| class.texture_table_index(triangle.ad_gif))
            .all(|texture| atlas.entries.contains_key(&texture)));
        let p = build_parts(class, lod, meshes, &mut st.untextured, supported);
        for part in &p {
            for (lod, &triangles) in part.triangles.iter().enumerate() {
                if triangles != 0 { mesh_lods[ci] |= 1 << lod; }
            }
        }
        st.meshes += p.len();
        st.vertices += p.iter().map(|p| meshes.get(&p.mesh).map_or(0, |m| m.count_vertices())).sum::<usize>();
        parts.insert(ci, p);
    }

    // Per-instance storage records (index = instance index = MeshTag).
    let a = axes();
    let mut bytes = Vec::with_capacity(ties.instances.len() * crate::tie_lod::RECORD_BYTES);
    let mut colour_bytes = Vec::new();
    let mut models = Vec::with_capacity(ties.instances.len());
    let mut lod_inputs = Vec::with_capacity(ties.instances.len());
    // Aranos rooms and Oozla's factory use separate ties for pieces of the same structure.
    let short_props = cfg!(feature = "rg40xxh") && !matches!(crate::level_load::level_index(), 0 | 1)
        && std::env::var("RC_SHORT_PROPS").as_deref() == Ok("1");
    let compact_endako = cfg!(feature = "rg40xxh") && layer.is_none() && crate::level_load::level_index() == 3
        && std::env::var("RC_ENDAKO_PROP_DISTANCE").as_deref() == Ok("1");
    for (ii, inst) in ties.instances.iter().enumerate() {
        let model = a * Mat4::from_cols_array_2d(&inst.world_matrix());
        let (sphere, dists) = match ties.class_of[ii] {
            Some(ci) => {
                let h = &ties.classes[ci].class.header;
                (instance_centre(&ties.classes[ci].class, inst), [h.near_dist, h.mid_dist, h.far_dist])
            }
            None => ([inst.matrix[3][0], inst.matrix[3][1], inst.matrix[3][2], 0.0], [0.0; 3]),
        };
        let (centre, radius) = (game_to_bevy([sphere[0], sphere[1], sphere[2]]), sphere[3]);
        // Instance +0x04 is an s32 (720 on every Novalis tie); the loader converts it with cvt.s.w.
        let dist = (inst.draw_distance as f32).min(DRAW_DISTANCE_CAP);
        let lod_dist = if ties.class_of[ii].is_none() { 0.0 }
            // Endako's layered city backdrop has more prop geometry than any
            // of the opening areas. Keep nearby props and give large buildings
            // a longer range than street details.
            else if compact_endako { dist.min((radius * 18.0).max(30.0).min(44.0 + radius.max(0.0) * 1.75)) }
            else if short_props { dist.min((radius * 40.0).max(28.0)) }
            else { dist };
        // TieProc's wind sway: `(flags_24 & 6) >> 1` for a class it does not skip (`& 9`).
        let sway = match ties.class_of[ii] {
            Some(ci) => {
                let h = &ties.classes[ci].class.header;
                let mode = (h.flags_24 & 6) >> 1;
                if h.flags_24 & 9 == 0 && mode != 0 {
                    st.sway += 1;
                    let t = inst.matrix[3];
                    Some((mode, [t[0], t[1], t[2]]))
                } else { None }
            }
            None => None,
        };
        lod_inputs.push(crate::tie_lod::TieLodInput { sphere, dist: lod_dist, dists, sway,
            mesh_lods: ties.class_of[ii].map_or(0, |ci| mesh_lods[ci]),
            fixed_lod: ties.class_of[ii].and_then(|ci| ties.fixed_lods[ci]).map(|lod| lod as u32) });
        let first = (colour_bytes.len() / 4) as u32;
        for c in &ties.colors[ii] { colour_bytes.extend_from_slice(c); }
        let self_lit = ties.class_of[ii].and_then(|ci| {
            let c = &ties.classes[ci].class.colours;
            c.self_lit.map(|colour| (u32::from(c.slots), colour))
        });
        write_record(&mut bytes, &model, centre, dist, radius, first, self_lit);
        models.push(model);
    }
    let inst_buffer = buffers.add(ShaderBuffer::dynamic(&bytes));
    let mut occlusion = level.occlusion.objects.tie.clone();
    for (bits, class) in occlusion.iter_mut().zip(&ties.class_of) {
        if class.is_some_and(|ci| aranos_ladder(crate::level_load::level_index(), &ties.classes[ci])) {
            *bits = rc_formats::occlusion::OcclBits::ALWAYS;
        }
    }
    let mut lod_state = crate::tie_lod::TieLodState::new(lod_inputs, occlusion, level.fog, buffers);
    // The records stay in the main world too: the game's movers rewrite them (crate::tie_lod).
    lod_state.set_records(inst_buffer.clone(), bytes);
    if colour_bytes.is_empty() { colour_bytes.resize(4, 0); }
    let colour_buffer = buffers.add(ShaderBuffer::new(&colour_bytes, RenderAssetUsages::RENDER_WORLD));
    let lod_buffer = lod_state.buffer.clone();
    let tint = if crate::tie_lod::tint_enabled() { 1.0 } else { 0.0 };
    let merge_props = cfg!(feature = "rg40xxh") && layer.is_none() && crate::world_indices::enabled()
        && std::env::var("RC_PROP_BATCHES").as_deref() == Ok("1");
    let mut merged = prop_batch::PropBatches::default();
    // The game's tie movers address members of its authored groups. Keep their
    // vertices local so the live matrix still follows the game.
    let moving_props = if merge_props && std::env::var("RC_SWAY").as_deref() == Ok("0")
        && std::env::var("RC_BAKE_PROP_TRANSFORMS").as_deref() != Ok("0")
    {
        rc_formats::disc::gameplay::instance_groups(&level.gameplay, "tie_groups").ok().map(|groups| {
            groups.into_iter().flatten().map(usize::from).collect::<HashSet<_>>()
        })
    } else { None };

    // Images (mip chain, raw GS alpha) and materials per (texture, wrap, blend).
    let mut fallback = Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[255, 0, 255, 0x80],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    if cfg!(feature = "rg40xxh") { crate::world_atlas::array_view(&mut fallback); }
    let fallback = images.add(fallback);
    let mut image_cache: HashMap<(usize, SamplerKey), (Handle<Image>, AlphaRange, u32)> = HashMap::new();
    let mut image_for = |tex: usize, skey: SamplerKey, images: &mut Assets<Image>| {
        image_cache
            .entry((tex, skey))
            .or_insert_with(|| match ties.mips.get(&tex) {
                Some(levels) => {
                    // Same conventions as tfrag_render: Rgba8Unorm raw bytes, alpha back to the GS 0..0x80.
                    let mut rgba = Vec::with_capacity(levels.iter().map(|l| l.rgba.len()).sum());
                    for l in levels { rgba.extend_from_slice(&l.rgba); }
                    for a in rgba.iter_mut().skip(3).step_by(4) {
                        *a = if *a == 0xff { 0x80 } else { *a / 2 };
                    }
                    let range = AlphaRange::of(rgba.iter().skip(3).step_by(4).copied());
                    let mut img = Image::new_uninit(
                        Extent3d { width: levels[0].width, height: levels[0].height, depth_or_array_layers: 1 },
                        TextureDimension::D2,
                        TextureFormat::Rgba8Unorm,
                        RenderAssetUsages::RENDER_WORLD,
                    );
                    img.texture_descriptor.mip_level_count = levels.len() as u32;
                    img.data = Some(rgba);
                    img.sampler = ImageSampler::Descriptor(skey.descriptor());
                    if cfg!(feature = "rg40xxh") { crate::world_atlas::array_view(&mut img); }
                    (images.add(img), range, levels.len() as u32 - 1)
                }
                None => {
                    warn!("tie texture {tex} has no decoded texture; drawing magenta");
                    (fallback.clone(), AlphaRange::OPAQUE, 0)
                }
            })
            .clone()
    };
    let mut mats: HashMap<(usize, SamplerKey, Option<u8>, GsPass), Handle<TieMaterial>> = HashMap::new();
    let mut batches: HashSet<(AssetId<Mesh>, AssetId<TieMaterial>)> = HashSet::new();

    for (ii, inst) in ties.instances.iter().enumerate() {
        let Some(ci) = ties.class_of[ii] else { st.no_class += 1; continue };
        if inst.draw_distance == 0 { st.zero_distance += 1; continue; }
        st.placed += 1;
        let model = models[ii];
        let transform = Transform::from_matrix(model);
        let exact = transform.to_matrix().abs_diff_eq(model, 1e-3 * model.x_axis.length().max(1.0));
        if model.determinant() < 0.0 { st.mirrored += 1; }
        if !exact { st.sheared += 1; }
        // A swaying instance leans by up to ~10 % of its height outside the mesh AABB: no Bevy frustum test
        // (the game's own sphere cull is tie_lod's).
        let swayed = ties.class_of[ii].is_some_and(|ci| {
            let h = &ties.classes[ci].class.header;
            h.flags_24 & 9 == 0 && (h.flags_24 & 6) >> 1 != 0
        });
        let colors = &ties.colors[ii];
        let mut spawned = Vec::new();
        for (pi, part) in parts[&ci].iter().enumerate() {
            for l in 0..3 { st.triangles[l] += part.triangles[l]; }
            // Af of every slot the part reads (a vertex's is an average of four of them; 0 for a black vertex).
            let vertex_alpha = AlphaRange::of(part.slots.iter().map(|&s| colors.get(s as usize).map_or(0, |c| c[3])).chain(part.black.then_some(0)));
            let (image, texel_alpha, mxl) = match (&atlas, part.atlas_alpha) {
                (Some(atlas), Some(alpha)) => (atlas.image.clone(), alpha, 6),
                _ => image_for(part.texture, part.skey, images),
            };
            for pass in gs_state::world_draws(texel_alpha, vertex_alpha) {
                let mat = mats
                    .entry((part.texture, part.skey, part.tex_matrix, pass))
                    .or_insert_with(|| {
                        materials.add(TieMaterial {
                            texture: image.clone(),
                            fog: crate::game_camera::fog_buffer(),
                            params: TieParams { misc: Vec4::new(crate::game_camera::NEAR, mxl as f32, tint, 0.0), st: Vec4::ZERO },
                            instances: inst_buffer.clone(),
                            lods: lod_buffer.clone(),
                            colors: colour_buffer.clone(),
                            pass,
                        })
                    })
                    .clone();
                if merge_props && pass == GsPass::Opaque {
                    if let (Some(lod), Some(mesh)) = (ties.fixed_lods[ci], meshes.get(&part.mesh)) {
                        let palette = &ties.classes[ci].class.colours;
                        let animated = palette.self_lit.map(|_| u32::from(palette.slots));
                        let baked = moving_props.as_ref().filter(|ids| !ids.contains(&ii)).map(|_| model);
                        if merged.append(&mat, part.tex_matrix, mesh, ii, lod as u32, colors, animated, baked) { continue; }
                    }
                }
                batches.insert((part.mesh.id(), mat.id()));
                let mut e = commands.spawn((
                    Mesh3d(part.mesh.clone()),
                    MeshMaterial3d(mat),
                    transform,
                    MeshTag(ii as u32),
                    WorldDrawOrder([WorldDrawOrder::TIE, ci as u32, pi as u32, ii as u32, 0]),
                    Name::new(format!("tie {ii} class {} tex {} {pass:?}", inst.o_class, part.texture)),
                ));
                if !exact || swayed { e.insert(NoFrustumCulling); }
                if let Some(k) = part.tex_matrix { e.insert(TieTexMatrix(k)); }
                if let Some(l) = layer { e.insert(l.clone()); }
                spawned.push(e.id());
                st.entities += 1;
            }
        }
        lod_state.set_entities(ii, spawned);
    }
    if merge_props { st.entities += merged.spawn(commands, meshes, &lod_buffer, &mut batches); }
    commands.insert_resource(lod_state);
    for (ii, c) in ties.colors.iter().enumerate() {
        let Some(ci) = ties.class_of[ii] else { continue };
        let slots: BTreeSet<u32> = parts[&ci].iter().flat_map(|p| p.slots.iter().copied()).collect();
        st.clamped_slots += slots.iter().filter(|&&s| c.get(s as usize).is_some_and(|c| c[..3].contains(&243))).count();
    }
    st.draw_batches = batches.len();
    st.images = image_cache.len() + usize::from(atlas.is_some());
    st.blended_materials = mats.keys().filter(|k| k.3 != GsPass::Opaque).count();
    st.build = t0.elapsed();
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grelbin_keeps_near_meshes_for_all_three_ice_spires() {
        for class in [3718, 3719, 3720] {
            assert!(needs_near_mesh(19, class));
            assert!(!needs_near_mesh(18, class));
        }
        assert!(!grelbin_spire(19, 3688)); // snow ridge, no ice lighting
        assert!(!needs_near_mesh(19, 3721));
    }

    #[test]
    fn ice_fill_preserves_highlights_alpha_and_self_lit_slot() {
        let mut slots = [[10, 27, 47, 128], [80, 149, 171, 128], [255; 4]];
        fill_ice_shadows(&mut slots);
        assert_eq!(slots, [[45, 88, 109, 128], [80, 149, 171, 128], [255; 4]]);
    }
}
