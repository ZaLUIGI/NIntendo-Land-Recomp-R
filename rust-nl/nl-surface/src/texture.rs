//! Reads the picture of a surface out of its tiles.

use crate::format::{
    Conversion, HostFormat, Rule, block_side, convert, element_bits, rule, unsupported,
};
use crate::layout::{Level, NlLayoutError, level_extent, levels};
use crate::surface::*;
use crate::tiling::NlTiling;

const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;
const TOO_SMALL: &str = "surface data is smaller than its layout";

/// One mip level: its layers, faces or depth slices one after another, each of
/// `rows` rows without gaps. A compressed format counts rows of blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureLevel {
    pub width: u32,
    pub height: u32,
    pub slices: u32,
    pub row_bytes: u32,
    pub rows: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub format: HostFormat,
    pub levels: Vec<TextureLevel>,
}

/// `image` and `mips` are the bytes at the surface's two pointers.
pub fn decode(surface: &NlSurface, image: &[u8], mips: &[u8]) -> Result<Texture, String> {
    let shape = &surface.description;
    if shape.dim > DIM_2D_ARRAY {
        return Err(explain(NlLayoutError::Dimension, shape));
    }
    let rule = rule(shape.format, shape.is_depth_buffer());
    let (Some(rule), Some(bits)) = (rule, element_bits(shape.format)) else {
        return Err(unsupported(shape.format));
    };
    if shape.dim == DIM_CUBE && !shape.depth.is_multiple_of(CUBE_FACES) {
        return Err("cube map without six faces each".into());
    }
    let stored = levels(shape).map_err(|error| explain(error, shape))?.1;
    if stored[0].pitch != surface.pitch {
        return Err("surface pitch does not match its layout".into());
    }
    let mip_swizzle = match stored.get(1) {
        Some(level) if level.tile_mode == TILE_2D_THIN => surface.mip_swizzle(),
        _ => 0,
    };
    let mut total = 0;
    let mut decoded = Vec::with_capacity(stored.len());
    for (number, level) in stored.iter().enumerate() {
        let (bytes, swizzle) = if number == 0 {
            (image, shape.swizzle)
        } else {
            (mips, mip_swizzle)
        };
        let start = level.offset as usize;
        let bytes = bytes
            .get(start..)
            .and_then(|rest| rest.get(..level.size as usize))
            .ok_or(TOO_SMALL)?;
        let mut picture = empty_level(shape, number as u32, rule.host_bytes(bits / 8));
        total += u64::from(picture.row_bytes) * u64::from(picture.rows) * u64::from(picture.slices);
        if total > MAX_DECODED_BYTES {
            return Err("texture is too large".into());
        }
        fill(
            &mut picture,
            &rule,
            &tiling(shape, level, bits, swizzle),
            bytes,
        )?;
        decoded.push(picture);
    }
    Ok(Texture {
        format: rule.host,
        levels: decoded,
    })
}

pub fn tiling(shape: &NlSurfaceShape, level: &Level, bits: u32, swizzle: u32) -> NlTiling {
    let mut tiling = NlTiling {
        tile_mode: level.tile_mode,
        bits,
        pitch: level.pitch,
        height: level.height,
        depth_order: shape.is_depth_buffer(),
        ..Default::default()
    };
    tiling.set_swizzle(swizzle);
    tiling
}

fn empty_level(shape: &NlSurfaceShape, level: u32, host_bytes: u32) -> TextureLevel {
    let (width, height, slices) = level_extent(shape, level);
    let side = block_side(shape.format);
    TextureLevel {
        width,
        height,
        slices,
        row_bytes: width.div_ceil(side) * host_bytes,
        rows: height.div_ceil(side),
        data: Vec::new(),
    }
}

fn fill_tiled_rows<const N: usize>(
    data: &mut [u8],
    bytes: &[u8],
    tiling: &NlTiling,
    row_bytes: usize,
    width: usize,
    slice: u32,
    is_macro: bool,
) -> Result<(), String> {
    for (y, row) in data.chunks_exact_mut(row_bytes).enumerate() {
        for (x, texel) in row
            .as_chunks_mut::<N>()
            .0
            .iter_mut()
            .enumerate()
            .take(width)
        {
            let offset = if is_macro {
                tiling.macro_offset(x as u32, y as u32, slice) as usize
            } else {
                tiling.micro_offset(x as u32, y as u32, slice) as usize
            };
            let element = bytes
                .get(offset..)
                .and_then(|rest| rest.get(..N))
                .ok_or(TOO_SMALL)?;
            texel.copy_from_slice(element);
        }
    }
    Ok(())
}

fn fill_copy_const<const N: usize>(
    level: &mut TextureLevel,
    tiling: &NlTiling,
    bytes: &[u8],
) -> Result<(), String> {
    let row_bytes = level.row_bytes as usize;
    let rows = level.rows as usize;
    let slices = level.slices as usize;
    let width = row_bytes / N;
    match tiling.tile_mode {
        TILE_LINEAR_ALIGNED | TILE_LINEAR_SPECIAL => {
            let pitch_bytes = tiling.pitch as usize * N;
            for slice in 0..slices {
                for y in 0..rows {
                    let src_start = (slice * tiling.height as usize + y) * pitch_bytes;
                    let src = bytes
                        .get(src_start..)
                        .and_then(|rest| rest.get(..row_bytes))
                        .ok_or(TOO_SMALL)?;
                    let dst_start = (slice * rows + y) * row_bytes;
                    level.data[dst_start..dst_start + row_bytes].copy_from_slice(src);
                }
            }
        }
        TILE_1D_THIN | TILE_1D_THICK | TILE_2D_THIN | TILE_2D_THICK => {
            let is_macro = matches!(tiling.tile_mode, TILE_2D_THIN | TILE_2D_THICK);
            for slice in 0..slices {
                let dst_start = slice * rows * row_bytes;
                let plane = &mut level.data[dst_start..dst_start + rows * row_bytes];
                fill_tiled_rows::<N>(
                    plane,
                    bytes,
                    tiling,
                    row_bytes,
                    width,
                    slice as u32,
                    is_macro,
                )?;
            }
        }
        _ => return Err(TOO_SMALL.into()),
    }
    Ok(())
}

fn fill(
    level: &mut TextureLevel,
    rule: &Rule,
    tiling: &NlTiling,
    bytes: &[u8],
) -> Result<(), String> {
    let element_bytes = tiling.bits as usize / 8;
    let host_bytes = rule.host_bytes(tiling.bits / 8) as usize;
    let row_bytes = level.row_bytes as usize;
    let rows = level.rows as usize;
    level.data = vec![0; row_bytes * rows * level.slices as usize];
    if rule.conversion == Conversion::Copy {
        match element_bytes {
            1 => return fill_copy_const::<1>(level, tiling, bytes),
            2 => return fill_copy_const::<2>(level, tiling, bytes),
            4 => return fill_copy_const::<4>(level, tiling, bytes),
            8 => return fill_copy_const::<8>(level, tiling, bytes),
            16 => return fill_copy_const::<16>(level, tiling, bytes),
            _ => {}
        }
    }
    for (index, row) in level.data.chunks_exact_mut(row_bytes).enumerate() {
        let (slice, y) = ((index / rows) as u32, (index % rows) as u32);
        for (x, texel) in row.chunks_exact_mut(host_bytes).enumerate() {
            let element = tiling
                .offset(x as u32, y, slice)
                .and_then(|offset| bytes.get(offset as usize..)?.get(..element_bytes))
                .ok_or(TOO_SMALL)?;
            if rule.conversion == Conversion::Copy {
                texel.copy_from_slice(element);
            } else {
                convert(rule.conversion, element, texel);
            }
        }
    }
    Ok(())
}

fn explain(error: NlLayoutError, shape: &NlSurfaceShape) -> String {
    match error {
        NlLayoutError::Dimension => format!("unsupported surface dimension {}", shape.dim),
        NlLayoutError::Format => unsupported(shape.format),
        NlLayoutError::Samples => "unsupported anti-aliased surface".into(),
        NlLayoutError::Overflow => "surface layout is out of range".into(),
        NlLayoutError::TileMode => {
            let mode = shape.tile_mode;
            format!("unsupported tile mode {mode} ({})", tile_mode_name(mode))
        }
    }
}

fn tile_mode_name(mode: u32) -> &'static str {
    match mode {
        TILE_DEFAULT => "default",
        5 => "2D thin 2",
        6 => "2D thin 4",
        8 => "2D thick, 2B",
        9 => "2B thin 1",
        10 => "2B thin 2",
        11 => "2B thin 4",
        12 => "2B thick",
        13 => "3D thin",
        14 => "3D thick",
        15 => "3B thin",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pictures::*;
    use HostFormat as H;

    const COLOR: u32 = 1;

    #[test]
    fn every_tiling_decodes_to_the_same_picture() {
        for swizzle in [0, 0x300, 0x500] {
            for tile_mode in [TILE_LINEAR_ALIGNED, TILE_1D_THIN, TILE_2D_THIN] {
                let shape = NlSurfaceShape {
                    tile_mode,
                    swizzle,
                    ..flat(64, 32, 0x1A)
                };
                check_picture(&Stored::new(shape, 0), 4);
            }
        }
    }

    #[test]
    fn mip_chains_use_each_levels_own_layout() {
        let micro = NlSurfaceShape {
            mip_levels: 5,
            tile_mode: TILE_1D_THIN,
            ..flat(16, 16, 0x1A)
        };
        let texture = check_picture(&Stored::new(micro, 0), 4);
        let sizes: Vec<_> = texture.levels.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, [(16, 16), (8, 8), (4, 4), (2, 2), (1, 1)]);
    }

    #[test]
    fn swizzle_reaches_the_levels_that_stay_2d() {
        // It is in the mip pointer, or the field names the first level
        // without it in its third byte.
        for (swizzle, in_pointer) in [(0x300, 0x300), (0x20300, 0)] {
            let shape = NlSurfaceShape {
                mip_levels: 4,
                tile_mode: TILE_2D_THIN,
                swizzle,
                ..flat(64, 64, 0x1A)
            };
            let stored = Stored::new(shape, in_pointer);
            let modes: Vec<_> = stored.levels.iter().map(|l| l.tile_mode).collect();
            assert_eq!(modes, [4, 4, 2, 2]);
            check_picture(&stored, 4);
        }
    }

    #[test]
    fn cubes_volumes_arrays_and_lines_keep_their_slices() {
        for (dim, depth, mip_levels, tile_mode, slices) in [
            (DIM_CUBE, 6, 1, TILE_LINEAR_ALIGNED, vec![6]),
            (DIM_CUBE, 12, 1, TILE_LINEAR_ALIGNED, vec![12]),
            (DIM_3D, 4, 3, TILE_LINEAR_ALIGNED, vec![4, 2, 1]),
            (DIM_3D, 8, 1, TILE_1D_THICK, vec![8]),
            (DIM_2D_ARRAY, 3, 1, TILE_1D_THIN, vec![3]),
            (DIM_1D, 1, 1, TILE_LINEAR_ALIGNED, vec![1]),
        ] {
            let shape = NlSurfaceShape {
                dim,
                depth,
                mip_levels,
                tile_mode,
                ..flat(8, if dim == DIM_1D { 1 } else { 8 }, 0x1A)
            };
            let texture = check_picture(&Stored::new(shape, 0), 4);
            let found: Vec<_> = texture.levels.iter().map(|l| l.slices).collect();
            assert_eq!(found, slices);
        }
    }

    #[test]
    fn compressed_blocks_are_untiled_and_left_alone() {
        for (format, host, bytes) in [
            (0x31, H::Bc1Unorm, 8),
            (0x431, H::Bc1Srgb, 8),
            (0x32, H::Bc2Unorm, 16),
            (0x432, H::Bc2Srgb, 16),
            (0x33, H::Bc3Unorm, 16),
            (0x433, H::Bc3Srgb, 16),
            (0x34, H::Bc4Unorm, 8),
            (0x234, H::Bc4Snorm, 8),
            (0x35, H::Bc5Unorm, 16),
            (0x235, H::Bc5Snorm, 16),
        ] {
            let shape = NlSurfaceShape {
                mip_levels: 3,
                tile_mode: TILE_1D_THIN,
                ..flat(16, 16, format)
            };
            let texture = check_picture(&Stored::new(shape, 0), bytes);
            assert_eq!(texture.format, host);
            let rows: Vec<_> = texture
                .levels
                .iter()
                .map(|l| (l.rows, l.row_bytes))
                .collect();
            assert_eq!(rows, [(4, 4 * bytes), (2, 2 * bytes), (1, bytes)]);
        }
    }

    fn decode_pixel(format: u32, usage: u32, element: &[u8]) -> Texture {
        let shape = NlSurfaceShape {
            usage,
            ..flat(1, 1, format)
        };
        let mut stored = Stored::new(shape, 0);
        stored.image[..element.len()].copy_from_slice(element);
        stored.decode().unwrap()
    }

    #[test]
    fn plain_pixels_keep_their_bytes() {
        let bytes: Vec<u8> = (1..=16).collect();
        for (format, host, length) in [
            (0x01, H::R8Unorm, 1),
            (0x201, H::R8Snorm, 1),
            (0x101, H::R8Uint, 1),
            (0x301, H::R8Sint, 1),
            (0x07, H::Rg8Unorm, 2),
            (0x207, H::Rg8Snorm, 2),
            (0x107, H::Rg8Uint, 2),
            (0x307, H::Rg8Sint, 2),
            (0x1A, H::Rgba8Unorm, 4),
            (0x41A, H::Rgba8Srgb, 4),
            (0x21A, H::Rgba8Snorm, 4),
            (0x11A, H::Rgba8Uint, 4),
            (0x31A, H::Rgba8Sint, 4),
            (0x05, H::R16Unorm, 2),
            (0x205, H::R16Snorm, 2),
            (0x105, H::R16Uint, 2),
            (0x305, H::R16Sint, 2),
            (0x806, H::R16Float, 2),
            (0x0F, H::Rg16Unorm, 4),
            (0x20F, H::Rg16Snorm, 4),
            (0x10F, H::Rg16Uint, 4),
            (0x30F, H::Rg16Sint, 4),
            (0x810, H::Rg16Float, 4),
            (0x1F, H::Rgba16Unorm, 8),
            (0x21F, H::Rgba16Snorm, 8),
            (0x11F, H::Rgba16Uint, 8),
            (0x31F, H::Rgba16Sint, 8),
            (0x820, H::Rgba16Float, 8),
            (0xC20, H::Rgba16Float, 8),
            (0x10D, H::R32Uint, 4),
            (0x30D, H::R32Sint, 4),
            (0x80E, H::R32Float, 4),
            (0x11D, H::Rg32Uint, 8),
            (0x31D, H::Rg32Sint, 8),
            (0x81E, H::Rg32Float, 8),
            (0x122, H::Rgba32Uint, 16),
            (0x322, H::Rgba32Sint, 16),
            (0x823, H::Rgba32Float, 16),
            (0x816, H::Rg11B10Float, 4),
            (0x19, H::Rgb10A2Unorm, 4),
            (0x119, H::Rgb10A2Uint, 4),
        ] {
            let texture = decode_pixel(format, COLOR, &bytes[..length]);
            assert_eq!(texture.format, host);
            assert_eq!(texture.levels[0].data, &bytes[..length]);
        }
        for (format, host, length) in [
            (0x05, H::Depth16Unorm, 2),
            (0x80E, H::Depth32Float, 4),
            (0x11, H::Depth24Stencil8, 4),
            (0x81C, H::Depth32FloatStencil8, 8),
        ] {
            let texture = decode_pixel(format, USE_DEPTH_BUFFER, &bytes[..length]);
            assert_eq!(texture.format, host);
            assert_eq!(texture.levels[0].data, &bytes[..length]);
        }
    }

    #[test]
    fn packed_pixels_are_unpacked() {
        let signed = 0x1FFu32 | 0x200 << 10 | 1 << 20 | 3 << 30;
        let low_alpha = 3u32 | 1 << 2 | 2 << 12 | 3 << 22;
        let high_alpha = 1u32 | 2 << 10 | 3 << 20 | 3 << 30;
        for (format, element, host, expected) in [
            (
                0x219,
                signed.to_le_bytes().to_vec(),
                H::Rgba16Snorm,
                vec![0xFF, 0x7F, 0x01, 0x80, 0x40, 0x00, 0x01, 0x80],
            ),
            (
                0x1B,
                low_alpha.to_le_bytes().to_vec(),
                H::Rgb10A2Unorm,
                high_alpha.to_le_bytes().to_vec(),
            ),
            (
                0x08,
                vec![0xFF, 0x07],
                H::Rgba8Unorm,
                vec![255, 255, 0, 255],
            ),
            (0x0A, vec![0x1F, 0x80], H::Rgba8Unorm, vec![255, 0, 0, 255]),
            (0x0A, vec![0x1F, 0x00], H::Rgba8Unorm, vec![255, 0, 0, 0]),
            (0x0C, vec![0x00, 0xF8], H::Rgba8Unorm, vec![255, 0, 0, 0]),
            (0x0C, vec![0x01, 0xF8], H::Rgba8Unorm, vec![255, 0, 0, 255]),
            (0x0B, vec![0x0F, 0x5A], H::Rgba8Unorm, vec![255, 0, 170, 85]),
        ] {
            let texture = decode_pixel(format, COLOR, &element);
            assert_eq!(texture.format, host);
            assert_eq!(texture.levels[0].data, expected);
        }
    }

    #[test]
    fn unknown_surfaces_fail_with_their_names() {
        let base = flat(4, 4, 0x1A);
        for (shape, reason) in [
            (flat(4, 4, 0x02), "unsupported surface format 0x2 (R4_G4)"),
            (flat(4, 4, 0x419), "unsupported surface format 0x419"),
            (flat(4, 4, 0x11), "unsupported surface format 0x11"),
            (
                NlSurfaceShape {
                    usage: USE_DEPTH_BUFFER,
                    ..flat(4, 4, 0x811)
                },
                "0x811 (8_24",
            ),
            (
                NlSurfaceShape {
                    tile_mode: 5,
                    ..base
                },
                "tile mode 5 (2D thin 2)",
            ),
            (
                NlSurfaceShape {
                    tile_mode: 0,
                    ..base
                },
                "tile mode 0",
            ),
            (NlSurfaceShape { dim: 6, ..base }, "surface dimension 6"),
            (NlSurfaceShape { aa: 1, ..base }, "anti-aliased"),
            (
                NlSurfaceShape {
                    dim: DIM_CUBE,
                    depth: 8,
                    ..base
                },
                "without six faces",
            ),
        ] {
            let surface = NlSurface {
                description: shape,
                pitch: 64,
                ..Default::default()
            };
            let error = decode(&surface, &[0; 4096], &[]).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn data_that_does_not_fit_its_layout_is_refused() {
        let stored = Stored::new(flat(8, 8, 0x1A), 0);
        let short = &stored.image[..stored.image.len() - 4];
        let error = decode(&stored.surface, short, &[]).unwrap_err();
        assert!(error.contains("smaller than its layout"));
        let other_pitch = NlSurface {
            pitch: 99,
            ..stored.surface
        };
        let error = decode(&other_pitch, &stored.image, &[]).unwrap_err();
        assert!(error.contains("pitch"));
    }
}
