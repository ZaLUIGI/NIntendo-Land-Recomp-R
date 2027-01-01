//! The renderer's own shaders, next to the ones translated from the game. The
//! runtime in C++ passes its own copy, gx2_helper_shaders.h.

pub struct HelperShaders<'a> {
    pub swizzle_vertex: &'a [u8],
    pub swizzle_fragment: &'a [u8],
    pub block_fragment: &'a [u8],
    pub sharpen_fragment: &'a [u8],
    pub empty_fragment: &'a [u8],
}

/// A triangle over the whole target.
const SWIZZLE_VERTEX: &str = r#"#version 450
void main() {
    vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2);
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
"#;

/// Copies a texture with its channels picked by a uniform. Between the plain and
/// sRGB formats it undoes the hardware's conversion, which keeps the bytes.
const SWIZZLE_FRAGMENT: &str = r#"#version 450
layout(set = 2, binding = 0) uniform sampler2D source;
layout(std140, set = 3, binding = 0) uniform Pick {
    uvec4 select;
    vec4 size_and_level;
    bool to_srgb;
    bool from_srgb;
};
layout(location = 0) out vec4 color;

vec3 linear(vec3 c) {
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)),
               greaterThan(c, vec3(0.04045)));
}

vec3 encoded(vec3 c) {
    return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055,
               greaterThan(c, vec3(0.0031308)));
}

void main() {
    vec4 t = textureLod(source, gl_FragCoord.xy / size_and_level.xy,
                        size_and_level.z);
    if (to_srgb != from_srgb) {
        t.rgb = to_srgb ? linear(t.rgb) : encoded(t.rgb);
    }
    float from[6] = float[6](t.r, t.g, t.b, t.a, 0.0, 1.0);
    color = vec4(from[select.x], from[select.y], from[select.z],
                 from[select.w]);
}
"#;

/// Unpacks a texture whose texels each hold the bits of one block: BC3 in
/// 32-bit words, or BC1 in 16-bit ones.
const BLOCK_FRAGMENT: &str = r#"#version 450
layout(set = 2, binding = 0) uniform sampler2D source;
layout(std140, set = 3, binding = 0) uniform Pick {
    uvec4 select;
    vec4 size_and_level;
    bool srgb;
    bool bc1;
};
layout(location = 0) out vec4 color;

float alpha_at(uvec4 block, uint texel) {
    float first = float(block.x & 255u);
    float second = float((block.x >> 8) & 255u);
    uint bit = 16u + 3u * texel;
    uint code = bit < 32u ? (block.x >> bit) | (block.y << (32u - bit))
                          : block.y >> (bit - 32u);
    code &= 7u;
    if (code < 2u) {
        return (code == 0u ? first : second) / 255.0;
    }
    if (first > second) {
        return mix(first, second, float(code - 1u) / 7.0) / 255.0;
    }
    return code < 6u ? mix(first, second, float(code - 1u) / 5.0) / 255.0
                     : float(code - 6u);
}

vec3 unpack_565(uint c) {
    return vec3((c >> 11) & 31u, (c >> 5) & 63u, c & 31u) /
           vec3(31.0, 63.0, 31.0);
}

vec4 color_at(uvec4 block, uint texel) {
    uint first = block.z & 0xFFFFu;
    uint second = block.z >> 16;
    uint code = (block.w >> (2u * texel)) & 3u;
    bool cutout = bc1 && first <= second;
    if (cutout && code == 3u) {
        return vec4(0.0);
    }
    float weights[4] =
        float[4](0.0, 1.0, cutout ? 0.5 : 1.0 / 3.0, 2.0 / 3.0);
    vec3 rgb = mix(unpack_565(first), unpack_565(second), weights[code]);
    return vec4(rgb, bc1 ? 1.0 : alpha_at(block, texel));
}

vec3 linear(vec3 c) {
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)),
               greaterThan(c, vec3(0.04045)));
}

void main() {
    ivec2 at = ivec2(gl_FragCoord.xy);
    uvec4 block = floatBitsToUint(texelFetch(source, at / 4, 0));
    if (bc1) {
        block &= 0xFFFFu;
        block.zw = block.xz | (block.yw << 16);
    }
    vec4 t = color_at(block, uint((at.y & 3) * 4 + (at.x & 3)));
    // An sRGB target encodes what is written to it.
    t.rgb = srgb ? linear(t.rgb) : t.rgb;
    float from[6] = float[6](t.r, t.g, t.b, t.a, 0.0, 1.0);
    color = vec4(from[select.x], from[select.y], from[select.z],
                 from[select.w]);
}
"#;

/// Five-tap sharpening clamped to the neighbor range to prevent bright or dark
/// halos around sharp text and UI edges.
const SHARPEN_FRAGMENT: &str = r#"#version 450
layout(set = 2, binding = 0) uniform sampler2D source;
layout(std140, set = 3, binding = 0) uniform Sharpen {
    vec4 rect;
    vec4 params;
};
layout(location = 0) out vec4 color;

void main() {
    vec2 uv = (gl_FragCoord.xy - rect.xy) / rect.zw;
    vec2 step_uv = params.xy;
    vec4 center = texture(source, uv);
    vec3 north = texture(source, uv + vec2(0.0, -step_uv.y)).rgb;
    vec3 south = texture(source, uv + vec2(0.0, step_uv.y)).rgb;
    vec3 west = texture(source, uv + vec2(-step_uv.x, 0.0)).rgb;
    vec3 east = texture(source, uv + vec2(step_uv.x, 0.0)).rgb;
    vec3 avg = 0.25 * (north + south + west + east);
    vec3 lo = min(center.rgb, min(min(north, south), min(west, east)));
    vec3 hi = max(center.rgb, max(max(north, south), max(west, east)));
    vec3 sharpened = center.rgb + (center.rgb - avg) * params.z;
    color = vec4(clamp(sharpened, lo, hi), center.a);
}
"#;

const EMPTY_FRAGMENT: &str = "#version 450\nvoid main() {}\n";

/// The ones a title's own program uses.
pub const HELPER_SHADERS: HelperShaders<'static> = HelperShaders {
    swizzle_vertex: SWIZZLE_VERTEX.as_bytes(),
    swizzle_fragment: SWIZZLE_FRAGMENT.as_bytes(),
    block_fragment: BLOCK_FRAGMENT.as_bytes(),
    sharpen_fragment: SHARPEN_FRAGMENT.as_bytes(),
    empty_fragment: EMPTY_FRAGMENT.as_bytes(),
};
