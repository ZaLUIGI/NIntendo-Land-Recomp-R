//! Pixel formats: their size in memory and what they become on a PC.

use HostFormat as H;

const HARDWARE_MASK: u32 = 0x3F;
const FLAGS_MASK: u32 = 0xF00;
const INTEGER: u32 = 0x100;
const SIGNED: u32 = 0x200;
const SRGB: u32 = 0x400;
const FLOAT: u32 = 0x800;
const BLOCK_SIDE: u32 = 4;

/// Texel layouts of a decoded texture. A texel is its channels in order, each
/// little-endian; a compressed format stays in its 4x4 blocks. The renderer
/// knows them by number.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub enum HostFormat {
    R8Unorm, R8Snorm, R8Uint, R8Sint,
    Rg8Unorm, Rg8Snorm, Rg8Uint, Rg8Sint,
    Rgba8Unorm, Rgba8Srgb, Rgba8Snorm, Rgba8Uint, Rgba8Sint,
    R16Unorm, R16Snorm, R16Uint, R16Sint, R16Float,
    Rg16Unorm, Rg16Snorm, Rg16Uint, Rg16Sint, Rg16Float,
    Rgba16Unorm, Rgba16Snorm, Rgba16Uint, Rgba16Sint, Rgba16Float,
    R32Uint, R32Sint, R32Float,
    Rg32Uint, Rg32Sint, Rg32Float,
    Rgba32Uint, Rgba32Sint, Rgba32Float,
    /// Red in the low 11 bits, then green, then blue in 10.
    Rg11B10Float,
    /// Red in the low 10 bits, alpha in the top 2.
    Rgb10A2Unorm, Rgb10A2Uint,
    Bc1Unorm, Bc1Srgb, Bc2Unorm, Bc2Srgb, Bc3Unorm, Bc3Srgb,
    Bc4Unorm, Bc4Snorm, Bc5Unorm, Bc5Snorm,
    Depth16Unorm, Depth32Float,
    /// Depth in the low 24 bits, stencil in the top 8.
    Depth24Stencil8,
    /// A float, then a word with the stencil in its low byte.
    Depth32FloatStencil8,
}

/// Bits of a pixel, or of a 4x4 block of a compressed format.
pub fn element_bits(format: u32) -> Option<u32> {
    match format & HARDWARE_MASK {
        0x01..=0x03 => Some(8),
        0x05..=0x0C => Some(16),
        0x0D..=0x1B => Some(32),
        0x1C..=0x20 | 0x31 | 0x34 => Some(64),
        0x22 | 0x23 | 0x32 | 0x33 | 0x35 => Some(128),
        _ => None,
    }
}

/// Pixels along one side of an element.
pub fn block_side(format: u32) -> u32 {
    match format & HARDWARE_MASK {
        0x31..=0x35 => BLOCK_SIDE,
        _ => 1,
    }
}

/// How a pixel gets into its host format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    Copy,
    Rgb565,
    Rgba1555,
    Rgba5551,
    Rgba4444,
    Alpha2InLowBits,
    Signed10Bit,
}

pub struct Rule {
    pub host: HostFormat,
    pub conversion: Conversion,
}

impl Rule {
    pub fn host_bytes(&self, element_bytes: u32) -> u32 {
        match self.conversion {
            Conversion::Copy => element_bytes,
            Conversion::Signed10Bit => 8,
            _ => 4,
        }
    }
}

pub fn rule(format: u32, depth_buffer: bool) -> Option<Rule> {
    let parts = (format & HARDWARE_MASK, format & FLAGS_MASK);
    if let Some(host) = depth_format(parts).filter(|_| depth_buffer) {
        return Some(Rule {
            host,
            conversion: Conversion::Copy,
        });
    }
    if let Some(host) = copied_format(parts) {
        return Some(Rule {
            host,
            conversion: Conversion::Copy,
        });
    }
    let (host, conversion) = match parts {
        (0x08, 0) => (H::Rgba8Unorm, Conversion::Rgb565),
        (0x0A, 0) => (H::Rgba8Unorm, Conversion::Rgba1555),
        (0x0B, 0) => (H::Rgba8Unorm, Conversion::Rgba4444),
        (0x0C, 0) => (H::Rgba8Unorm, Conversion::Rgba5551),
        (0x19, SIGNED) => (H::Rgba16Snorm, Conversion::Signed10Bit),
        (0x1B, 0) => (H::Rgb10A2Unorm, Conversion::Alpha2InLowBits),
        _ => return None,
    };
    Some(Rule { host, conversion })
}

fn depth_format(parts: (u32, u32)) -> Option<HostFormat> {
    Some(match parts {
        (0x05, 0) => H::Depth16Unorm,
        (0x0E, FLOAT) => H::Depth32Float,
        (0x11, 0) => H::Depth24Stencil8,
        (0x1C, FLOAT) => H::Depth32FloatStencil8,
        _ => return None,
    })
}

fn copied_format((hardware, flags): (u32, u32)) -> Option<HostFormat> {
    const SIGNED_INTEGER: u32 = INTEGER | SIGNED;
    const FLOAT_SRGB: u32 = FLOAT | SRGB;
    let by_sign = |formats: [HostFormat; 4]| match flags {
        0 => Some(formats[0]),
        SIGNED => Some(formats[1]),
        INTEGER => Some(formats[2]),
        SIGNED_INTEGER => Some(formats[3]),
        _ => None,
    };
    match (hardware, flags) {
        (0x01, _) => by_sign([H::R8Unorm, H::R8Snorm, H::R8Uint, H::R8Sint]),
        (0x05, _) => by_sign([H::R16Unorm, H::R16Snorm, H::R16Uint, H::R16Sint]),
        (0x06, FLOAT) => Some(H::R16Float),
        (0x07, _) => by_sign([H::Rg8Unorm, H::Rg8Snorm, H::Rg8Uint, H::Rg8Sint]),
        (0x0D, INTEGER) => Some(H::R32Uint),
        (0x0D, SIGNED_INTEGER) => Some(H::R32Sint),
        (0x0E, FLOAT) => Some(H::R32Float),
        (0x0F, _) => by_sign([H::Rg16Unorm, H::Rg16Snorm, H::Rg16Uint, H::Rg16Sint]),
        (0x10, FLOAT) => Some(H::Rg16Float),
        (0x16, FLOAT) => Some(H::Rg11B10Float),
        (0x19, 0) => Some(H::Rgb10A2Unorm),
        (0x19, INTEGER) => Some(H::Rgb10A2Uint),
        (0x1A, SRGB) => Some(H::Rgba8Srgb),
        (0x1A, _) => by_sign([H::Rgba8Unorm, H::Rgba8Snorm, H::Rgba8Uint, H::Rgba8Sint]),
        (0x1D, INTEGER) => Some(H::Rg32Uint),
        (0x1D, SIGNED_INTEGER) => Some(H::Rg32Sint),
        (0x1E, FLOAT) => Some(H::Rg32Float),
        (0x1F, _) => by_sign([H::Rgba16Unorm, H::Rgba16Snorm, H::Rgba16Uint, H::Rgba16Sint]),
        (0x20, FLOAT | FLOAT_SRGB) => Some(H::Rgba16Float),
        (0x22, INTEGER) => Some(H::Rgba32Uint),
        (0x22, SIGNED_INTEGER) => Some(H::Rgba32Sint),
        (0x23, FLOAT) => Some(H::Rgba32Float),
        (0x31, 0) => Some(H::Bc1Unorm),
        (0x31, SRGB) => Some(H::Bc1Srgb),
        (0x32, 0) => Some(H::Bc2Unorm),
        (0x32, SRGB) => Some(H::Bc2Srgb),
        (0x33, 0) => Some(H::Bc3Unorm),
        (0x33, SRGB) => Some(H::Bc3Srgb),
        (0x34, 0) => Some(H::Bc4Unorm),
        (0x34, SIGNED) => Some(H::Bc4Snorm),
        (0x35, 0) => Some(H::Bc5Unorm),
        (0x35, SIGNED) => Some(H::Bc5Snorm),
        _ => None,
    }
}

pub fn unsupported(format: u32) -> String {
    let name = match format & HARDWARE_MASK {
        0x02 => "R4_G4",
        0x03 => "3_3_2",
        0x09 => "6_5_5",
        0x11 => "8_24 (R24_X8, X24_G8 or D24_S8)",
        0x12 => "8_24 float",
        0x13 => "24_8",
        0x14 => "24_8 float",
        0x15 => "10_11_11",
        0x17 => "11_11_10",
        0x1C => "X24_8_32 (R32_X8 or D32_S8)",
        0x2F | 0x30 => "32_32_32",
        _ => "unknown",
    };
    format!("unsupported surface format 0x{format:X} ({name})")
}

/// Writes `element` to `texel`, which has the size of the host format.
pub fn convert(conversion: Conversion, element: &[u8], texel: &mut [u8]) {
    let short = || u32::from(u16::from_le_bytes([element[0], element[1]]));
    let word = || u32::from_le_bytes([element[0], element[1], element[2], element[3]]);
    match conversion {
        Conversion::Copy => texel.copy_from_slice(element),
        Conversion::Rgb565 => {
            let v = short();
            let green = (v >> 5) & 63;
            let green = (green << 2 | green >> 4) as u8;
            texel.copy_from_slice(&[from_5_bits(v), green, from_5_bits(v >> 11), 255]);
        }
        Conversion::Rgba1555 => {
            let v = short();
            let alpha = from_1_bit(v >> 15);
            let colors = [v, v >> 5, v >> 10].map(from_5_bits);
            texel.copy_from_slice(&[colors[0], colors[1], colors[2], alpha]);
        }
        Conversion::Rgba5551 => {
            let v = short();
            let colors = [v >> 11, v >> 6, v >> 1].map(from_5_bits);
            texel.copy_from_slice(&[colors[0], colors[1], colors[2], from_1_bit(v)]);
        }
        Conversion::Rgba4444 => {
            let v = short();
            texel.copy_from_slice(&[v, v >> 4, v >> 8, v >> 12].map(|c| (c & 15) as u8 * 17));
        }
        Conversion::Alpha2InLowBits => texel.copy_from_slice(&word().rotate_right(2).to_le_bytes()),
        Conversion::Signed10Bit => {
            let v = word();
            let color = |shift: u32| to_snorm16(((v << (22 - shift)) as i32) >> 22, 511);
            let channels = [
                color(0),
                color(10),
                color(20),
                to_snorm16(v as i32 >> 30, 1),
            ];
            for (out, channel) in texel.as_chunks_mut::<2>().0.iter_mut().zip(channels) {
                *out = channel.to_le_bytes();
            }
        }
    }
}

fn from_5_bits(value: u32) -> u8 {
    let value = value & 31;
    (value << 3 | value >> 2) as u8
}

fn from_1_bit(value: u32) -> u8 {
    if value & 1 != 0 { 255 } else { 0 }
}

fn to_snorm16(value: i32, top: i32) -> i16 {
    ((f64::from(value) / f64::from(top)).max(-1.0) * 32767.0).round() as i16
}
