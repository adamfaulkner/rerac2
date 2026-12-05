// The quad's corners are already in world space.
#import bevy_pbr::view_transformations::position_world_to_clip

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var screen_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var screen_sampler: sampler;

struct ScreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>) -> ScreenVertexOutput {
    return ScreenVertexOutput(position_world_to_clip(position), uv);
}

@fragment
fn fragment(in: ScreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(screen_texture, screen_sampler, in.uv).rgb, 1.0);
}
