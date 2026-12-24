//! Converts vertex data into the four words the hardware's fetch would leave
//! in a register.

use crate::fetch::NlVertexInput;

const NUMBER_INTEGER: u32 = 1;
const NUMBER_SCALED: u32 = 2;
const SWAP_PAIRS: u32 = 1;
const SWAP_FOURS: u32 = 2;
const SELECT_ONE: u32 = 5;
const LARGEST_ELEMENT: usize = 16;

pub struct Layout {
    /// Width of each component, from the lowest bit up.
    bits: &'static [u32],
    pub bytes: usize,
    is_float: bool,
}

pub fn format_layout(format: u32) -> Result<Layout, String> {
    let (bits, is_float): (&[u32], bool) = match format {
        0x01 => (&[8], false),
        0x02 => (&[4, 4], false),
        0x05 => (&[16], false),
        0x06 => (&[16], true),
        0x07 => (&[8, 8], false),
        0x0D => (&[32], false),
        0x0E => (&[32], true),
        0x0F => (&[16, 16], false),
        0x10 => (&[16, 16], true),
        0x16 => (&[11, 11, 10], true),
        0x19 => (&[10, 10, 10, 2], false),
        0x1A => (&[8, 8, 8, 8], false),
        0x1D => (&[32, 32], false),
        0x1E => (&[32, 32], true),
        0x1F => (&[16, 16, 16, 16], false),
        0x20 => (&[16, 16, 16, 16], true),
        0x22 => (&[32, 32, 32, 32], false),
        0x23 => (&[32, 32, 32, 32], true),
        0x2F => (&[32, 32, 32], false),
        0x30 => (&[32, 32, 32], true),
        _ => return Err(format!("unsupported vertex format {format}")),
    };
    Ok(Layout {
        bits,
        bytes: bits.iter().sum::<u32>() as usize / 8,
        is_float,
    })
}

/// Whether the shader gets integers rather than floats.
pub fn is_integer(input: &NlVertexInput) -> bool {
    input.num_format == NUMBER_INTEGER
        && format_layout(input.data_format).is_ok_and(|layout| !layout.is_float)
}

/// Converts the first `count` elements of `stream`. One that lies past the
/// end reads as zero.
pub fn convert(
    input: &NlVertexInput,
    stream: &[u8],
    stride: u32,
    count: u32,
) -> Result<Vec<u32>, String> {
    let layout = format_layout(input.data_format)?;
    if input.num_format > NUMBER_SCALED && !layout.is_float {
        let format = input.num_format;
        return Err(format!("unsupported vertex number format {format}"));
    }
    let group = match input.endian {
        0 => 1,
        SWAP_PAIRS => 2,
        SWAP_FOURS => 4,
        _ => 0,
    };
    if group == 0 || !layout.bytes.is_multiple_of(group) {
        return Err("vertex byte order does not fit the element".into());
    }
    let mut words = Vec::with_capacity(count as usize * 4);
    for number in 0..u64::from(count) {
        let start = (number * u64::from(stride) + u64::from(input.offset)) as usize;
        let mut element = [0; LARGEST_ELEMENT];
        let bytes = &mut element[..layout.bytes];
        if let Some(stored) = stream.get(start..start + layout.bytes) {
            bytes.copy_from_slice(stored);
        }
        for swapped in bytes.chunks_exact_mut(group) {
            swapped.reverse();
        }
        words.extend(select(&layout, input, u128::from_le_bytes(element)));
    }
    Ok(words)
}

fn select(layout: &Layout, input: &NlVertexInput, element: u128) -> [u32; 4] {
    let mut components = [0; 4];
    let mut shift = 0;
    for (component, &width) in components.iter_mut().zip(layout.bits) {
        let raw = (element >> shift) as u32 & (u32::MAX >> (32 - width));
        *component = if layout.is_float {
            float(raw, width)
        } else {
            number(raw, width, input)
        };
        shift += width;
    }
    let one = if input.num_format == NUMBER_INTEGER && !layout.is_float {
        1
    } else {
        1f32.to_bits()
    };
    input.select.map(|select| match select {
        0..=3 => components[select as usize],
        SELECT_ONE => one,
        _ => 0,
    })
}

fn number(raw: u32, width: u32, input: &NlVertexInput) -> u32 {
    let unused = 32 - width;
    let signed = (raw << unused) as i32 >> unused;
    let value = match (input.num_format, input.is_signed) {
        (NUMBER_INTEGER, true) => return signed as u32,
        (NUMBER_INTEGER, false) => return raw,
        (NUMBER_SCALED, true) => signed as f32,
        (NUMBER_SCALED, false) => raw as f32,
        (_, true) => {
            let top = f64::from(u32::MAX >> unused >> 1);
            (f64::from(signed) / top).max(-1.0) as f32
        }
        (_, false) => (f64::from(raw) / f64::from(u32::MAX >> unused)) as f32,
    };
    value.to_bits()
}

/// The 16-bit floats have a sign, those of 11 and 10 bits do not. All have
/// five bits of exponent.
fn float(raw: u32, width: u32) -> u32 {
    if width == 32 {
        return raw;
    }
    let mantissa_bits = if width == 16 { 10 } else { width - 5 };
    let mantissa = raw & ((1 << mantissa_bits) - 1);
    let exponent = (raw >> mantissa_bits) & 31;
    let power = |exponent: i32| 2f32.powi(exponent - 15 - mantissa_bits as i32);
    let magnitude = match exponent {
        0 => mantissa as f32 * power(1),
        31 if mantissa == 0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (mantissa | 1 << mantissa_bits) as f32 * power(exponent as i32),
    };
    let sign = if width == 16 { raw >> 15 << 31 } else { 0 };
    magnitude.to_bits() | sign
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::tests::input;

    const NUMBER_NORMALISED: u32 = 0;

    fn attribute(data_format: u32, num_format: u32, is_signed: bool) -> NlVertexInput {
        NlVertexInput {
            data_format,
            num_format,
            is_signed,
            ..input()
        }
    }

    fn words(input: &NlVertexInput, element: &[u8]) -> [u32; 4] {
        let stride = element.len() as u32;
        convert(input, element, stride, 1)
            .unwrap()
            .try_into()
            .unwrap()
    }

    fn floats(input: &NlVertexInput, element: &[u8]) -> [f32; 4] {
        words(input, element).map(f32::from_bits)
    }

    fn bytes<const N: usize>(values: &[[u8; N]]) -> Vec<u8> {
        values.concat()
    }

    #[test]
    fn whole_floats_pass_through() {
        let element = bytes(&[1.5f32, -2.0, 0.25, 8.0].map(f32::to_le_bytes));
        assert_eq!(floats(&input(), &element), [1.5, -2.0, 0.25, 8.0]);
        let mut three = attribute(0x30, NUMBER_SCALED, false);
        assert_eq!(floats(&three, &element), [1.5, -2.0, 0.25, 0.0]);
        three.select[3] = SELECT_ONE;
        assert_eq!(floats(&three, &element)[3], 1.0);
    }

    #[test]
    fn small_floats_widen_exactly() {
        let half = attribute(0x20, NUMBER_SCALED, false);
        let element = bytes(&[0x3C00u16, 0xC000, 0x3555, 0x7C00].map(u16::to_le_bytes));
        assert_eq!(
            floats(&half, &element),
            [1.0, -2.0, 0.333_251_95, f32::INFINITY]
        );
        let element = bytes(&[0x0001u16, 0x8000, 0xFC00, 0xFE00].map(u16::to_le_bytes));
        let found = floats(&half, &element);
        assert_eq!(found[..3], [2f32.powi(-24), 0.0, f32::NEG_INFINITY]);
        assert!(found[1].is_sign_negative() && found[3].is_nan());
        let packed = attribute(0x16, NUMBER_SCALED, false);
        let value = 15u32 << 6 | 16 << 6 << 11 | 14 << 5 << 22;
        assert_eq!(floats(&packed, &value.to_le_bytes()), [1.0, 2.0, 0.5, 0.0]);
    }

    #[test]
    fn bytes_follow_their_number_format() {
        let element = [0xFF, 0x80, 0x00, 0x7F];
        let format = |number, signed| attribute(0x1A, number, signed);
        let normalised = floats(&format(NUMBER_NORMALISED, false), &element);
        assert_eq!(normalised, [1.0, 128.0 / 255.0, 0.0, 127.0 / 255.0]);
        let normalised = floats(&format(NUMBER_NORMALISED, true), &element);
        assert_eq!(normalised, [-1.0 / 127.0, -1.0, 0.0, 1.0]);
        let integers = words(&format(NUMBER_INTEGER, false), &element);
        assert_eq!(integers, [0xFF, 0x80, 0, 0x7F]);
        let integers = words(&format(NUMBER_INTEGER, true), &element);
        assert_eq!(integers, [0xFFFF_FFFF, 0xFFFF_FF80, 0, 0x7F]);
        let scaled = floats(&format(NUMBER_SCALED, false), &element);
        assert_eq!(scaled, [255.0, 128.0, 0.0, 127.0]);
        let scaled = floats(&format(NUMBER_SCALED, true), &element);
        assert_eq!(scaled, [-1.0, -128.0, 0.0, 127.0]);
    }

    #[test]
    fn other_widths_are_read_from_the_low_bits_up() {
        let nibbles = attribute(0x02, NUMBER_INTEGER, false);
        assert_eq!(words(&nibbles, &[0xA5]), [5, 10, 0, 0]);
        let pair = attribute(0x0F, NUMBER_INTEGER, true);
        assert_eq!(
            words(&pair, &[0, 0x80, 0xFF, 0x7F]),
            [0xFFFF_8000, 0x7FFF, 0, 0]
        );
        let packed = 1023u32 | 512 << 10 | 1 << 20 | 3 << 30;
        let unsigned = attribute(0x19, NUMBER_INTEGER, false);
        assert_eq!(words(&unsigned, &packed.to_le_bytes()), [1023, 512, 1, 3]);
        let signed = attribute(0x19, NUMBER_NORMALISED, true);
        let found = floats(&signed, &packed.to_le_bytes());
        assert_eq!(found, [-1.0 / 511.0, -1.0, 1.0 / 511.0, -1.0]);
    }

    #[test]
    fn whole_words_keep_their_precision() {
        let element = bytes(&[u32::MAX, 0x8000_0000, 5, 0].map(u32::to_le_bytes));
        let integers = attribute(0x22, NUMBER_INTEGER, false);
        assert_eq!(words(&integers, &element), [u32::MAX, 0x8000_0000, 5, 0]);
        let normalised = attribute(0x22, NUMBER_NORMALISED, false);
        assert_eq!(floats(&normalised, &element)[..2], [1.0, 0.5]);
        let scaled = attribute(0x22, NUMBER_SCALED, true);
        assert_eq!(floats(&scaled, &element)[..2], [-1.0, -2_147_483_648.0]);
    }

    #[test]
    fn a_constant_one_has_the_type_of_the_format() {
        let mut pair = attribute(0x07, NUMBER_INTEGER, false);
        pair.select = [1, 0, SELECT_ONE, 4];
        assert_eq!(words(&pair, &[7, 9]), [9, 7, 1, 0]);
        pair.num_format = NUMBER_SCALED;
        assert_eq!(floats(&pair, &[7, 9]), [9.0, 7.0, 1.0, 0.0]);
    }

    #[test]
    fn bytes_are_swapped_in_groups() {
        let swapped = |format, endian| NlVertexInput {
            endian,
            ..attribute(format, NUMBER_INTEGER, false)
        };
        let float = swapped(0x0E, SWAP_FOURS);
        assert_eq!(floats(&float, &[0x3F, 0x80, 0, 0])[0], 1.0);
        let halves = words(&swapped(0x0F, SWAP_PAIRS), &[0x12, 0x34, 0x56, 0x78]);
        assert_eq!(halves[..2], [0x1234, 0x5678]);
        assert_eq!(
            words(&swapped(0x1A, SWAP_FOURS), &[1, 2, 3, 4]),
            [4, 3, 2, 1]
        );
        let wide = words(&swapped(0x1D, SWAP_FOURS), &[0, 0, 0, 1, 0, 0, 0, 2]);
        assert_eq!(wide[..2], [1, 2]);
        for endian in [SWAP_FOURS, 3] {
            let error = convert(&swapped(0x01, endian), &[1], 1, 1).unwrap_err();
            assert_eq!(error, "vertex byte order does not fit the element");
        }
    }

    #[test]
    fn elements_follow_the_stride_and_end_with_the_stream() {
        let mut short = attribute(0x05, NUMBER_INTEGER, false);
        short.offset = 2;
        let stream = [0, 0, 11, 0, 0, 0, 12, 0];
        let words = convert(&short, &stream, 4, 3).unwrap();
        let firsts: Vec<_> = words.iter().step_by(4).copied().collect();
        assert_eq!(firsts, [11, 12, 0]);
    }

    #[test]
    fn unknown_formats_are_refused() {
        let error = |input| convert(&input, &[0; 16], 16, 1).unwrap_err();
        assert_eq!(
            error(attribute(0x1B, 0, false)),
            "unsupported vertex format 27"
        );
        let fourth = attribute(0x01, 3, false);
        assert_eq!(error(fourth), "unsupported vertex number format 3");
        assert!(!is_integer(&attribute(0x0E, NUMBER_INTEGER, false)));
        assert!(is_integer(&attribute(0x0D, NUMBER_INTEGER, false)));
    }
}
