// Tie pass: instanced class meshes, colour = the instance's lit colour slots, GS TFX = MODULATE,
// GS fog (one F per instance), GS mip rule. Rust side: tie_render.rs; lighting: rc_formats::tie_light.
//
// Instance data (`instance_at(mesh tag)`): the class -> Bevy-world matrix (the game's column-major instance
// matrix with game_to_bevy applied after it; it may scale, shear and mirror, so the entity transform is
// not used for positions), the bounding-sphere centre (Bevy world) with the draw distance in w, the radius, and the
// instance's first colour in `colors` (packed RGBA8, 0x80 = 1.0: its class's lit slots, then the self-lit colour).
//
// Per-frame TieProc decision (`lod_word(2 * mesh tag)`, tie_lod.rs): x = LOD (3 = culled) | F << 8, y = k,
// z = VU qw4.w = 256k, w = qw4.z = 256 - 256k (f32 bits). The next word is the wind shear
// (`lod_word(2 * mesh tag + 1).xy` = sx, sy, f32 bits; 0 without sway): TieProc shears the instance columns
// `x += sx·z, y += sy·z` (world Z up, about the origin), applied here to the morphed position. Vertices of the
// other LODs are dropped; VU1 program 13507 writes the same F for every vertex of an instance (qw 5.w).
// Fat vertices: position + k * delta. Colour: the average of the vertex's four colour slots, per byte
// (`(a + b + c + d) >> 2`, Going Commando's light pass `0x36f0a8` writing the colour cache), or 0 (black flag).
// Texture: same GS rules as tfrag.wgsl (MODULATE, raw display-encoded bytes, As = At * Af >> 7, mip level
// round(log2(z / 32) + K) clamped to 0..MXL).
#import rerac::vertex_data::{data_record_mat4f, data_u32, data_record_vec4f, data_record_vec4u}
#import bevy_pbr::{
    mesh_functions,
    view_transformations::{position_world_to_clip, position_world_to_view},
}

struct TieFog {
    color: vec4<f32>,
    params: vec4<f32>,
    // x: the texture option (crate::graphics; sample_world).
    tex_mode: vec4<f32>,
}

struct TieParams {
    // x = near (32), y = MXL, z = 1: tint by LOD.
    misc: vec4<f32>,
    // xy: the packet's texture matrix's ST offset (rc_formats::tie::TiePacket::tex_matrix; 0 without one).
    st: vec4<f32>,
}

struct TieInst {
    model: mat4x4<f32>,
    // xyz = bounding-sphere centre (Bevy world), w = draw distance (world units).
    centre: vec4<f32>,
    // Radius bits, first static colour, self-lit slot, live self-lit RGBA8.
    misc: vec4<u32>,
}

#ifdef RERAC_TIE_TEXTURE_ARRAY
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var tex: texture_2d_array<f32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var tex: texture_2d<f32>;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var tex_sampler: sampler;
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> fog: TieFog;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<storage, read> fog: TieFog;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> params: TieParams;
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var insts: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var<storage, read> insts: array<TieInst>;
#endif

#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var lods: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<storage, read> lods: array<vec4<u32>>;
#endif
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var colors: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<storage, read> colors: array<u32>;
#endif

fn instance_at(i: u32) -> TieInst {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    let o = i * 24u;
    return TieInst(data_record_mat4f(insts, o), data_record_vec4f(insts, o + 16u), data_record_vec4u(insts, o + 20u));
#else
    return insts[i];
#endif
}

fn lod_word(i: u32) -> vec4<u32> {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_record_vec4u(lods, i * 4u);
#else
    return lods[i];
#endif
}

fn instance_lod(i: u32) -> vec4<u32> {
#ifdef RERAC_COMPACT_TIE_LOD
    return lod_word(i);
#else
    return lod_word(2u * i);
#endif
}

fn instance_model(i: u32) -> mat4x4<f32> {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_record_mat4f(insts, i * 24u);
#else
    return insts[i].model;
#endif
}

fn instance_self_lit(i: u32) -> u32 {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_record_vec4u(insts, i * 24u + 20u).w;
#else
    return insts[i].misc.w;
#endif
}

fn place_tie(model: mat4x4<f32>, pos: vec3<f32>, tag: u32) -> vec3<f32> {
#ifndef RERAC_TIE_NO_SWAY
    let sw = bitcast<vec2<f32>>(lod_word(2u * tag + 1u).xy);
    if (sw.x != 0.0 || sw.y != 0.0) {
        // ShrubProc's shear (shrub.wgsl): about the origin, x += sx·y, z -= sy·y in Bevy axes.
        var off = (model * vec4<f32>(pos, 0.0)).xyz;
        off = vec3<f32>(off.x + sw.x * off.y, off.y, off.z - sw.y * off.y);
        return off + model[3].xyz;
    }
#endif
    return (model * vec4<f32>(pos, 1.0)).xyz;
}

fn color_at(i: u32) -> u32 {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_u32(colors, i);
#else
    return colors[i];
#endif
}

fn slot_color(misc: vec4<u32>, slot: u32) -> u32 {
    if slot == misc.z {
        return misc.w;
    }
    return color_at(misc.y + slot);
}

// The texture option (crate::graphics, `fog.tex_mode.x`): 0 Original = the GS level round(L) clamped to 0..MXL (one
// level, bilinear inside it); 1 Smooth = L unrounded, the two nearest levels blended by the sampler (no switch line);
// 2 Sharp = the GPU's own level from the UV footprint `duv` (dx, dy), anisotropic. The sampler's mip filter is linear:
// an integer level reads that level alone, as the GS does.
fn sample_world(uv: vec2<f32>, l: f32, mxl: f32, duv: vec4<f32>, metadata: u32) -> vec4<f32> {
#ifdef RERAC_TIE_TEXTURE_ARRAY
#ifdef RERAC_FAST_WORLD_MIPS
    let rounded_level = l;
#else
    let rounded_level = floor(l + 0.5);
#endif
    if (metadata & 0x80000000u) == 0u {
        return textureSampleLevel(tex, tex_sampler, uv, 0, clamp(rounded_level, 0.0, mxl));
    }
    let bias = f32(i32((metadata >> 10u) & 15u) - 8);
    let maximum = f32((metadata >> 14u) & 15u);
    let level = clamp(rounded_level + bias, 0.0, maximum);
    let edge = f32(1u << u32(level)) / 128.0;
    var pos = uv;
    if (metadata & 256u) != 0u { pos.x = clamp(pos.x, edge, 1.0 - edge); }
    if (metadata & 512u) != 0u { pos.y = clamp(pos.y, edge, 1.0 - edge); }
    return textureSampleLevel(tex, tex_sampler, pos, i32(metadata & 255u), level);
#else
#ifdef RERAC_FIXED_TEXTURE_FILTER
    let mode = 0.0;
#else
    let mode = fog.tex_mode.x;
#endif
    if mode > 1.5 {
        return textureSampleGrad(tex, tex_sampler, uv, duv.xy, duv.zw);
    }
    let level = select(clamp(floor(l + 0.5), 0.0, mxl), clamp(l, 0.0, mxl), mode > 0.5);
    return textureSampleLevel(tex, tex_sampler, uv, level);
#endif
}

struct TieVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // colour 0 | colour 1 << 10 | TEX1 K (s12, 1/16) << 20
    @location(2) info: u32,
    // colour 2 | black << 10 | fat << 12 | LOD << 13 | colour 3 << 16
    @location(3) morph: u32,
#ifdef RERAC_TIE_INDEX_BATCH
    @location(6) tie_instance: u32,
#else
    @location(4) delta: vec3<f32>,
#endif
#ifdef RERAC_TIE_TEXTURE_ARRAY
    @location(5) metadata: u32,
#endif
}

struct TieVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
#ifdef RERAC_GLES
    @location(1) color: vec4<f32>,
#else
    @location(1) @interpolate(linear) color: vec4<f32>,
#endif
    @location(2) @interpolate(flat) fog: f32,
    // Camera depth in raw units, perspective-correct (= n / Q per pixel).
#ifndef RERAC_FAST_WORLD_MIPS
    @location(3) depth: f32,
#endif
    @location(4) @interpolate(flat) k: f32,
    // Debug tint: 0 none, 1 LOD 1, 2 LOD 2.
    @location(5) @interpolate(flat) tint: u32,
#ifdef RERAC_TIE_TEXTURE_ARRAY
    @location(6) @interpolate(flat) metadata: u32,
#endif
}

@vertex
fn vertex(v: TieVertex) -> TieVertexOutput {
    var out: TieVertexOutput;
#ifdef RERAC_TIE_INDEX_BATCH
    let tag = v.tie_instance;
    let lod = instance_lod(tag);
    let vlod = v.morph >> 30u;
#ifdef RERAC_TIE_BAKED
    let world = v.position;
#else
    let world = place_tie(instance_model(tag), v.position, tag);
#endif
#else
    let tag = mesh_functions::get_tag(v.instance_index);
    let lod = instance_lod(tag);
    let vlod = (v.morph >> 13u) & 3u;
    if ((lod.x & 3u) != vlod) {
        // Culled this frame (3), or a vertex of another LOD: the triangle is clipped away.
        out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let k = bitcast<f32>(lod.y);
    let pos = v.position + k * v.delta;
    let inst = instance_at(tag);
    let world = place_tie(inst.model, pos, tag);
#endif
#ifdef RERAC_TIE_TEXTURE_ARRAY
    out.metadata = v.metadata;
#endif
    out.position = position_world_to_clip(world);
    out.uv = v.uv + params.st.xy;
#ifdef RERAC_TIE_INDEX_BATCH
    var sum = vec3<u32>(v.morph, v.morph >> 10u, v.morph >> 20u) & vec3<u32>(1023u);
    let weight = (v.info >> 10u) & 7u;
    if weight != 0u {
        let dynamic = instance_self_lit(tag);
        sum += (vec3<u32>(dynamic, dynamic >> 8u, dynamic >> 16u) & vec3<u32>(255u)) * weight;
    }
    out.color = vec4<f32>(vec3<f32>(sum >> vec3<u32>(2u)) / 128.0, 1.0);
#else
    var rgba = 0u;
    if (((v.morph >> 10u) & 1u) == 0u) {
        let c = array<u32, 4>(slot_color(inst.misc, v.info & 0x3ffu), slot_color(inst.misc, (v.info >> 10u) & 0x3ffu),
            slot_color(inst.misc, v.morph & 0x3ffu), slot_color(inst.misc, (v.morph >> 16u) & 0x3ffu));
        for (var i = 0u; i < 32u; i += 8u) {
            let sum = ((c[0] >> i) & 0xffu) + ((c[1] >> i) & 0xffu) + ((c[2] >> i) & 0xffu) + ((c[3] >> i) & 0xffu);
            rgba |= (sum >> 2u) << i;
        }
    }
    out.color = unpack4x8unorm(rgba) * (255.0 / 128.0);
#endif
#ifndef RERAC_FAST_WORLD_MIPS
    out.depth = -position_world_to_view(world).z * 1024.0;
#endif
    out.fog = f32(lod.x >> 8u) / 255.0;
    out.k = f32(bitcast<i32>(v.info) >> 20u) / 16.0;
#ifdef RERAC_FAST_WORLD_MIPS
    // GS nearest mip is floor(log2(z/n) + K + 0.5). Scale Z by the
    // flat factor once per vertex, then read the float exponent in the fragment.
    out.k = exp2(clamp(out.k, -32.0, 32.0) + 0.5) * (1024.0 / params.misc.x);
#endif
    out.tint = select(0u, vlod, params.misc.z > 0.5);
#ifdef RERAC_GLES
    // Cancel perspective interpolation for the GS screen-space attributes.
    out.color *= out.position.w;
#endif
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
#ifdef RERAC_FAST_WORLD_COLOUR
    return max(lo, c * (c * (c * 0.305306 + 0.682171) + 0.012523));
#else
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
#endif
}

@fragment
fn fragment(raw: TieVertexOutput) -> @location(0) vec4<f32> {
    var in = raw;
#ifdef RERAC_GLES
    // Fragment position.w is reciprocal clip w, not vertex clip w.
    in.color *= raw.position.w;
#endif
    let duv = vec4<f32>(dpdx(in.uv), dpdy(in.uv));
#ifdef RERAC_TIE_TEXTURE_ARRAY
    let metadata = in.metadata;
#else
    let metadata = 0u;
#endif
#ifdef RERAC_FAST_WORLD_MIPS
    let level = f32(i32(bitcast<u32>(in.k / raw.position.w) >> 23u) - 127);
#else
    let level = log2(in.depth / params.misc.x) + in.k;
#endif
    let t = sample_world(in.uv, level, params.misc.y, duv, metadata);
    var rgb = min(t.rgb * in.color.rgb, vec3<f32>(1.0));
    if (fog.color.w > 0.5) {
        rgb = mix(fog.color.rgb, rgb, in.fog);
    }
    if (in.tint == 1u) { rgb = mix(rgb, vec3<f32>(1.0, 0.0, 0.0), 0.5); }
    if (in.tint == 2u) { rgb = mix(rgb, vec3<f32>(0.0, 0.2, 1.0), 0.5); }
#ifdef RERAC_WORLD_OPAQUE
    return vec4<f32>(srgb_to_linear(rgb), 1.0);
#else
    let a_s = min(floor(round(t.a * 255.0) * round(in.color.a * 128.0) / 128.0), 255.0);
    // GS TEST_1 alpha test (ATST GEQUAL AREF, AFAIL RGB_ONLY): which half of the split this draw is (gs_state.rs).
#ifdef GS_ATEST_PASS
    if (a_s < f32(#{GS_AREF})) { discard; }
#endif
#ifdef GS_ATEST_FAIL
    if (a_s >= f32(#{GS_AREF})) { discard; }
#endif
    return vec4<f32>(srgb_to_linear(rgb), a_s / 128.0);
#endif
}
