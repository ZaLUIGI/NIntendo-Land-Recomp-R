//! GX2 and runtime numbering turned into SDL's.

use crate::api::{NlBlend, NlSampler, NlStencilFace};
use crate::sdl;

/// The runtime's HostTextureFormat, turned into the format to upload it as.
pub fn host_format(format: u32) -> Option<i32> {
    use sdl::*;
    Some(match format {
        0 => FORMAT_R8,
        1 => FORMAT_R8_SNORM,
        4 => FORMAT_RG8,
        5 => FORMAT_RG8_SNORM,
        8 => FORMAT_RGBA8,
        9 => FORMAT_RGBA8_SRGB,
        10 => FORMAT_RGBA8_SNORM,
        13 | 50 => FORMAT_R16,
        14 => FORMAT_R16_SNORM,
        17 => FORMAT_R16F,
        18 => FORMAT_RG16,
        19 => FORMAT_RG16_SNORM,
        22 => FORMAT_RG16F,
        23 => FORMAT_RGBA16,
        24 => FORMAT_RGBA16_SNORM,
        27 => FORMAT_RGBA16F,
        30 | 51 => FORMAT_R32F,
        33 => FORMAT_RG32F,
        36 => FORMAT_RGBA32F,
        37 => FORMAT_R11G11B10F,
        38 => FORMAT_RGB10A2,
        40 => FORMAT_BC1,
        41 => FORMAT_BC1_SRGB,
        42 => FORMAT_BC2,
        43 => FORMAT_BC2_SRGB,
        44 => FORMAT_BC3,
        45 => FORMAT_BC3_SRGB,
        46 => FORMAT_BC4,
        48 => FORMAT_BC5,
        _ => return None,
    })
}

/// Compressed blocks the game can draw as texels.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blocks {
    Bc1,
    Bc3,
}

/// The blocks of a GX2 texture format and what they unpack to, when the
/// buffer at its address holds them as texels.
pub fn drawn_blocks(format: u32, buffer_format: i32) -> Option<(Blocks, i32)> {
    if buffer_format != sdl::FORMAT_RGBA32F {
        return None;
    }
    match format {
        0x031 => Some((Blocks::Bc1, sdl::FORMAT_RGBA8)),
        0x431 => Some((Blocks::Bc1, sdl::FORMAT_RGBA8_SRGB)),
        0x033 => Some((Blocks::Bc3, sdl::FORMAT_RGBA8)),
        0x433 => Some((Blocks::Bc3, sdl::FORMAT_RGBA8_SRGB)),
        _ => None,
    }
}

/// A GX2 colour buffer format. Of the integer ones only those that hold blocks
/// are supported: their shaders write the bits, which a 32-bit float keeps.
pub fn color_format(format: u32) -> Option<i32> {
    use sdl::*;
    Some(match format {
        0x001 => FORMAT_R8,
        0x005 => FORMAT_R16,
        0x806 => FORMAT_R16F,
        0x007 => FORMAT_RG8,
        0x008 | 0x00A | 0x00B | 0x01A => FORMAT_RGBA8,
        0x41A => FORMAT_RGBA8_SRGB,
        0x21A => FORMAT_RGBA8_SNORM,
        0x80E => FORMAT_R32F,
        0x00F => FORMAT_RG16,
        0x810 => FORMAT_RG16F,
        0x816 => FORMAT_R11G11B10F,
        0x019 => FORMAT_RGB10A2,
        0x01F => FORMAT_RGBA16,
        0x820 => FORMAT_RGBA16F,
        0x81E => FORMAT_RG32F,
        0x11F | 0x122 | 0x823 => FORMAT_RGBA32F,
        _ => return None,
    })
}

/// A GX2 depth buffer format; `has_d24` says whether the device has D24S8.
pub fn depth_format(format: u32, has_d24: bool) -> Option<i32> {
    use sdl::*;
    Some(match format {
        0x005 => FORMAT_D16,
        0x011 | 0x811 if has_d24 => FORMAT_D24S8,
        0x011 | 0x811 | 0x81C => FORMAT_D32FS8,
        0x80E => FORMAT_D32F,
        _ => return None,
    })
}

pub fn has_stencil(format: i32) -> bool {
    format == sdl::FORMAT_D24S8 || format == sdl::FORMAT_D32FS8
}

pub fn is_srgb(format: i32) -> bool {
    matches!(
        format,
        sdl::FORMAT_RGBA8_SRGB | sdl::FORMAT_BC1_SRGB | sdl::FORMAT_BC2_SRGB | sdl::FORMAT_BC3_SRGB
    )
}

/// The uncompressed format a rearranged copy of `format` is rendered into.
pub fn swizzled_format(format: i32) -> i32 {
    use sdl::*;
    match format {
        FORMAT_R8 | FORMAT_RG8 | FORMAT_RGBA8 | FORMAT_BC1 | FORMAT_BC2 | FORMAT_BC3
        | FORMAT_BC4 | FORMAT_BC5 => FORMAT_RGBA8,
        _ if is_srgb(format) => FORMAT_RGBA8_SRGB,
        _ => FORMAT_RGBA16F,
    }
}

fn channel_count(format: i32) -> usize {
    use sdl::*;
    match format {
        FORMAT_R8 | FORMAT_R8_SNORM | FORMAT_R16 | FORMAT_R16_SNORM | FORMAT_R16F | FORMAT_R32F
        | FORMAT_BC4 => 1,
        FORMAT_RG8 | FORMAT_RG8_SNORM | FORMAT_RG16 | FORMAT_RG16_SNORM | FORMAT_RG16F
        | FORMAT_RG32F | FORMAT_BC5 => 2,
        FORMAT_R11G11B10F => 3,
        _ => 4,
    }
}

/// Whether sampling `format` already gives what the component selects ask.
/// A missing colour channel samples as zero and a missing alpha as one.
pub fn select_is_identity(format: i32, select: [u8; 4]) -> bool {
    let channels = channel_count(format);
    select.iter().enumerate().all(|(i, &from)| {
        let from = usize::from(from);
        from == i || (i >= channels && from == if i == 3 { 5 } else { 4 })
    })
}

pub fn compare_op(value: u8) -> i32 {
    i32::from(value & 7) + 1
}

fn stencil_op(value: u8) -> i32 {
    i32::from(value & 7) + 1
}

pub fn stencil_face(face: &NlStencilFace) -> sdl::StencilOpState {
    sdl::StencilOpState {
        fail_op: stencil_op(face.fail),
        pass_op: stencil_op(face.pass),
        depth_fail_op: stencil_op(face.depth_fail),
        compare_op: compare_op(face.compare),
    }
}

/// SDL has no dual-source or constant-alpha factors, so the closest one stands
/// in for them.
fn blend_factor(value: u8) -> i32 {
    const FACTORS: [i32; 21] = [
        1, 2, 3, 4, 7, 8, 9, 10, 5, 6, 13, 7, 8, 11, 12, 3, 4, 7, 8, 11, 12,
    ];
    FACTORS.get(usize::from(value)).copied().unwrap_or(2)
}

fn blend_op(value: u8) -> i32 {
    // Add, subtract, minimum, maximum, reverse subtract.
    const OPS: [i32; 5] = [1, 2, 4, 5, 3];
    OPS.get(usize::from(value)).copied().unwrap_or(1)
}

pub fn blend_state(blend: &NlBlend) -> sdl::ColorTargetBlendState {
    sdl::ColorTargetBlendState {
        src_color_blendfactor: blend_factor(blend.color_source),
        dst_color_blendfactor: blend_factor(blend.color_destination),
        color_blend_op: blend_op(blend.color_op),
        src_alpha_blendfactor: blend_factor(blend.alpha_source),
        dst_alpha_blendfactor: blend_factor(blend.alpha_destination),
        alpha_blend_op: blend_op(blend.alpha_op),
        color_write_mask: blend.write_mask,
        enable_blend: blend.enabled,
        enable_color_write_mask: true,
        ..Default::default()
    }
}

/// Point, line and triangle lists.
pub fn primitive(topology: u8) -> i32 {
    match topology {
        0 => 4,
        1 => 2,
        _ => 0,
    }
}

/// Border modes have no counterpart and clamp to the edge.
fn address_mode(clamp: u8) -> i32 {
    match clamp {
        0 => sdl::ADDRESS_REPEAT,
        1 => sdl::ADDRESS_MIRROR,
        _ => sdl::ADDRESS_CLAMP,
    }
}

/// Applies user texture-filtering and anisotropic-filtering overrides while
/// leaving depth-comparison (shadow) samplers untouched.
pub fn override_sampler(
    mut sampler: NlSampler,
    anisotropy: u32,
    force_linear: bool,
    compare: bool,
) -> NlSampler {
    if compare {
        return sampler;
    }
    if anisotropy > sampler.max_anisotropy {
        sampler.max_anisotropy = anisotropy.clamp(1, 16);
    }
    if force_linear {
        sampler.min_linear = true;
        sampler.mag_linear = true;
    }
    sampler
}

pub fn sampler_info(sampler: &NlSampler, compare: bool) -> sdl::SamplerCreateInfo {
    let filter = |linear| {
        if linear {
            sdl::FILTER_LINEAR
        } else {
            sdl::FILTER_NEAREST
        }
    };
    let min_lod = sampler.min_lod.max(0.0);
    let max_lod = if sampler.mip_filter == 0 {
        min_lod
    } else {
        sampler.max_lod.max(min_lod)
    };
    sdl::SamplerCreateInfo {
        min_filter: filter(sampler.min_linear),
        mag_filter: filter(sampler.mag_linear),
        mipmap_mode: i32::from(sampler.mip_filter == 2),
        address_mode_u: address_mode(sampler.clamp[0]),
        address_mode_v: address_mode(sampler.clamp[1]),
        address_mode_w: address_mode(sampler.clamp[2]),
        mip_lod_bias: sampler.lod_bias.clamp(-15.0, 15.0),
        max_anisotropy: sampler.max_anisotropy.clamp(1, 16) as f32,
        compare_op: compare_op(sampler.compare),
        min_lod,
        max_lod,
        enable_anisotropy: sampler.max_anisotropy > 1,
        enable_compare: compare,
        padding1: 0,
        padding2: 0,
        props: 0,
    }
}

/// The part of the scissor that lies on a target of this size.
pub fn clip_scissor(scissor: [u32; 4], width: u32, height: u32) -> sdl::Rect {
    let x = scissor[0].min(width);
    let y = scissor[1].min(height);
    sdl::Rect {
        x: x as i32,
        y: y as i32,
        w: scissor[2].min(width - x) as i32,
        h: scissor[3].min(height - y) as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_that_change_nothing_are_identity() {
        assert!(select_is_identity(sdl::FORMAT_RGBA8, [0, 1, 2, 3]));
        assert!(select_is_identity(sdl::FORMAT_BC4, [0, 1, 2, 3]));
        assert!(select_is_identity(sdl::FORMAT_BC4, [0, 4, 4, 5]));
        assert!(!select_is_identity(sdl::FORMAT_BC4, [0, 0, 0, 0]));
        assert!(!select_is_identity(sdl::FORMAT_RGBA8, [2, 1, 0, 3]));
    }

    #[test]
    fn scissor_stays_on_the_target() {
        let rect = clip_scissor([10, 700, 16384, 16384], 1280, 720);
        assert_eq!((rect.x, rect.y, rect.w, rect.h), (10, 700, 1270, 20));
        assert_eq!(clip_scissor([2000, 0, 5, 5], 1280, 720).w, 0);
    }

    #[test]
    fn blend_numbering_follows_sdl() {
        let state = blend_state(&NlBlend {
            enabled: true,
            color_source: 4,
            color_destination: 5,
            color_op: 4,
            alpha_source: 1,
            ..Default::default()
        });
        assert_eq!(state.src_color_blendfactor, 7);
        assert_eq!(state.dst_color_blendfactor, 8);
        assert_eq!(state.color_blend_op, 3);
        assert_eq!(state.src_alpha_blendfactor, 2);
    }

    #[test]
    fn depth_formats_fall_back_without_d24() {
        assert_eq!(depth_format(0x011, true), Some(sdl::FORMAT_D24S8));
        assert_eq!(depth_format(0x011, false), Some(sdl::FORMAT_D32FS8));
        assert_eq!(depth_format(0x01A, true), None);
    }

    #[test]
    fn sampler_overrides_skip_shadow_compare() {
        let base = NlSampler {
            clamp: [0; 3],
            min_linear: false,
            mag_linear: false,
            mip_filter: 0,
            compare: 0,
            max_anisotropy: 1,
            min_lod: 0.0,
            max_lod: 0.0,
            lod_bias: 0.0,
        };
        let overridden = override_sampler(base, 16, true, false);
        assert_eq!(overridden.max_anisotropy, 16);
        assert!(overridden.min_linear && overridden.mag_linear);

        let shadow = override_sampler(base, 16, true, true);
        assert_eq!(shadow.max_anisotropy, 1);
        assert!(!shadow.min_linear && !shadow.mag_linear);
    }
}
