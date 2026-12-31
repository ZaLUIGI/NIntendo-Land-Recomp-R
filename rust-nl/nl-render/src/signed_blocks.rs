//! Signed BC4 and BC5, which SDL has no formats for, unpacked to signed bytes.

use crate::api::NlTextureLevel;
use crate::renderer::slice;
use crate::sdl;
use nl_surface::Texture;

const BLOCK: usize = 8;

/// Unpacks signed BC4/BC5 levels in place and returns the GPU format to upload as.
pub fn unpack_texture(texture: &mut Texture) -> Option<i32> {
    let (gpu_format, channels) = unpacked_format(texture.format as u32)?;
    for level in &mut texture.levels {
        level.data = unpack(&level.data, level.width, level.height, channels);
        level.row_bytes = level.width * channels as u32;
        level.rows = level.height;
    }
    Some(gpu_format)
}

/// The format to unpack to and its channel count, for formats that need it.
pub fn unpacked_format(format: u32) -> Option<(i32, usize)> {
    match format {
        47 => Some((sdl::FORMAT_R8_SNORM, 1)),
        49 => Some((sdl::FORMAT_RG8_SNORM, 2)),
        _ => None,
    }
}

#[inline(always)]
fn div_round_sym(num: i32, mult: i32, half: i32) -> u8 {
    let sign = num >> 31;
    let abs = (num ^ sign) - sign;
    let q = ((abs + half) * mult) >> 16;
    ((q ^ sign) - sign) as i8 as u8
}

/// The eight values a block chooses from.
#[inline(always)]
fn palette(first: i8, second: i8) -> [u8; 8] {
    let (a, b) = (i32::from(first.max(-127)), i32::from(second.max(-127)));
    let mut values = [
        a as i8 as u8,
        b as i8 as u8,
        0,
        0,
        0,
        0,
        (-127i8) as u8,
        127,
    ];
    if a > b {
        values[2] = div_round_sym(a * 6 + b, 9363, 3);
        values[3] = div_round_sym(a * 5 + b * 2, 9363, 3);
        values[4] = div_round_sym(a * 4 + b * 3, 9363, 3);
        values[5] = div_round_sym(a * 3 + b * 4, 9363, 3);
        values[6] = div_round_sym(a * 2 + b * 5, 9363, 3);
        values[7] = div_round_sym(a + b * 6, 9363, 3);
    } else {
        values[2] = div_round_sym(a * 4 + b, 13108, 2);
        values[3] = div_round_sym(a * 3 + b * 2, 13108, 2);
        values[4] = div_round_sym(a * 2 + b * 3, 13108, 2);
        values[5] = div_round_sym(a + b * 4, 13108, 2);
    }
    values
}

#[inline(always)]
fn decode_block(block: [u8; BLOCK]) -> ([u8; 8], u64) {
    let values = palette(block[0] as i8, block[1] as i8);
    let choices = u64::from_le_bytes(block) >> 16;
    (values, choices)
}

fn unpack_one(blocks: &[u8], texels: &mut [u8], width: usize, height: usize) {
    let columns = width.div_ceil(4);
    let mut idx = 0;
    for (row, chunk) in texels.chunks_mut(width * 4).enumerate() {
        let top = row * 4;
        let full_y = top + 4 <= height;
        let rows_here = (height - top).min(4);
        for bx in 0..columns {
            let left = bx * 4;
            let (values, choices) = decode_block(blocks[idx..idx + BLOCK].try_into().unwrap());
            idx += BLOCK;
            if full_y && left + 4 <= width {
                let mut shift = 0;
                for dy in 0..4 {
                    let row = dy * width + left;
                    let dst = &mut chunk[row..row + 4];
                    dst[0] = values[(choices >> shift & 7) as usize];
                    dst[1] = values[(choices >> (shift + 3) & 7) as usize];
                    dst[2] = values[(choices >> (shift + 6) & 7) as usize];
                    dst[3] = values[(choices >> (shift + 9) & 7) as usize];
                    shift += 12;
                }
            } else {
                for dy in 0..rows_here {
                    for dx in 0..4.min(width - left) {
                        let texel = dy * 4 + dx;
                        chunk[dy * width + left + dx] =
                            values[(choices >> (3 * texel) & 7) as usize];
                    }
                }
            }
        }
    }
}

fn unpack_two(blocks: &[u8], texels: &mut [u8], width: usize, height: usize) {
    let columns = width.div_ceil(4);
    let mut idx = 0;
    for (row, chunk) in texels.chunks_mut(width * 8).enumerate() {
        let top = row * 4;
        let full_y = top + 4 <= height;
        let rows_here = (height - top).min(4);
        for bx in 0..columns {
            let left = bx * 4;
            let (r_vals, r_bits) = decode_block(blocks[idx..idx + BLOCK].try_into().unwrap());
            let (g_vals, g_bits) =
                decode_block(blocks[idx + BLOCK..idx + BLOCK * 2].try_into().unwrap());
            idx += BLOCK * 2;
            if full_y && left + 4 <= width {
                let mut shift = 0;
                for dy in 0..4 {
                    let row = (dy * width + left) * 2;
                    let dst = &mut chunk[row..row + 8];
                    dst[0] = r_vals[(r_bits >> shift & 7) as usize];
                    dst[1] = g_vals[(g_bits >> shift & 7) as usize];
                    dst[2] = r_vals[(r_bits >> (shift + 3) & 7) as usize];
                    dst[3] = g_vals[(g_bits >> (shift + 3) & 7) as usize];
                    dst[4] = r_vals[(r_bits >> (shift + 6) & 7) as usize];
                    dst[5] = g_vals[(g_bits >> (shift + 6) & 7) as usize];
                    dst[6] = r_vals[(r_bits >> (shift + 9) & 7) as usize];
                    dst[7] = g_vals[(g_bits >> (shift + 9) & 7) as usize];
                    shift += 12;
                }
            } else {
                for dy in 0..rows_here {
                    for dx in 0..4.min(width - left) {
                        let shift = 3 * (dy * 4 + dx);
                        let at = (dy * width + left + dx) * 2;
                        chunk[at] = r_vals[(r_bits >> shift & 7) as usize];
                        chunk[at + 1] = g_vals[(g_bits >> shift & 7) as usize];
                    }
                }
            }
        }
    }
}

/// Unpacks pictures stored one after the other.
pub fn unpack(blocks: &[u8], width: u32, height: u32, channels: usize) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let columns = width.div_ceil(4);
    let block_rows = height.div_ceil(4);
    let picture = columns * block_rows * BLOCK * channels;
    let plane_bytes = width * height * channels;
    let layers = blocks.len() / picture;
    let mut out = vec![0u8; plane_bytes * layers];
    for (src, dst) in blocks
        .chunks_exact(picture)
        .zip(out.chunks_exact_mut(plane_bytes))
    {
        match channels {
            1 => unpack_one(src, dst, width, height),
            2 => unpack_two(src, dst, width, height),
            _ => {
                for (number, block) in src.as_chunks::<BLOCK>().0.iter().enumerate() {
                    let channel = number % channels;
                    let (left, top) = (
                        number / channels % columns * 4,
                        number / channels / columns * 4,
                    );
                    let (values, choices) = decode_block(*block);
                    for texel in 0..16 {
                        let (x, y) = (left + (texel & 3), top + (texel >> 2));
                        if x < width && y < height {
                            dst[(y * width + x) * channels + channel] =
                                values[(choices >> (3 * texel) & 7) as usize];
                        }
                    }
                }
            }
        }
    }
    out
}

/// Unpacks every level. The bytes stay in the first list; the second points
/// into it.
///
/// # Safety
/// The levels' data must be readable.
pub unsafe fn unpack_levels(
    levels: &[NlTextureLevel],
    channels: usize,
) -> (Vec<Vec<u8>>, Vec<NlTextureLevel>) {
    let bytes: Vec<Vec<u8>> = levels
        .iter()
        .map(|l| {
            unpack(
                unsafe { slice(l.data, l.length) },
                l.width,
                l.height,
                channels,
            )
        })
        .collect();
    let unpacked = levels
        .iter()
        .zip(&bytes)
        .map(|(level, bytes)| NlTextureLevel {
            width: level.width,
            height: level.height,
            data: bytes.as_ptr(),
            length: bytes.len(),
        })
        .collect();
    (bytes, unpacked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_values_are_mixed_in_sevenths_or_fifths() {
        let pal = |a, b| palette(a, b).map(|v| v as i8);
        assert_eq!(pal(70, 0), [70, 0, 60, 50, 40, 30, 20, 10]);
        assert_eq!(pal(-50, 50), [-50, 50, -30, -10, 10, 30, -127, 127]);
        assert_eq!(pal(-128, 0)[0], -127);
        for first in i8::MIN..=i8::MAX {
            for second in i8::MIN..=i8::MAX {
                let (a, b) = (i32::from(first.max(-127)), i32::from(second.max(-127)));
                let mut expected = [a as i8, b as i8, 0, 0, 0, 0, -127, 127];
                let steps = if a > b { 7 } else { 5 };
                for step in 1..steps {
                    expected[step as usize + 1] =
                        ((a * (steps - step) + b * step) as f32 / steps as f32).round() as i8;
                }
                assert_eq!(pal(first, second), expected, "({first}, {second})");
            }
        }
    }

    #[test]
    fn channels_of_a_small_level_are_interleaved() {
        // Every texel takes the first value, but the second takes the other.
        let red = [10, 5, 0b001_000, 0, 0, 0, 0, 0];
        let green = [(-20i8) as u8, 7, 0, 0, 0, 0, 0, 0];
        let texels = unpack(&[red, green].concat(), 2, 1, 2);
        assert_eq!(texels, [10, -20i8 as u8, 5, -20i8 as u8]);
    }

    #[test]
    fn layers_follow_each_other() {
        let layer = |value| [value, value, 0, 0, 0, 0, 0, 0];
        let texels = unpack(&[layer(1), layer(2)].concat(), 1, 1, 1);
        assert_eq!(texels, [1, 2]);
    }
}
