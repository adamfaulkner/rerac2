// Tfrag base pass: GS TFX = MODULATE, then GS fog (PRIM FGE = 1), no lighting.
//
// GS texture function MODULATE (TCC = 1): Cv = (Ct * Cf) >> 7, Av = (At * Af) >> 7, clamped to 0xff.
// The vertex colour attribute already carries rgba / 128 (0x80 = 1.0), so here out = tex * color.
// The texture's alpha channel holds the raw GS texel alpha (0..0x80, stored as byte / 255).
//
// Interpolation (PRIM 0x7c: IIP = 1 Gouraud, TME, FGE, ABE): the GS interpolates RGBA and F linearly in
// screen space and only ST perspective-correctly (divided by the interpolated Q). So `color` and `fog`
// are @interpolate(linear) (WGSL noperspective), `uv` keeps WGSL's default perspective interpolation.
//
// Alpha: the tfrag pass runs with ALPHA_1 = 0x8000000044 (A = Cs, B = Cd, C = As, D = Cd, FIX 0x80:
// Cout = ((Cs - Cd) * As >> 7) + Cd) and TEST_1 = 0x5360b (ATE, ATST = GEQUAL, AREF = 0x60,
// AFAIL = RGB_ONLY: a failing pixel still writes its blended RGB, only Z is not written).
// The fragment returns alpha = As / 128. A batch whose As is 0x80 everywhere is one opaque draw (the blend
// is then Cs); any other batch is two draws of the same mesh (gs_state.rs): GS_ATEST_PASS keeps As >= AREF
// (blended, Z written), GS_ATEST_FAIL keeps As < AREF (blended, no Z).
// The texture is Rgba8Unorm holding the raw display-encoded bytes the GS sees, so the product is
// computed in display space (as the GS does) and only then converted to linear for Bevy's sRGB
// view target, which re-encodes it to exactly the GS value.
//
// Fog (docs/plan/game_camera_fog.md): the VU1 tfrag program writes the F lane of XYZF2 as
// trunc(clamp(w + qw661.w, qw656.y, qw656.z)), where w is the projection's 4th output
// = camera depth (integer units) * slope. The GS interpolates F linearly in screen space and
// blends RGB only: C = FOGCOL + (C - FOGCOL) * F / 255 (F = 255: no fog).
//
// LOD (docs/formats/tfrag_rac1.md §3b; tfrag_render.rs / tfrag_lod.rs for the data): every strip list of every
// tfrag is in the mesh; `mode_word(tfrag)` is this frame's `TfragProc` decision (0 = culled, 2 = clipping path,
// else the VU1 MSCAL entry 6 / 8 / 0xa / 0xe / 0x10 / 0x14) and a vertex of another list is dropped. The rest
// replays the VU1 program for that entry:
//   L18 (modes 8, 0xa, 0xe) morphs LOD-01 positions, L17 (0xe, 0x10) LOD-0 positions (after L18, so LOD-0
//   vertices blend toward already-morphed LOD-01 parents in mode 0xe):
//     t.xy = clamp(w * qw66a.xy + qw66b.xy, 0, (0.5, 1))  = (u/2, 1 - u),  w = the vertex's own VU w
//     pos' = (P1 + P2) * t.x + pos * t.y,  col' = ftoi0((C1 + C2) * t.x + col * t.y)
//   The VU blends clip-space xyzw, which is affine in the world position, so blending world positions and
//   projecting afterwards is the same map. UVs do not morph.
//   L26 (mode 8, LOD-01) / L25 (mode 0xe, LOD-0): if both parents have w < qw66a.w (depth beyond D0 / D1),
//   the morphed position is not stored and the vertex-info entry is replaced by parent 1's (UV and position).
//   L48 / L47: the same collapse test for the "extra" entries (parent 1 from unk_indices_2), after the morph.
// w = depth * slope with the fog slope (negative), exactly the VU's w lane before the fog offset.
//
// Mip level (GS, TEX1 LCM = 0, L = 0): LOD = log2(1 / |Q|) + K with Q = qw656.x / w = n / z (z = camera depth
// in raw units, n = 32), so LOD = log2(z / 32) + K. MMIN = LINEAR_MIPMAP_NEAREST: level = round(LOD) clamped to
// 0..MXL (LOD < 0 is magnification, MMAG = LINEAR on level 0), bilinear inside the level. Q is interpolated
// perspective-correctly per pixel, so z is the exact per-pixel depth.
//
// Point lights (`LightTfrags`' point pass, crate::world_lights): when the tfrag's nibble list names any, every
// position slot the vertex reads gets them added to its baked RGBA (tfrag_lit below) before the morph
// blends, as VU1 reads the relit RGBA block. With an empty list (0xffff) nothing changes. The lists (one u32 per
// tfrag) and the bank (8 × 8 f32 as u32 bits) follow the draw modes in `modes`; a slot's normal is packed in its
// last word. (No bindings of their own: a changed material layout reorders draws and changes lightless frames.)

#import rerac::vertex_data::{data_record_vec4u, data_u32, data_vec2u, data_words}
#import bevy_pbr::view_transformations::{position_world_to_clip, position_world_to_view}
#import rerac::world_lights::{WorldLight, NO_LIGHTS}

struct TfragFog {
    // rgb = FOGCOL (display-encoded 0..1), w = 1 when fog is enabled.
    color: vec4<f32>,
    // (slope per integer unit of depth, offset qw661.w, lower clamp qw656.y, upper clamp qw656.z).
    params: vec4<f32>,
    // x: the texture option (crate::graphics; sample_world).
    tex_mode: vec4<f32>,
}

struct TfragLod {
    k666: vec4<f32>,
    k667: vec4<f32>,
    k668: vec4<f32>,
    k669: vec4<f32>,
    // x = VU w per raw unit of depth, y = 1: tint by LOD, z = near (32).
    misc: vec4<f32>,
    // y = MXL.
    tex: vec4<f32>,
}

struct Slot {
    pos: vec3<f32>,
    color: u32,
    p1: u32,
    p2: u32,
    // 0 none, 1 = written by a LOD-01 primary, 2 = by a LOD-0 primary.
    tier: u32,
    // The LightTfrags record's normal: azimuth | elevation << 8 | 1 << 16 (0: no record).
    normal: u32,
}

struct VInfo {
    uv: vec2<f32>,
    slot: u32,
    // 0 common, 1 LOD-01, 2 LOD-0 (collapse candidates).
    tier: u32,
    p1: u32,
    p2: u32,
}

#ifdef RERAC_TERRAIN_ARRAY
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var tex: texture_2d_array<f32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var tex: texture_2d<f32>;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var tex_sampler: sampler;
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> fog: TfragFog;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<storage, read> fog: TfragFog;
#endif
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> lod: TfragLod;
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var slots: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var<storage, read> slots: array<Slot>;
#endif
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var vinfos: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var<storage, read> vinfos: array<VInfo>;
#endif
#ifdef RERAC_VERTEX_DATA_TEXTURES
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var modes: texture_2d<u32>;
#else
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<storage, read> modes: array<u32>;
#endif

fn slot_at(i: u32) -> Slot {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    let o = i * 8u;
    let a = data_record_vec4u(slots, o);
    let b = data_record_vec4u(slots, o + 4u);
    return Slot(bitcast<vec3<f32>>(a.xyz), a.w, b.x, b.y, b.z, b.w);
#else
    return slots[i];
#endif
}

fn vinfo_at(i: u32) -> VInfo {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    let o = i * 6u;
    let a = data_record_vec4u(vinfos, o);
    let b = data_vec2u(vinfos, o + 4u);
    return VInfo(bitcast<vec2<f32>>(a.xy), a.z, a.w, b.x, b.y);
#else
    return vinfos[i];
#endif
}

fn mode_word(i: u32) -> u32 {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_u32(modes, i);
#else
    return modes[i];
#endif
}

fn mode_count() -> u32 {
#ifdef RERAC_VERTEX_DATA_TEXTURES
    return data_words(modes);
#else
    return arrayLength(&modes);
#endif
}

// The texture option (crate::graphics, `fog.tex_mode.x`): 0 Original = the GS level round(L) clamped to 0..MXL (one
// level, bilinear inside it); 1 Smooth = L unrounded, the two nearest levels blended by the sampler (no switch line);
// 2 Sharp = the GPU's own level from the UV footprint `duv` (dx, dy), anisotropic. The sampler's mip filter is linear:
// an integer level reads that level alone, as the GS does.
fn sample_world(uv: vec2<f32>, l: f32, mxl: f32, duv: vec4<f32>, layer: i32) -> vec4<f32> {
#ifdef RERAC_FAST_WORLD_MIPS
    return textureSampleLevel(tex, tex_sampler, uv, layer, clamp(l, 0.0, mxl));
#else
#ifdef RERAC_FIXED_TEXTURE_FILTER
    let mode = 0.0;
#else
    let mode = fog.tex_mode.x;
#endif
    if mode > 1.5 {
#ifdef RERAC_TERRAIN_ARRAY
        return textureSampleGrad(tex, tex_sampler, uv, layer, duv.xy, duv.zw);
#else
        return textureSampleGrad(tex, tex_sampler, uv, duv.xy, duv.zw);
#endif
    }
    let level = select(clamp(floor(l + 0.5), 0.0, mxl), clamp(l, 0.0, mxl), mode > 0.5);
#ifdef RERAC_TERRAIN_ARRAY
    return textureSampleLevel(tex, tex_sampler, uv, layer, level);
#else
    return textureSampleLevel(tex, tex_sampler, uv, level);
#endif
#endif
}

// `modes` = n draw modes, n nibble lists, then the bank.
fn tfrag_count() -> u32 { return (mode_count() - 64u) / 2u; }

// Bank slot k (0..7), read where it is needed: a copy of the whole bank per call (an 8-light local array indexed by a
// variable) made NVIDIA's Vulkan compiler take ~90 s per tfrag pipeline on a cold driver cache (G-REN-037: own() is
// inlined ~20 times per vertex through the LOD morphs).
fn bank_light(k: u32) -> WorldLight {
    let o = 2u * tfrag_count() + 8u * k;
    return WorldLight(
        bitcast<vec4<f32>>(vec4<u32>(mode_word(o), mode_word(o + 1u), mode_word(o + 2u), mode_word(o + 3u))),
        bitcast<vec4<f32>>(vec4<u32>(mode_word(o + 4u), mode_word(o + 5u), mode_word(o + 6u), mode_word(o + 7u))),
    );
}

// `LightTfrags`, point pass (crate::world_lights; after the directional one, on its packed result): per listed light
// whose radius reaches the vertex (r² − |P − L|² not negative), d = (−N)·(P − L)·(1 − dist/r)/dist, d = max(d, d·w),
// then rgba += floor(128 · (colour, w) · d) (all four lanes: the intensity also feeds alpha), rgb clamped at 255.
// `c0` = the vertex's baked bytes, `p` = its position, `n` = (N, 1 when the vertex has a light record).
fn tfrag_lit(list: u32, c0: vec4<f32>, p: vec3<f32>, n: vec4<f32>) -> vec4<f32> {
    if (n.w == 0.0) { return c0; }
    var c = round(c0);
    var l = list | 0xf0000u;
    loop {
        let i = l & 0xfu;
        if (i == 0xfu) { break; }
        l = l >> 4u;
        let light = bank_light(i & 7u);
        let v = p - light.pos.xyz;
        let d2 = dot(v, v);
        let r = light.pos.w;
        if (r * r - d2 < 0.0 || d2 <= 0.0) { continue; }
        let dist = sqrt(d2);
        var d = -dot(n.xyz, v) * ((1.0 - dist / r) / dist);
        d = max(d, d * light.col.w);
        let rgb = clamp(c.rgb + floor(128.0 * light.col.rgb * d), vec3<f32>(0.0), vec3<f32>(255.0));
        let a = c.a + floor(128.0 * light.col.w * d);
        c = vec4<f32>(rgb, a - 256.0 * floor(a / 256.0));
    }
    return c;
}

// N = (cos az · cos el, sin az · cos el, sin el) in game axes (256 steps per turn), in Bevy axes (x, z, −y);
// w = 1 when the slot has a light record.
fn slot_normal(p: u32) -> vec4<f32> {
    let a = f32(p & 0xffu) * (6.2831853 / 256.0);
    let e = f32((p >> 8u) & 0xffu) * (6.2831853 / 256.0);
    return vec4<f32>(cos(a) * cos(e), sin(e), -sin(a) * cos(e), f32((p >> 16u) & 1u));
}

// This vertex's tfrag's nibble list (set once per vertex, read by `own`).
var<private> point_list: u32 = 0xffffu;

struct TfragVertex {
    @location(0) position: vec3<f32>,
    // (global vertex-info index, tfrag index | strip list << 16 | TEX1 K (s12, 1/16 units) << 18)
    @location(1) tref: vec2<u32>,
#ifdef RERAC_FAST_TERRAIN
    @location(2) uv: vec2<f32>,
    @location(3) color: u32,
#endif
}

struct TfragVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Gouraud RGBA / 128, screen-space linear like the GS.
#ifdef RERAC_GLES
    @location(1) color: vec4<f32>,
#else
    @location(1) @interpolate(linear) color: vec4<f32>,
#endif
    // GS F / 255, screen-space linear like the GS.
#ifdef RERAC_GLES
    @location(2) fog: f32,
#else
    @location(2) @interpolate(linear) fog: f32,
#endif
    // Camera depth in raw units, perspective-correct (= n / Q per pixel).
#ifndef RERAC_FAST_WORLD_MIPS
    @location(3) depth: f32,
#endif
    // Debug tint: 0 none, 1 LOD 1, 2 LOD 2, 3 clipping path.
    @location(4) @interpolate(flat) tint: u32,
    // TEX1 K of the triangle's ad-gif, in mip levels.
    @location(5) @interpolate(flat) k: f32,
#ifdef RERAC_TERRAIN_ARRAY
    @location(6) @interpolate(flat) layer: i32,
#endif
}

// Position (world, game units) and colour (0..255) of a VU position slot.
struct Vtx {
    pos: vec3<f32>,
    col: vec4<f32>,
}

fn depth_raw(p: vec3<f32>) -> f32 {
    // Camera-space depth in the game's integer units (Bevy view space looks down -z, game units).
    return -position_world_to_view(p).z * 1024.0;
}

fn w_of(p: vec3<f32>) -> f32 { return depth_raw(p) * lod.misc.x; }

fn own(s: u32) -> Vtx {
    let sl = slot_at(s);
    let c = unpack4x8unorm(sl.color) * 255.0;
    if (point_list == NO_LIGHTS) { return Vtx(sl.pos, c); }
    return Vtx(sl.pos, tfrag_lit(point_list, c, sl.pos, slot_normal(sl.normal)));
}

fn blend(c: Vtx, p1: Vtx, p2: Vtx, t: vec2<f32>) -> Vtx {
    return Vtx((p1.pos + p2.pos) * t.x + c.pos * t.y, floor((p1.col + p2.col) * t.x + c.col * t.y));
}

// A common or LOD-01 slot after L18 / L26 in mode m.
fn value01(s: u32, m: u32) -> Vtx {
    let sl = slot_at(s);
    let c = own(s);
    if (sl.tier != 1u || !(m == 8u || m == 10u || m == 14u)) { return c; }
    let p1 = own(sl.p1);
    let p2 = own(sl.p2);
    if (m == 8u && w_of(p1.pos) < lod.k666.w && w_of(p2.pos) < lod.k666.w) { return c; }
    let t = clamp(w_of(c.pos) * lod.k666.xy + lod.k668.xy, vec2<f32>(0.0), vec2<f32>(0.5, 1.0));
    return blend(c, p1, p2, t);
}

// Any slot after all morph passes of mode m.
fn value(s: u32, m: u32) -> Vtx {
    let sl = slot_at(s);
    if (sl.tier != 2u) { return value01(s, m); }
    let c = own(s);
    if (!(m == 14u || m == 16u)) { return c; }
    let p1 = value01(sl.p1, m);
    let p2 = value01(sl.p2, m);
    if (m == 14u && w_of(p1.pos) < lod.k667.w && w_of(p2.pos) < lod.k667.w) { return c; }
    let t = clamp(w_of(c.pos) * lod.k667.xy + lod.k669.xy, vec2<f32>(0.0), vec2<f32>(0.5, 1.0));
    return blend(c, p1, p2, t);
}

@vertex
fn vertex(v: TfragVertex) -> TfragVertexOutput {
    var out: TfragVertexOutput;
#ifndef RERAC_TERRAIN_CPU_SELECTION
    let tf = v.tref.y & 0xffffu;
    let list = (v.tref.y >> 16u) & 3u;
    let m = mode_word(tf);
    // Strip list the mode draws: LOD 2 for MSCAL 6, LOD 1 for 8 / 0xa, LOD 0 otherwise (incl. the clip path).
    let mlist = select(select(0u, 1u, m == 8u || m == 10u), 2u, m == 6u);
    if (m == 0u || mlist != list) {
        // Not drawn this frame: all three vertices of the triangle land on one point outside the clip volume.
        out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
#endif
#ifdef RERAC_FAST_TERRAIN
    let r = Vtx(v.position, unpack4x8unorm(v.color) * 255.0);
    let uv = v.uv;
#else
    point_list = mode_word(tfrag_count() + tf) & 0xffffu;
    var e = vinfo_at(v.tref.x);
    if ((m == 8u && e.tier == 1u) || (m == 14u && e.tier == 2u)) {
        let thr = select(lod.k667.w, lod.k666.w, m == 8u);
        let pe = vinfo_at(e.p1);
        if (w_of(value(pe.slot, m).pos) < thr && w_of(value(e.p2, m).pos) < thr) { e = pe; }
    }
    let r = value(e.slot, m);
    let uv = e.uv;
#endif
    out.position = position_world_to_clip(r.pos);
    out.uv = uv;
    out.color = r.col / 128.0;
#ifdef RERAC_FAST_WORLD_MIPS
    let depth = out.position.w * 1024.0;
#else
    let depth = depth_raw(r.pos);
    out.depth = depth;
#endif
    // VU: w = depth * slope (the w row of the matrix), += qw661.w, min qw656.z, max qw656.y, ftoi4.
    let f = max(min(depth * fog.params.x + fog.params.y, fog.params.w), fog.params.z);
    out.fog = trunc(f) / 255.0;
    out.k = f32(bitcast<i32>(v.tref.y << 2u) >> 20u) / 16.0;
#ifdef RERAC_FAST_WORLD_MIPS
    out.k = exp2(clamp(out.k, -32.0, 32.0) + 0.5) * (1024.0 / lod.misc.z);
#endif
#ifndef RERAC_TERRAIN_CPU_SELECTION
    out.tint = select(0u, select(list, 3u, m == 2u), lod.misc.y > 0.5);
#endif
#ifdef RERAC_TERRAIN_ARRAY
#ifdef RERAC_FAST_TERRAIN
    out.layer = i32(v.tref.x);
#endif
#endif
#ifdef RERAC_GLES
    // Cancel perspective interpolation for the GS screen-space attributes.
    out.color *= out.position.w;
    out.fog *= out.position.w;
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
fn fragment(raw: TfragVertexOutput) -> @location(0) vec4<f32> {
    var in = raw;
#ifdef RERAC_GLES
    // Fragment position.w is reciprocal clip w, not vertex clip w.
    in.color *= raw.position.w;
    in.fog *= raw.position.w;
#endif
    let duv = vec4<f32>(dpdx(in.uv), dpdy(in.uv));
    // GS mip level: round(log2(z / n) + K), clamped to 0..MXL (or the texture option's level: sample_world).
#ifdef RERAC_TERRAIN_ARRAY
    let layer = in.layer;
#else
    let layer = 0;
#endif
#ifdef RERAC_FAST_WORLD_MIPS
    // Fragment position.w is 1 / camera depth for the game projection.
    let level = f32(i32(bitcast<u32>(in.k / raw.position.w) >> 23u) - 127);
#else
    let level = log2(in.depth / lod.misc.z) + in.k;
#endif
    let t = sample_world(in.uv, level, lod.tex.y, duv, layer);
    var rgb = min(t.rgb * in.color.rgb, vec3<f32>(1.0));
    if (fog.color.w > 0.5) {
        rgb = mix(fog.color.rgb, rgb, in.fog);
    }
    if (in.tint == 1u) { rgb = mix(rgb, vec3<f32>(1.0, 0.0, 0.0), 0.5); }
    if (in.tint == 2u) { rgb = mix(rgb, vec3<f32>(0.0, 0.2, 1.0), 0.5); }
    if (in.tint == 3u) { rgb = mix(rgb, vec3<f32>(0.0, 1.0, 0.0), 0.5); }
#ifdef RERAC_WORLD_OPAQUE
    return vec4<f32>(srgb_to_linear(rgb), 1.0);
#else
    // As = (At * Af) >> 7 in GS units (At raw 0..0x80, Af 0x80 = 1.0), clamped to 0xff; FGE leaves it alone.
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
