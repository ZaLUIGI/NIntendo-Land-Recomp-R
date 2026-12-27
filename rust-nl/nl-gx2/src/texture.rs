//! GX2 texture register packing and scan-buffer texture description.

use crate::buffers::ScanTarget;
use crate::memory::{TEXTURE_BYTES, read_be32, set_field, write_be32, zero_range};
use nl_guest::{Fault, Memory, NlAccess};

const TILE_MODE_LINEAR_SPECIAL: u32 = 16;
const SURFACE_FORMAT_RGBA8: u32 = 0x1A;
const SURFACE_USE_TEXTURE: u32 = 1;
const IDENTITY_COMPONENT_MAP: u32 = 0x0001_0203;
const WORD6_CLEAR_MASK: u32 = (0x7 << 2) | (0x7 << 5) | (0x3 << 30);

pub fn init_texture_regs(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    memory.check(address, TEXTURE_BYTES, NlAccess::Write)?;

    let dim = read_be32(memory, address)?;
    let width = read_be32(memory, address.wrapping_add(0x04))?.max(1);
    let height = read_be32(memory, address.wrapping_add(0x08))?.max(1);
    let depth = read_be32(memory, address.wrapping_add(0x0C))?.max(1);
    let mip_levels = read_be32(memory, address.wrapping_add(0x10))?.max(1);
    let format = read_be32(memory, address.wrapping_add(0x14))?;
    let aa = read_be32(memory, address.wrapping_add(0x18))?;
    let usage = read_be32(memory, address.wrapping_add(0x1C))?;
    let tile_mode = read_be32(memory, address.wrapping_add(0x30))?;
    let surface_pitch = read_be32(memory, address.wrapping_add(0x3C))?;

    let view_first_mip = read_be32(memory, address.wrapping_add(0x74))?;
    let view_num_mips = read_be32(memory, address.wrapping_add(0x78))?.max(1);
    let view_first_slice = read_be32(memory, address.wrapping_add(0x7C))?;
    let view_num_slices = read_be32(memory, address.wrapping_add(0x80))?.max(1);
    let comp_map = read_be32(memory, address.wrapping_add(0x84))?;
    let word6_in = read_be32(memory, address.wrapping_add(0x98))?;

    let hw_format = format & 0x3F;
    let mut pitch = surface_pitch;
    if (49..=53).contains(&hw_format) {
        pitch = pitch.wrapping_mul(4);
    }
    pitch = pitch.max(8);
    let tile_type = u32::from(usage & (1 << 2) != 0);

    let mut word0 = 0;
    word0 = set_field(word0, dim & 0x7, 0, 3);
    word0 = set_field(word0, tile_mode & 0xF, 3, 4);
    word0 = set_field(word0, tile_type, 7, 1);
    word0 = set_field(word0, (pitch / 8) - 1, 8, 11);
    word0 = set_field(word0, width - 1, 19, 13);

    let tex_depth = match dim {
        3 => (depth / 6).wrapping_sub(1),
        2 | 4 | 5 | 7 => depth - 1,
        _ => 0,
    };
    let mut word1 = 0;
    word1 = set_field(word1, height - 1, 0, 13);
    word1 = set_field(word1, tex_depth, 13, 13);
    word1 = set_field(word1, hw_format, 26, 6);

    let format_comp = u32::from(format & 0x200 != 0);
    let num_format = if format & 0x800 != 0 {
        2
    } else if format & 0x100 != 0 {
        1
    } else {
        0
    };
    let force_degamma = u32::from(format & 0x400 != 0);

    let mut word4 = 0;
    word4 = set_field(word4, format_comp, 0, 2);
    word4 = set_field(word4, format_comp, 2, 2);
    word4 = set_field(word4, format_comp, 4, 2);
    word4 = set_field(word4, format_comp, 6, 2);
    word4 = set_field(word4, num_format, 8, 2);
    word4 = set_field(word4, force_degamma, 11, 1);
    word4 = set_field(word4, 2, 14, 2);
    word4 = set_field(word4, (comp_map >> 24) & 0x7, 16, 3);
    word4 = set_field(word4, (comp_map >> 16) & 0x7, 19, 3);
    word4 = set_field(word4, (comp_map >> 8) & 0x7, 22, 3);
    word4 = set_field(word4, comp_map & 0x7, 25, 3);
    word4 = set_field(word4, view_first_mip & 0xF, 28, 4);

    let last_level = match aa {
        1 => 1,
        2 => 2,
        3 => 3,
        _ => view_first_mip.wrapping_add(view_num_mips).wrapping_sub(1),
    };
    let mut word5 = 0;
    word5 = set_field(word5, last_level & 0xF, 0, 4);
    word5 = set_field(word5, view_first_slice & 0x1FFF, 4, 13);
    word5 = set_field(
        word5,
        view_first_slice
            .wrapping_add(view_num_slices)
            .wrapping_sub(1)
            & 0x1FFF,
        17,
        13,
    );

    let mut word6 = word6_in & !WORD6_CLEAR_MASK;
    word6 = set_field(word6, 4, 2, 3);
    word6 = set_field(word6, 7, 5, 3);
    word6 = set_field(word6, 2, 30, 2);

    write_be32(memory, address.wrapping_add(0x04), width)?;
    write_be32(memory, address.wrapping_add(0x08), height)?;
    write_be32(memory, address.wrapping_add(0x0C), depth)?;
    write_be32(memory, address.wrapping_add(0x10), mip_levels)?;
    write_be32(memory, address.wrapping_add(0x78), view_num_mips)?;
    write_be32(memory, address.wrapping_add(0x80), view_num_slices)?;

    write_be32(memory, address.wrapping_add(0x88), word0)?;
    write_be32(memory, address.wrapping_add(0x8C), word1)?;
    write_be32(memory, address.wrapping_add(0x90), word4)?;
    write_be32(memory, address.wrapping_add(0x94), word5)?;
    write_be32(memory, address.wrapping_add(0x98), word6)
}

/// Describes a scan buffer in place as a 2D texture; false while unset.
pub fn describe_last_frame(
    memory: &mut dyn Memory,
    texture: u32,
    scan: &ScanTarget,
) -> Result<bool, Fault> {
    memory.check(texture, TEXTURE_BYTES, NlAccess::Write)?;
    if !scan.valid {
        return Ok(false);
    }
    zero_range(memory, texture, TEXTURE_BYTES)?;
    write_be32(memory, texture, 1)?;
    write_be32(memory, texture.wrapping_add(0x04), scan.width)?;
    write_be32(memory, texture.wrapping_add(0x08), scan.height)?;
    write_be32(memory, texture.wrapping_add(0x0C), 1)?;
    write_be32(memory, texture.wrapping_add(0x10), 1)?;
    write_be32(memory, texture.wrapping_add(0x14), SURFACE_FORMAT_RGBA8)?;
    write_be32(memory, texture.wrapping_add(0x1C), SURFACE_USE_TEXTURE)?;
    write_be32(
        memory,
        texture.wrapping_add(0x20),
        scan.pitch.wrapping_mul(scan.height).wrapping_mul(4),
    )?;
    write_be32(memory, texture.wrapping_add(0x24), scan.address)?;
    write_be32(memory, texture.wrapping_add(0x30), TILE_MODE_LINEAR_SPECIAL)?;
    write_be32(memory, texture.wrapping_add(0x3C), scan.pitch)?;
    write_be32(memory, texture.wrapping_add(0x78), 1)?;
    write_be32(memory, texture.wrapping_add(0x80), 1)?;
    write_be32(memory, texture.wrapping_add(0x84), IDENTITY_COMPONENT_MAP)?;
    init_texture_regs(memory, texture)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn describes_scan_buffer_and_clamps_minimums() {
        let mut ram = Ram(vec![0; 0x100]);
        let unset = ScanTarget::default();
        assert!(!describe_last_frame(&mut ram, BASE, &unset).unwrap());
        let scan = ScanTarget {
            valid: true,
            address: BASE + 0x1000,
            size: 1280 * 720 * 4,
            width: 1280,
            height: 720,
            pitch: 1280,
        };
        assert!(describe_last_frame(&mut ram, BASE, &scan).unwrap());
        assert_eq!(read_be32(&ram, BASE + 0x04).unwrap(), 1280);
        assert_eq!(read_be32(&ram, BASE + 0x08).unwrap(), 720);
        assert_eq!(
            read_be32(&ram, BASE + 0x84).unwrap(),
            IDENTITY_COMPONENT_MAP
        );
        assert_eq!(read_be32(&ram, BASE + 0x98).unwrap() >> 30, 2);
    }
}
