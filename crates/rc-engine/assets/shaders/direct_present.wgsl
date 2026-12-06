#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

@group(0) @binding(0) var frame_texture: texture_2d<f32>;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let position = vec2<i32>(in.uv * vec2<f32>(textureDimensions(frame_texture)));
    let color = textureLoad(frame_texture, position, 0).rgb;
    // Lift low and middle tones for the handheld display, keeping black and white fixed.
    let lifted = color + 0.65 * sqrt(max(color, vec3<f32>(0.0))) * (1.0 - color);
    return vec4<f32>(lifted, 1.0);
}
