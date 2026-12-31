//! Signed BC4 and BC5, which SDL has no formats for, unpacked to signed bytes.

use crate::api::NlTextureLevel;
use crate::renderer::slice;
use crate::sdl;

const BLOCK: usize = 8;

/// The format to unpack to and its channel count, for formats that need it.
pub fn unpacked_format(format: u32) -> Option<(i32, usize)> {
    match format {
        47 => Some((sdl::FORMAT_R8_SNORM, 1)),
        49 => Some((sdl::FORMAT_RG8_SNORM, 2)),
        _ => None,
    }
}

/// The eight values a block chooses from.
fn palette(first: i8, second: i8) -> [i8; 8] {
    let (a, b) = (i32::from(first.max(-127)), i32::from(second.max(-127)));
    let mut values = [a as i8, b as i8, 0, 0, 0, 0, -127, 127];
    let steps = if a > b { 7 } else { 5 };
    let half = steps / 2;
    for step in 1..steps {
        let num = a * (steps - step) + b * step;
        let rounded = if num >= 0 {
            (num + half) / steps
        } else {
            (num - half) / steps
        };
        values[step as usize + 1] = rounded as i8;
    }
    values
}

/// Unpacks pictures stored one after the other.
pub fn unpack(blocks: &[u8], width: u32, height: u32, channels: usize) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let columns = width.div_ceil(4);
    let picture = columns * height.div_ceil(4) * BLOCK * channels;
    let mut out = Vec::new();
    for blocks in blocks.chunks_exact(picture) {
        let start = out.len();
        out.resize(start + width * height * channels, 0);
        let texels = &mut out[start..];
        for (number, block) in blocks.as_chunks::<BLOCK>().0.iter().enumerate() {
            let channel = number % channels;
            let (left, top) = (
                number / channels % columns * 4,
                number / channels / columns * 4,
            );
            let values = palette(block[0] as i8, block[1] as i8);
            // Three bits a texel above the two end values.
            let choices = u64::from_le_bytes(*block) >> 16;
            if left + 4 <= width && top + 4 <= height {
                let mut shift = 0;
                for by in 0..4 {
                    let row = ((top + by) * width + left) * channels + channel;
                    for bx in 0..4 {
                        texels[row + bx * channels] = values[(choices >> shift & 7) as usize] as u8;
                        shift += 3;
                    }
                }
            } else {
                for texel in 0..16 {
                    let (x, y) = (left + texel % 4, top + texel / 4);
                    if x < width && y < height {
                        let value = values[(choices >> (3 * texel) & 7) as usize];
                        texels[(y * width + x) * channels + channel] = value as u8;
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
        assert_eq!(palette(70, 0), [70, 0, 60, 50, 40, 30, 20, 10]);
        assert_eq!(palette(-50, 50), [-50, 50, -30, -10, 10, 30, -127, 127]);
        assert_eq!(palette(-128, 0)[0], -127);
        for first in i8::MIN..=i8::MAX {
            for second in i8::MIN..=i8::MAX {
                let (a, b) = (i32::from(first.max(-127)), i32::from(second.max(-127)));
                let mut expected = [a as i8, b as i8, 0, 0, 0, 0, -127, 127];
                let steps = if a > b { 7 } else { 5 };
                for step in 1..steps {
                    expected[step as usize + 1] =
                        ((a * (steps - step) + b * step) as f32 / steps as f32).round() as i8;
                }
                assert_eq!(palette(first, second), expected, "({first}, {second})");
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
