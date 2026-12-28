//! GX2 surface layout, color/depth buffer register setup, clears, scan copies,
//! and context-state setup.

use crate::memory::{
    COLOR_BUFFER_BYTES, CONTEXT_STATE_BYTES, DEPTH_BUFFER_BYTES, fill_pattern4, read_be32, refuse,
    write_be16, write_be32, zero_range,
};
use nl_guest::{Fault, Memory, NlAccess};
use nl_surface::{NlSurfaceShape, SURFACE_BYTES, new_surface};

const CONTEXT_PROFILING_OFFSET: u32 = 0x9800;
const CONTEXT_DISPLAY_LIST_SIZE_OFFSET: u32 = 0x9804;
const CONTEXT_DISPLAY_LIST_OFFSET: u32 = 0x9E00;
const OPCODE_LOAD_CONTEXT: u16 = 1;

#[derive(Clone, Copy, Debug, Default)]
pub struct ScanTarget {
    pub valid: bool,
    pub address: u32,
    pub size: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
}

struct ColorFormat {
    register_format: u32,
    bytes_per_element: u32,
    source_format: u32,
}

fn color_format(format: u32) -> Option<ColorFormat> {
    let (register_format, bytes_per_element, source_format) = match format & 0x3F {
        0x01 => (1, 1, 1),
        0x02 => (2, 1, 1),
        0x05 => (5, 2, 0),
        0x06 => (6, 2, 1),
        0x07 => (7, 2, 1),
        0x08 => (8, 2, 1),
        0x0A => (10, 2, 1),
        0x0B => (11, 2, 1),
        0x0C => (12, 2, 1),
        0x0D => (13, 4, 0),
        0x0E => (14, 4, 0),
        0x0F => (15, 4, 0),
        0x10 => (16, 4, 1),
        0x11 => (17, 4, 0),
        0x16 => (22, 4, 1),
        0x19 => (27, 4, 1),
        0x1A => (26, 4, 1),
        0x1B => (25, 4, 1),
        0x1C => (28, 8, 0),
        0x1D => (29, 8, 0),
        0x1E => (30, 8, 0),
        0x1F => (31, 8, 0),
        0x20 => (32, 8, 1),
        0x22 => (34, 16, 0),
        0x23 => (35, 16, 0),
        _ => return None,
    };
    Some(ColorFormat {
        register_format,
        bytes_per_element,
        source_format,
    })
}

fn read_surface_shape(memory: &dyn Memory, address: u32) -> Result<NlSurfaceShape, Fault> {
    Ok(NlSurfaceShape {
        dim: read_be32(memory, address)?,
        width: read_be32(memory, address.wrapping_add(0x04))?,
        height: read_be32(memory, address.wrapping_add(0x08))?,
        depth: read_be32(memory, address.wrapping_add(0x0C))?,
        mip_levels: read_be32(memory, address.wrapping_add(0x10))?,
        format: read_be32(memory, address.wrapping_add(0x14))?,
        aa: read_be32(memory, address.wrapping_add(0x18))?,
        usage: read_be32(memory, address.wrapping_add(0x1C))?,
        tile_mode: read_be32(memory, address.wrapping_add(0x30))?,
        swizzle: read_be32(memory, address.wrapping_add(0x34))?,
    })
}

fn surface_slices(dim: u32, depth: u32) -> u32 {
    match dim {
        0 | 1 => 1,
        2 | 4 | 5 => depth.max(1),
        3 => depth.max(6),
        _ => 0,
    }
}

pub fn calc_surface_size_and_alignment(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    let descriptor = read_surface_shape(memory, address)?;
    let (base_descriptor, sample_scale) = if (1..=3).contains(&descriptor.aa) {
        let mut base = descriptor;
        base.aa = 0;
        (base, 1u32 << descriptor.aa)
    } else {
        (descriptor, 1u32)
    };
    let mut layout = match new_surface(&base_descriptor) {
        Ok(layout) => layout,
        Err(error) => {
            let message = format!(
                "unsupported GX2 surface layout: dim={} format={} aa={} tileMode={} \
                 mipLevels={} width={} height={} depth={} use={} error={}",
                descriptor.dim,
                descriptor.format,
                descriptor.aa,
                descriptor.tile_mode,
                descriptor.mip_levels,
                descriptor.width,
                descriptor.height,
                descriptor.depth,
                descriptor.usage,
                error as u32
            );
            return Err(refuse(memory, &message, address, NlAccess::Read));
        }
    };
    if sample_scale > 1 {
        let Some(scaled_size) = layout.image_size.checked_mul(sample_scale) else {
            return Err(refuse(
                memory,
                "GX2 multisampled surface size overflows",
                address,
                NlAccess::Read,
            ));
        };
        layout.image_size = scaled_size;
    }

    memory.check(address, SURFACE_BYTES as u32, NlAccess::Write)?;
    write_be32(memory, address.wrapping_add(0x10), layout.mip_levels)?;
    write_be32(memory, address.wrapping_add(0x20), layout.image_size)?;
    write_be32(memory, address.wrapping_add(0x28), layout.mip_size)?;
    write_be32(memory, address.wrapping_add(0x30), layout.tile_mode)?;
    write_be32(memory, address.wrapping_add(0x34), layout.swizzle)?;
    write_be32(memory, address.wrapping_add(0x38), layout.alignment)?;
    write_be32(memory, address.wrapping_add(0x3C), layout.pitch)?;
    for (index, &offset) in layout.mip_offsets.iter().enumerate() {
        write_be32(
            memory,
            address.wrapping_add(0x40 + index as u32 * 4),
            offset,
        )?;
    }
    Ok(())
}

pub fn calc_depth_buffer_hiz_info(
    memory: &mut dyn Memory,
    depth_buffer: u32,
    out_size: u32,
    out_alignment: u32,
) -> Result<(), Fault> {
    let pitch = (u64::from(read_be32(memory, depth_buffer.wrapping_add(0x3C))?) + 0xFF) & !0xFF;
    let height = (u64::from(read_be32(memory, depth_buffer.wrapping_add(0x08))?) + 0xFF) & !0xFF;
    let slices = u64::from(read_be32(memory, depth_buffer.wrapping_add(0x0C))?);
    let area = pitch.checked_mul(height).ok_or_else(|| {
        refuse(
            memory,
            "GX2 HiZ size overflow",
            depth_buffer,
            NlAccess::Read,
        )
    })?;
    let bytes = area.checked_mul(slices).ok_or_else(|| {
        refuse(
            memory,
            "GX2 HiZ size overflow",
            depth_buffer,
            NlAccess::Read,
        )
    })? / 16;
    let aligned = (bytes + 0xFFF) & !0xFFF;
    let aligned = u32::try_from(aligned).map_err(|_| {
        refuse(
            memory,
            "GX2 HiZ size overflow",
            depth_buffer,
            NlAccess::Read,
        )
    })?;

    memory.check(depth_buffer.wrapping_add(0x84), 4, NlAccess::Write)?;
    if out_size != 0 {
        memory.check(out_size, 4, NlAccess::Write)?;
    }
    if out_alignment != 0 {
        memory.check(out_alignment, 4, NlAccess::Write)?;
    }
    write_be32(memory, depth_buffer.wrapping_add(0x84), aligned)?;
    if out_size != 0 {
        write_be32(memory, out_size, aligned)?;
    }
    if out_alignment != 0 {
        write_be32(memory, out_alignment, 0x200)?;
    }
    Ok(())
}

pub fn init_depth_buffer_regs(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    memory.check(address, DEPTH_BUFFER_BYTES, NlAccess::Write)?;
    let surface = read_surface_shape(memory, address)?;
    let view_mip = read_be32(memory, address.wrapping_add(0x74))?;
    let first_slice = read_be32(memory, address.wrapping_add(0x78))?;
    let num_slices = read_be32(memory, address.wrapping_add(0x7C))?;
    let hiz = read_be32(memory, address.wrapping_add(0x80))?;

    let (depth_format, bytes_per_element, polygon_offset) = match surface.format {
        0x005 => (1u32, 2u64, 0xF0u32),
        0x011 => (3, 4, 0xE8),
        0x80E => (6, 4, 0x1E9),
        0x811 => (5, 4, 0x1EC),
        0x81C => (7, 8, 0x1E9),
        _ => (0, 0, 0),
    };
    let slices = surface_slices(surface.dim, surface.depth);
    if depth_format == 0 || surface.aa > 3 || view_mip != 0 || num_slices == 0 || slices == 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 depth buffer layout",
            address,
            NlAccess::Read,
        ));
    }
    let mut base_surface = surface;
    base_surface.aa = 0;
    let layout = new_surface(&base_surface).map_err(|_| {
        refuse(
            memory,
            "unsupported GX2 depth buffer layout",
            address,
            NlAccess::Read,
        )
    })?;
    if layout.pitch < 8 || layout.pitch & 7 != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 depth buffer layout",
            address,
            NlAccess::Read,
        ));
    }
    let height_denominator = u64::from(layout.pitch) * u64::from(slices) * bytes_per_element;
    if height_denominator == 0 || u64::from(layout.image_size) % height_denominator != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 depth buffer layout",
            address,
            NlAccess::Read,
        ));
    }
    let pitch_tiles = layout.pitch / 8;
    let aligned_height = u64::from(layout.image_size) / height_denominator;
    let slice_tiles = u64::from(layout.pitch) * aligned_height / 64;
    let last_slice = u64::from(first_slice) + u64::from(num_slices) - 1;
    if pitch_tiles > 0x400 || slice_tiles == 0 || slice_tiles > 0x10_0000 || last_slice > 0x7FF {
        return Err(refuse(
            memory,
            "GX2 depth buffer register overflow",
            address,
            NlAccess::Read,
        ));
    }

    let size = (pitch_tiles - 1) | ((slice_tiles as u32 - 1) << 10);
    let view = first_slice | ((last_slice as u32) << 13);
    let info =
        depth_format | (1 << 3) | ((layout.tile_mode & 0xF) << 15) | (u32::from(hiz != 0) << 25);
    let prefetch = (surface.height / 8).wrapping_sub(1) & 0x3FF;
    let preload = (((surface.width / 32) & 0xFF) << 16) | (((surface.height / 32) & 0xFF) << 24);
    write_be32(memory, address.wrapping_add(0x90), size)?;
    write_be32(memory, address.wrapping_add(0x94), view)?;
    write_be32(memory, address.wrapping_add(0x98), info)?;
    write_be32(memory, address.wrapping_add(0x9C), 0xB)?;
    write_be32(memory, address.wrapping_add(0xA0), prefetch)?;
    write_be32(memory, address.wrapping_add(0xA4), preload)?;
    write_be32(memory, address.wrapping_add(0xA8), polygon_offset)
}

pub fn init_color_buffer_regs(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    memory.check(address, COLOR_BUFFER_BYTES, NlAccess::Write)?;
    let surface = read_surface_shape(memory, address)?;
    let view_mip = read_be32(memory, address.wrapping_add(0x74))?;
    let first_slice = read_be32(memory, address.wrapping_add(0x78))?;
    let num_slices = read_be32(memory, address.wrapping_add(0x7C))?;

    let number_type = match surface.format >> 8 {
        0 => Some(0u32),
        1 => Some(4),
        2 => Some(1),
        3 => Some(5),
        4 => Some(6),
        8 => Some(7),
        _ => None,
    };
    let (Some(format), Some(number_type)) = (color_format(surface.format), number_type) else {
        return Err(refuse(
            memory,
            "unsupported GX2 color buffer layout",
            address,
            NlAccess::Read,
        ));
    };
    let slices = surface_slices(surface.dim, surface.depth);
    if surface.aa > 3 || view_mip >= surface.mip_levels.max(1) || num_slices == 0 || slices == 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 color buffer layout",
            address,
            NlAccess::Read,
        ));
    }

    let mut level_surface = surface;
    level_surface.aa = 0;
    if view_mip != 0 {
        level_surface.width = (surface.width >> view_mip).max(1);
        if surface.dim != 0 && surface.dim != 4 {
            level_surface.height = (surface.height >> view_mip).max(1);
        }
        if surface.dim == 2 {
            level_surface.depth = (surface.depth >> view_mip).max(1);
        }
        level_surface.mip_levels = 1;
        if surface.tile_mode >= 4 && surface.tile_mode != 16 {
            level_surface.tile_mode = 0;
        }
    }
    let layout = new_surface(&level_surface).map_err(|_| {
        refuse(
            memory,
            "unsupported GX2 color buffer layout",
            address,
            NlAccess::Read,
        )
    })?;
    if layout.pitch < 8 || layout.pitch & 7 != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 color buffer layout",
            address,
            NlAccess::Read,
        ));
    }
    let height_denominator =
        u64::from(layout.pitch) * u64::from(slices) * u64::from(format.bytes_per_element);
    if height_denominator == 0 || u64::from(layout.image_size) % height_denominator != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 color buffer layout",
            address,
            NlAccess::Read,
        ));
    }
    let pitch_tiles = layout.pitch / 8;
    let aligned_height = u64::from(layout.image_size) / height_denominator;
    let slice_tiles = u64::from(layout.pitch) * aligned_height / 64;
    let last_slice = u64::from(first_slice) + u64::from(num_slices) - 1;
    if pitch_tiles > 0x400 || slice_tiles == 0 || slice_tiles > 0x10_0000 || last_slice > 0x7FF {
        return Err(refuse(
            memory,
            "GX2 color buffer register overflow",
            address,
            NlAccess::Read,
        ));
    }

    let size = (pitch_tiles - 1) | ((slice_tiles as u32 - 1) << 10);
    let component_swap = if format.register_format == 12 || format.register_format == 27 {
        2
    } else {
        0
    };
    let format_type = surface.format >> 8;
    let blend_bypass = u32::from(
        format_type == 1
            || surface.format == 0x11
            || surface.format == 0x811
            || surface.format == 0x81C,
    );
    let source_format = if format_type == 1 {
        1
    } else {
        format.source_format
    };
    let info = (format.register_format << 2)
        | ((layout.tile_mode & 0xF) << 8)
        | (number_type << 12)
        | (component_swap << 16)
        | (blend_bypass << 22)
        | (u32::from(format_type == 8) << 25)
        | (source_format << 27);
    let view = if layout.tile_mode == 16 {
        0
    } else {
        first_slice | ((last_slice as u32) << 13)
    };
    write_be32(memory, address.wrapping_add(0x88), size)?;
    write_be32(memory, address.wrapping_add(0x8C), info)?;
    write_be32(memory, address.wrapping_add(0x90), view)?;
    write_be32(memory, address.wrapping_add(0x94), 0)
}

fn unorm8(bits: u32) -> u8 {
    let value = f32::from_bits(bits);
    if !value.is_finite() {
        return 0;
    }
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

pub fn clear_color_surface(
    memory: &mut dyn Memory,
    descriptor: u32,
    color: [u32; 4],
) -> Result<(), Fault> {
    memory.check(descriptor, COLOR_BUFFER_BYTES, NlAccess::Read)?;
    let format = read_be32(memory, descriptor.wrapping_add(0x14))? & 0x3F;
    let image_size = read_be32(memory, descriptor.wrapping_add(0x20))?;
    let image = read_be32(memory, descriptor.wrapping_add(0x24))?;
    if (format != 0x19 && format != 0x1A) || image == 0 || image_size == 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 color clear surface",
            descriptor,
            NlAccess::Read,
        ));
    }
    let mut rgba = color.map(unorm8);
    if format == 0x19 {
        rgba.swap(0, 2);
    }
    fill_pattern4(memory, image, image_size, rgba)
}

fn supported_surface_mode(mode: u32) -> bool {
    matches!(mode, 1 | 2 | 4 | 16)
}

fn surface_pixel_offset(x: u32, y: u32, pitch: u32, mode: u32, swizzle: u32, bpe: u32) -> u32 {
    if mode != 2 && mode != 4 {
        return (y * pitch + x) * bpe;
    }
    let pixel_index = if bpe == 2 {
        (x & 7) | ((y & 7) << 3)
    } else {
        (x & 1) | (x & 2) | ((y & 1) << 2) | ((x & 4) << 1) | ((y & 2) << 3) | ((y & 4) << 3)
    };
    if mode == 2 {
        let micro_tile = ((x >> 3) + (pitch >> 3) * (y >> 3)) * (64 * bpe);
        return micro_tile + pixel_index * bpe;
    }
    let pipe = ((y >> 3) ^ (x >> 3)) & 1;
    let bank = (((y >> 5) ^ (x >> 3)) & 1) | ((((y >> 4) ^ (x >> 4)) & 1) << 1);
    let bank_pipe = (pipe + 2 * bank) ^ ((swizzle >> 8) & 7);
    let macro_tile = 2048 * ((x >> 5) + (pitch >> 5) * (y >> 4));
    let total = pixel_index * bpe + (macro_tile >> 3);
    ((total & !0xFF) << 3) | ((bank_pipe >> 1) << 9) | ((bank_pipe & 1) << 8) | (total & 0xFF)
}

pub fn copy_color_buffer_to_scan(
    memory: &mut dyn Memory,
    descriptor: u32,
    scan: &ScanTarget,
) -> Result<(), Fault> {
    if !scan.valid {
        return Err(refuse(
            memory,
            "GX2 scan target is not configured",
            descriptor,
            NlAccess::Read,
        ));
    }
    let width = read_be32(memory, descriptor.wrapping_add(0x04))?;
    let height = read_be32(memory, descriptor.wrapping_add(0x08))?;
    let format = read_be32(memory, descriptor.wrapping_add(0x14))? & 0x3F;
    let aa = read_be32(memory, descriptor.wrapping_add(0x18))?;
    let image_size = read_be32(memory, descriptor.wrapping_add(0x20))?;
    let image = read_be32(memory, descriptor.wrapping_add(0x24))?;
    let mode = read_be32(memory, descriptor.wrapping_add(0x30))?;
    let swizzle = read_be32(memory, descriptor.wrapping_add(0x34))?;
    let pitch = read_be32(memory, descriptor.wrapping_add(0x3C))?;
    if width == 0
        || height == 0
        || pitch < width
        || (format != 0x19 && format != 0x1A)
        || aa != 0
        || !supported_surface_mode(mode)
        || image == 0
        || image_size < 4
    {
        return Err(refuse(
            memory,
            "unsupported GX2 color scan-copy surface",
            descriptor,
            NlAccess::Read,
        ));
    }
    memory.check(image, image_size, NlAccess::Read)?;
    let scan_size = u64::from(scan.pitch) * u64::from(scan.height) * 4;
    if scan.pitch < scan.width || scan_size > u64::from(scan.size) {
        return Err(refuse(
            memory,
            "invalid GX2 scan-buffer layout",
            scan.address,
            NlAccess::Write,
        ));
    }

    let mut source = vec![0u8; image_size as usize];
    memory.read(image, &mut source)?;
    let mut output = vec![0u8; scan_size as usize];
    for y in 0..scan.height {
        let source_y = (u64::from(height) * u64::from(y) / u64::from(scan.height)) as u32;
        for x in 0..scan.width {
            let source_x = (u64::from(width) * u64::from(x) / u64::from(scan.width)) as u32;
            let src = surface_pixel_offset(source_x, source_y, pitch, mode, swizzle, 4) as usize;
            if src > source.len() - 4 {
                return Err(refuse(
                    memory,
                    "invalid GX2 color surface image size",
                    image,
                    NlAccess::Read,
                ));
            }
            let dst = (y as usize * scan.pitch as usize + x as usize) * 4;
            if format == 0x19 {
                output[dst] = source[src + 2];
                output[dst + 1] = source[src + 1];
                output[dst + 2] = source[src];
                output[dst + 3] = source[src + 3];
            } else {
                output[dst..dst + 4].copy_from_slice(&source[src..src + 4]);
            }
        }
    }
    memory.write(scan.address, &output)
}

pub fn get_context_state_display_list(
    memory: &mut dyn Memory,
    state: u32,
    out_display_list: u32,
    out_size: u32,
) -> Result<(), Fault> {
    if out_display_list != 0 {
        memory.check(out_display_list, 4, NlAccess::Write)?;
    }
    let mut size = 0;
    if out_size != 0 {
        let size_addr = state.wrapping_add(CONTEXT_DISPLAY_LIST_SIZE_OFFSET);
        memory.check(size_addr, 4, NlAccess::Read)?;
        memory.check(out_size, 4, NlAccess::Write)?;
        size = read_be32(memory, size_addr)?;
    }
    if out_display_list != 0 {
        write_be32(
            memory,
            out_display_list,
            state.wrapping_add(CONTEXT_DISPLAY_LIST_OFFSET),
        )?;
    }
    if out_size != 0 {
        write_be32(memory, out_size, size)?;
    }
    Ok(())
}

pub fn setup_context_state_ex(
    memory: &mut dyn Memory,
    address: u32,
    flags: u32,
) -> Result<(), Fault> {
    memory.check(address, CONTEXT_STATE_BYTES, NlAccess::Write)?;
    zero_range(memory, address, CONTEXT_STATE_BYTES)?;
    write_be32(
        memory,
        address.wrapping_add(CONTEXT_PROFILING_OFFSET),
        u32::from(flags & 1 != 0),
    )?;
    if flags & 2 == 0 {
        let dl = address.wrapping_add(CONTEXT_DISPLAY_LIST_OFFSET);
        write_be16(memory, dl, OPCODE_LOAD_CONTEXT)?;
        write_be16(memory, dl.wrapping_add(2), 1)?;
        write_be32(memory, dl.wrapping_add(4), address)?;
        write_be32(
            memory,
            address.wrapping_add(CONTEXT_DISPLAY_LIST_SIZE_OFFSET),
            8,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn clear_color_swaps_bgra_format() {
        let mut ram = Ram(vec![0; 0x200]);
        let image = BASE + 0x100;
        write_be32(&mut ram, BASE + 0x14, 0x19).unwrap();
        write_be32(&mut ram, BASE + 0x20, 8).unwrap();
        write_be32(&mut ram, BASE + 0x24, image).unwrap();
        let color = [1.0f32, 0.5, 0.0, 1.0].map(f32::to_bits);
        clear_color_surface(&mut ram, BASE, color).unwrap();
        let mut bytes = [0u8; 8];
        ram.read(image, &mut bytes).unwrap();
        assert_eq!(bytes, [0, 128, 255, 255, 0, 128, 255, 255]);
    }

    #[test]
    fn macro_tiles_spread_over_pipes_and_banks() {
        let offset = |x, y, swizzle| surface_pixel_offset(x, y, 64, 4, swizzle, 4);
        // One bit of pipe at 8, two bits of bank at 9.
        assert_eq!(
            [0, 8, 16, 24].map(|x| offset(x, 0, 0)),
            [0, 0x300, 0x400, 0x700]
        );
        assert_eq!(offset(32, 0, 0), 0x800);
        assert_eq!(offset(0, 0, 0x300), 0x300);
        assert_eq!(offset(0, 0, 0x700), 0x700);
    }

    #[test]
    fn hiz_info_aligns_and_checks_overflow() {
        let mut ram = Ram(vec![0; 0x100]);
        write_be32(&mut ram, BASE + 0x08, 720).unwrap();
        write_be32(&mut ram, BASE + 0x0C, 1).unwrap();
        write_be32(&mut ram, BASE + 0x3C, 1280).unwrap();
        let out_size = BASE + 0xE0;
        let out_align = BASE + 0xE4;
        calc_depth_buffer_hiz_info(&mut ram, BASE, out_size, out_align).unwrap();
        assert_eq!(read_be32(&ram, BASE + 0x84).unwrap(), 0xF000);
        assert_eq!(read_be32(&ram, out_size).unwrap(), 0xF000);
        assert_eq!(read_be32(&ram, out_align).unwrap(), 0x200);
    }

    #[test]
    fn context_state_writes_load_command_unless_disabled() {
        let mut ram = Ram(vec![0; CONTEXT_STATE_BYTES as usize + 0x20]);
        setup_context_state_ex(&mut ram, BASE, 1).unwrap();
        assert_eq!(read_be32(&ram, BASE + CONTEXT_PROFILING_OFFSET).unwrap(), 1);
        assert_eq!(
            read_be32(&ram, BASE + CONTEXT_DISPLAY_LIST_SIZE_OFFSET).unwrap(),
            8
        );
        let out_dl = BASE + CONTEXT_STATE_BYTES;
        let out_size = out_dl + 4;
        get_context_state_display_list(&mut ram, BASE, out_dl, out_size).unwrap();
        assert_eq!(
            read_be32(&ram, out_dl).unwrap(),
            BASE + CONTEXT_DISPLAY_LIST_OFFSET
        );
        assert_eq!(read_be32(&ram, out_size).unwrap(), 8);

        setup_context_state_ex(&mut ram, BASE, 2).unwrap();
        assert_eq!(
            read_be32(&ram, BASE + CONTEXT_DISPLAY_LIST_SIZE_OFFSET).unwrap(),
            0
        );
    }
}
