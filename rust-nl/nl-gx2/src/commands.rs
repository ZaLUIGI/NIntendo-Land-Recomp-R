//! GX2 command classification, captured struct sizes, and register decoders.

use crate::memory::{COLOR_BUFFER_BYTES, DEPTH_BUFFER_BYTES, SAMPLER_BYTES, TEXTURE_BYTES, bits};

const IMMEDIATE_PREFIXES: &[&str] = &[
    "GX2Init",
    "GX2Get",
    "GX2Calc",
    "GX2TempGet",
    "GX2GPUTimeToCPUTime",
];

const STRUCT_SIZES: &[(&str, u32)] = &[
    ("GX2SetPixelTexture", TEXTURE_BYTES),
    ("GX2SetVertexTexture", TEXTURE_BYTES),
    ("GX2SetGeometryTexture", TEXTURE_BYTES),
    ("GX2SetPixelSampler", SAMPLER_BYTES),
    ("GX2SetVertexSampler", SAMPLER_BYTES),
    ("GX2SetGeometrySampler", SAMPLER_BYTES),
    ("GX2SetColorBuffer", COLOR_BUFFER_BYTES),
    ("GX2SetColorBufferRegs", COLOR_BUFFER_BYTES),
    ("GX2SetDepthBuffer", DEPTH_BUFFER_BYTES),
    ("GX2SetAlphaTestReg", 0x08),
    ("GX2SetBlendConstantColorReg", 0x10),
    ("GX2SetBlendControlReg", 0x08),
    ("GX2SetColorControlReg", 0x04),
    ("GX2SetDepthStencilControlReg", 0x04),
    ("GX2SetPolygonControlReg", 0x04),
    ("GX2SetPolygonOffsetReg", 0x14),
];

pub fn is_gx2_gpu_command(symbol: &str) -> bool {
    !IMMEDIATE_PREFIXES
        .iter()
        .any(|prefix| symbol.starts_with(prefix))
        && symbol != "GX2BeginDisplayListEx"
        && symbol != "GX2EndDisplayList"
}

pub fn gx2_command_struct_size(symbol: &str) -> u32 {
    STRUCT_SIZES
        .iter()
        .find_map(|&(name, size)| (name == symbol).then_some(size))
        .unwrap_or(0)
}

pub const fn decode_alpha_test_reg(control: u32, reference: u32) -> [u32; 3] {
    [bits(control, 3, 1), bits(control, 0, 3), reference]
}

pub const fn decode_blend_control_reg(target: u32, value: u32) -> [u32; 8] {
    [
        target,
        bits(value, 0, 5),
        bits(value, 8, 5),
        bits(value, 5, 3),
        bits(value, 29, 1),
        bits(value, 16, 5),
        bits(value, 24, 5),
        bits(value, 21, 3),
    ]
}

pub const fn decode_color_control_reg(value: u32) -> [u32; 4] {
    let colors_enabled = bits(value, 4, 3) != 1;
    [
        bits(value, 16, 8),
        bits(value, 8, 8),
        bits(value, 1, 1),
        colors_enabled as u32,
    ]
}

pub const fn decode_depth_control_reg(value: u32) -> [u32; 13] {
    [
        bits(value, 1, 1),
        bits(value, 2, 1),
        bits(value, 4, 3),
        bits(value, 0, 1),
        bits(value, 7, 1),
        bits(value, 8, 3),
        bits(value, 14, 3),
        bits(value, 17, 3),
        bits(value, 11, 3),
        bits(value, 20, 3),
        bits(value, 26, 3),
        bits(value, 29, 3),
        bits(value, 23, 3),
    ]
}

pub const fn decode_polygon_control_reg(value: u32) -> [u32; 9] {
    [
        bits(value, 2, 1),
        bits(value, 0, 1),
        bits(value, 1, 1),
        bits(value, 3, 2),
        bits(value, 5, 3),
        bits(value, 8, 3),
        bits(value, 11, 1),
        bits(value, 12, 1),
        bits(value, 13, 1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_commands_exclude_immediate_and_display_list_brackets() {
        assert!(is_gx2_gpu_command("GX2DrawEx"));
        assert!(is_gx2_gpu_command("GX2SetBlendControlReg"));
        assert!(!is_gx2_gpu_command("GX2InitSampler"));
        assert!(!is_gx2_gpu_command("GX2GetLastFrame"));
        assert!(!is_gx2_gpu_command("GX2CalcTVSize"));
        assert!(!is_gx2_gpu_command("GX2TempGetGPUVersion"));
        assert!(!is_gx2_gpu_command("GX2GPUTimeToCPUTime"));
        assert!(!is_gx2_gpu_command("GX2BeginDisplayListEx"));
        assert!(!is_gx2_gpu_command("GX2EndDisplayList"));
    }

    #[test]
    fn struct_sizes_match_layout() {
        assert_eq!(gx2_command_struct_size("GX2SetPixelTexture"), 0x9C);
        assert_eq!(gx2_command_struct_size("GX2SetVertexSampler"), 0x0C);
        assert_eq!(gx2_command_struct_size("GX2SetDepthBuffer"), 0xAC);
        assert_eq!(gx2_command_struct_size("GX2SetPolygonOffsetReg"), 0x14);
        assert_eq!(gx2_command_struct_size("GX2DrawEx"), 0);
    }

    #[test]
    fn register_decoders_extract_expected_fields() {
        assert_eq!(
            decode_alpha_test_reg(0b1101, 0x3F00_0000),
            [1, 5, 0x3F00_0000]
        );
        assert_eq!(decode_color_control_reg(0x00CC_3312), [0xCC, 0x33, 1, 0]);
        assert_eq!(decode_color_control_reg(0x00CC_0000), [0xCC, 0x00, 0, 1]);
        assert_eq!(
            decode_blend_control_reg(
                2,
                (1 << 29) | (3 << 24) | (5 << 21) | (4 << 16) | (6 << 8) | (7 << 5) | 2
            ),
            [2, 2, 6, 7, 1, 4, 3, 5]
        );
    }
}
