// Exact byte-addressed data on GLES implementations without vertex SSBOs.
// Pixel zero stores the original byte length. Payload starts at pixel one.
#define_import_path rerac::vertex_data

fn data_words(data: texture_2d<u32>) -> u32 {
    return textureLoad(data, vec2<i32>(0), 0).x / 4u;
}

fn data_pixel(data: texture_2d<u32>, pixel: u32) -> vec4<u32> {
    let width = textureDimensions(data).x;
    // CPU packing guarantees a power-of-two width, including tiny assets.
    return textureLoad(data, vec2<i32>(i32(pixel & (width - 1u)), i32(pixel >> firstLeadingBit(width))), 0);
}

// Payload indices exclude the header. The CPU upload clears incomplete words
// and all padding, so a physical bounds check also provides the logical zero
// value without a header fetch. Keep the addition after the capacity check.
fn data_payload_pixel(data: texture_2d<u32>, payload: u32) -> vec4<u32> {
    let extent = textureDimensions(data);
    if payload >= extent.x * extent.y - 1u { return vec4<u32>(0u); }
    let pixel = payload + 1u;
    return textureLoad(data, vec2<i32>(i32(pixel & (extent.x - 1u)), i32(pixel >> firstLeadingBit(extent.x))), 0);
}

fn data_u32(data: texture_2d<u32>, word: u32) -> u32 {
    let value = data_payload_pixel(data, word / 4u);
    return value[word % 4u];
}

fn data_vec2u(data: texture_2d<u32>, word: u32) -> vec2<u32> {
    let a = data_payload_pixel(data, word / 4u);
    switch word % 4u {
        case 0u: { return a.xy; }
        case 1u: { return a.yz; }
        case 2u: { return a.zw; }
        default: { return vec2<u32>(a.w, data_payload_pixel(data, word / 4u + 1u).x); }
    }
}

fn data_vec4u(data: texture_2d<u32>, word: u32) -> vec4<u32> {
    let count = data_words(data);
    if word >= count { return vec4<u32>(0u); }
    if count - word >= 4u {
        let a = data_pixel(data, 1u + word / 4u);
        if word % 4u == 0u { return a; }
        let b = data_pixel(data, 2u + word / 4u);
        switch word % 4u {
            case 1u: { return vec4<u32>(a.yzw, b.x); }
            case 2u: { return vec4<u32>(a.zw, b.xy); }
            default: { return vec4<u32>(a.w, b.xyz); }
        }
    }
    return vec4<u32>(data_u32(data, word), data_u32(data, word + 1u),
                     data_u32(data, word + 2u), data_u32(data, word + 3u));
}

fn data_f32(data: texture_2d<u32>, word: u32) -> f32 {
    return bitcast<f32>(data_u32(data, word));
}

fn data_vec2f(data: texture_2d<u32>, word: u32) -> vec2<f32> {
    return bitcast<vec2<f32>>(data_vec2u(data, word));
}

fn data_vec3f(data: texture_2d<u32>, word: u32) -> vec3<f32> {
    let a = data_payload_pixel(data, word / 4u);
    if word % 4u == 0u { return bitcast<vec3<f32>>(a.xyz); }
    if word % 4u == 1u { return bitcast<vec3<f32>>(a.yzw); }
    let b = data_payload_pixel(data, word / 4u + 1u);
    if word % 4u == 2u { return bitcast<vec3<f32>>(vec3<u32>(a.zw, b.x)); }
    return bitcast<vec3<f32>>(vec3<u32>(a.w, b.xy));
}

fn data_vec4f(data: texture_2d<u32>, word: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(data_vec4u(data, word));
}

fn data_mat4f(data: texture_2d<u32>, word: u32) -> mat4x4<f32> {
    let count = data_words(data);
    if word >= count { return mat4x4<f32>(); }
    if word % 4u == 0u && count - word >= 16u {
        let pixel = 1u + word / 4u;
        return mat4x4<f32>(bitcast<vec4<f32>>(data_pixel(data, pixel)),
            bitcast<vec4<f32>>(data_pixel(data, pixel + 1u)),
            bitcast<vec4<f32>>(data_pixel(data, pixel + 2u)),
            bitcast<vec4<f32>>(data_pixel(data, pixel + 3u)));
    }
    return mat4x4<f32>(data_vec4f(data, word), data_vec4f(data, word + 4u),
                      data_vec4f(data, word + 8u), data_vec4f(data, word + 12u));
}

// Record reads avoid fetching the byte-count header for every vec4. Packing
// zeroes every lane after the last complete u32, including an incomplete final
// word. Thus padding has exactly the general reader's logical zero value.
// The physical extent check remains explicit; no out-of-range texelFetch is
// issued. Unaligned records retain the general reader's cross-texel behavior.
fn data_record_vec4u(data: texture_2d<u32>, word: u32) -> vec4<u32> {
    if word % 4u != 0u { return data_vec4u(data, word); }
    return data_payload_pixel(data, word / 4u);
}

fn data_record_vec4f(data: texture_2d<u32>, word: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(data_record_vec4u(data, word));
}

fn data_record_mat4f(data: texture_2d<u32>, word: u32) -> mat4x4<f32> {
    // Physical textures cannot approach this address. Prevent the additions
    // below from wrapping an invalid address back into the valid payload.
    if word > 0xfffffff0u { return mat4x4<f32>(); }
    return mat4x4<f32>(data_record_vec4f(data, word), data_record_vec4f(data, word + 4u),
                      data_record_vec4f(data, word + 8u), data_record_vec4f(data, word + 12u));
}
