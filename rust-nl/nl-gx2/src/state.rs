//! GX2 runtime state defaults, validation, register updates, and small
//! guest-memory descriptor helpers.

use crate::buffers::ScanTarget;
use crate::memory::{COLOR_BUFFER_BYTES, DEPTH_BUFFER_BYTES, read_be32, refuse, write_be32};
use nl_guest::{Fault, Memory, NlAccess};

pub const UNIFORM_REG_COUNT: usize = 1024;
pub const UNIFORM_BLOCK_COUNT: usize = 16;
pub const ATTRIB_BUFFER_COUNT: usize = 16;
pub const RENDER_TARGET_COUNT: usize = 8;
pub const SAMPLER_ID_COUNT: usize = 18;

const VERTEX_SHADER_BYTES: u32 = 0x134;
const PIXEL_SHADER_BYTES: u32 = 0xE8;
const FETCH_SHADER_BYTES: u32 = 0x20;
const SAMPLER_STRUCT_BYTES: u32 = 0x0C;
const CONTEXT_STATE_BYTES: u32 = 0xA100;
const SCAN_TARGET_TV: u32 = 1;
const SCAN_TARGET_DRC: u32 = 4;
const GPU_VERSION_LATTE: u32 = 2;
const GS_RING_ITEM_SCALE: u32 = 16384;

const COLOR_AUX_SIZE_OFFSET: u32 = 0x84;
const COLOR_AUX_DEFAULT: u32 = 0x800;
const COLOR_COPIED_OFFSET: u32 = 0x7C;
const SURFACE_SWIZZLE_OFFSET: u32 = 0x34;
const DEPTH_HIZ_ENABLE_OFFSET: u32 = 0x98;
const DEPTH_CLEAR_VALUE_OFFSET: u32 = 0x88;
const DEPTH_CLEAR_STENCIL_OFFSET: u32 = 0x8C;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultState {
    pub depth_stencil: [u32; 13],
    pub stencil_mask: [u32; 6],
    pub polygon_control: [u32; 9],
    pub color_control: [u32; 4],
    pub blend_controls: [[u32; 8]; 8],
    pub blend_constant: [u32; 4],
    pub alpha_test: [u32; 3],
    pub target_channel_masks: [u32; 8],
    pub alpha_to_mask: [u32; 2],
    pub primitive_restart_index: u32,
}

pub const fn default_state() -> DefaultState {
    let mut blend_controls = [[0u32; 8]; 8];
    let mut target = 0usize;
    while target < 8 {
        blend_controls[target] = [target as u32, 4, 5, 0, 1, 4, 5, 0];
        target += 1;
    }
    DefaultState {
        depth_stencil: [1, 1, 1, 0, 0, 7, 2, 2, 2, 7, 2, 2, 2],
        stencil_mask: [0xFF, 0xFF, 1, 0xFF, 0xFF, 1],
        polygon_control: [0, 0, 0, 0, 2, 2, 0, 0, 0],
        color_control: [0xCC, 0, 0, 1],
        blend_controls,
        blend_constant: [0, 0, 0, 0],
        alpha_test: [0, 1, 0],
        target_channel_masks: [0xF; 8],
        alpha_to_mask: [0, 0],
        primitive_restart_index: u32::MAX,
    }
}

pub fn set_uniform_registers(
    memory: &mut dyn Memory,
    offset: u32,
    count: u32,
    data: u32,
    registers: &mut [u32; UNIFORM_REG_COUNT],
) -> Result<(), Fault> {
    if (offset >> 16) != 0
        || offset as usize > registers.len()
        || count as usize > registers.len() - offset as usize
        || count > u32::MAX / 4
    {
        return Err(refuse(
            memory,
            "invalid GX2 uniform register range",
            data,
            NlAccess::Read,
        ));
    }
    if count == 0 {
        return Ok(());
    }
    memory.check(data, count * 4, NlAccess::Read)?;
    let mut raw = [[0; 4]; 16];
    let mut source = data;
    for part in registers[offset as usize..][..count as usize].chunks_mut(raw.len()) {
        let raw = &mut raw[..part.len()];
        memory.read(source, raw.as_flattened_mut())?;
        for (register, bytes) in part.iter_mut().zip(raw) {
            *register = u32::from_be_bytes(*bytes);
        }
        source += part.len() as u32 * 4;
    }
    Ok(())
}

pub fn validate_uniform_block(
    memory: &mut dyn Memory,
    index: u32,
    size: u32,
    address: u32,
) -> Result<(), Fault> {
    if index as usize >= UNIFORM_BLOCK_COUNT || size == 0 {
        return Err(refuse(
            memory,
            "invalid GX2 uniform block",
            address,
            NlAccess::Read,
        ));
    }
    memory.check(address, size, NlAccess::Read)
}

pub fn validate_attrib_buffer(
    memory: &mut dyn Memory,
    index: u32,
    size: u32,
    address: u32,
) -> Result<(), Fault> {
    if index as usize >= ATTRIB_BUFFER_COUNT {
        return Err(refuse(
            memory,
            "invalid GX2 attribute buffer",
            address,
            NlAccess::Read,
        ));
    }
    if size == 0 {
        return Ok(());
    }
    memory.check(address, size, NlAccess::Read)
}

pub fn validate_indexed_draw(
    memory: &mut dyn Memory,
    count: u32,
    index_type: u32,
    indices: u32,
) -> Result<(), Fault> {
    let index_size = match index_type {
        0 | 4 => 2u32,
        1 | 9 => 4u32,
        _ => {
            return Err(refuse(
                memory,
                "invalid GX2 index type",
                index_type,
                NlAccess::Read,
            ));
        }
    };
    let bytes = count
        .checked_mul(index_size)
        .ok_or_else(|| refuse(memory, "invalid GX2 index range", indices, NlAccess::Read))?;
    memory.check(indices, bytes, NlAccess::Read)
}

/// Validates a `GX2Invalidate` request and returns `Some(aligned_size)` when
/// the mode is non-zero, or `None` for the no-op mode.
pub fn validate_invalidate(
    memory: &mut dyn Memory,
    mode: u32,
    buffer: u32,
    size: u32,
) -> Result<Option<u32>, Fault> {
    if mode == 0 {
        return Ok(None);
    }
    if size != u32::MAX && size != 0 {
        memory.check(buffer, size, NlAccess::Read)?;
    }
    let aligned = if size == u32::MAX {
        size
    } else {
        size.wrapping_add(0xFF) & !0xFF
    };
    Ok(Some(aligned))
}

pub fn calc_color_buffer_aux_info(
    memory: &mut dyn Memory,
    buffer: u32,
    out_size: u32,
    out_align: u32,
) -> Result<(), Fault> {
    memory.check(buffer, COLOR_BUFFER_BYTES, NlAccess::Write)?;
    write_be32(
        memory,
        buffer.wrapping_add(COLOR_AUX_SIZE_OFFSET),
        COLOR_AUX_DEFAULT,
    )?;
    if out_size != 0 {
        write_be32(memory, out_size, COLOR_AUX_DEFAULT)?;
    }
    if out_align != 0 {
        write_be32(memory, out_align, COLOR_AUX_DEFAULT)?;
    }
    Ok(())
}

pub fn set_surface_swizzle(
    memory: &mut dyn Memory,
    surface: u32,
    swizzle: u32,
) -> Result<(), Fault> {
    let address = surface.wrapping_add(SURFACE_SWIZZLE_OFFSET);
    memory.check(address, 4, NlAccess::Write)?;
    let value = (read_be32(memory, address)? & 0xFFFF_00FF) | (swizzle << 8);
    write_be32(memory, address, value)
}

pub fn init_depth_buffer_hiz_enable(
    memory: &mut dyn Memory,
    buffer: u32,
    enable: bool,
) -> Result<(), Fault> {
    let address = buffer.wrapping_add(DEPTH_HIZ_ENABLE_OFFSET);
    memory.check(address, 4, NlAccess::Write)?;
    let mut value = read_be32(memory, address)?;
    if enable {
        value |= 1u32 << 25;
    } else {
        value &= !(1u32 << 25);
    }
    write_be32(memory, address, value)
}

pub fn set_clear_depth_stencil(
    memory: &mut dyn Memory,
    buffer: u32,
    depth_bits: u32,
    stencil: u32,
) -> Result<(), Fault> {
    memory.check(buffer, DEPTH_BUFFER_BYTES, NlAccess::Write)?;
    write_be32(
        memory,
        buffer.wrapping_add(DEPTH_CLEAR_VALUE_OFFSET),
        depth_bits,
    )?;
    write_be32(
        memory,
        buffer.wrapping_add(DEPTH_CLEAR_STENCIL_OFFSET),
        stencil & 0xFF,
    )
}

pub fn mark_color_buffer_copied(memory: &mut dyn Memory, descriptor: u32) -> Result<(), Fault> {
    memory.check(descriptor, COLOR_BUFFER_BYTES, NlAccess::Read)?;
    memory.check(descriptor, COLOR_BUFFER_BYTES, NlAccess::Write)?;
    let address = descriptor.wrapping_add(COLOR_COPIED_OFFSET);
    if read_be32(memory, address)? == 0 {
        write_be32(memory, address, 1)?;
    }
    Ok(())
}

pub fn shader_gprs(memory: &dyn Memory, shader: u32) -> Result<u32, Fault> {
    Ok(read_be32(memory, shader)? & 0xFF)
}

pub fn shader_stack_entries(memory: &dyn Memory, shader: u32) -> Result<u32, Fault> {
    Ok((read_be32(memory, shader)? >> 8) & 0xFF)
}

pub const fn gpu_version() -> u32 {
    GPU_VERSION_LATTE
}

pub const fn calc_gs_ring_buffer_size(ring_item_size: u32) -> u32 {
    ring_item_size.wrapping_mul(GS_RING_ITEM_SCALE)
}

pub fn calc_fetch_shader_size_ex(
    memory: &mut dyn Memory,
    attribs: u32,
    shader_type: u32,
) -> Result<u32, Fault> {
    if shader_type != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 tessellated fetch-shader type",
            shader_type,
            NlAccess::Read,
        ));
    }
    Ok(crate::fetch_shader::calc_fetch_shader_size(attribs))
}

/// Validates a shader struct pointer (`kind`: 0 = vertex, 1 = pixel, 2 = fetch).
pub fn validate_shader_struct(
    memory: &mut dyn Memory,
    kind: u32,
    address: u32,
) -> Result<(), Fault> {
    let size = match kind {
        0 => VERTEX_SHADER_BYTES,
        1 => PIXEL_SHADER_BYTES,
        2 => FETCH_SHADER_BYTES,
        _ => {
            return Err(refuse(
                memory,
                "invalid GX2 shader kind",
                kind,
                NlAccess::Read,
            ));
        }
    };
    memory.check(address, size, NlAccess::Read)
}

pub fn validate_sampler_binding(
    memory: &mut dyn Memory,
    pixel: bool,
    id: u32,
    descriptor: u32,
) -> Result<(), Fault> {
    if id as usize >= SAMPLER_ID_COUNT {
        let reason = if pixel {
            "invalid GX2 pixel sampler id"
        } else {
            "invalid GX2 vertex sampler id"
        };
        return Err(refuse(memory, reason, id, NlAccess::Read));
    }
    memory.check(descriptor, SAMPLER_STRUCT_BYTES, NlAccess::Read)
}

pub fn validate_blend_target(memory: &mut dyn Memory, target: u32) -> Result<(), Fault> {
    if target as usize >= RENDER_TARGET_COUNT {
        return Err(refuse(
            memory,
            "invalid GX2 render target",
            target,
            NlAccess::Read,
        ));
    }
    Ok(())
}

pub fn validate_render_target(
    memory: &mut dyn Memory,
    target: u32,
    address: u32,
) -> Result<(), Fault> {
    validate_blend_target(memory, target)?;
    memory.check(address, COLOR_BUFFER_BYTES, NlAccess::Read)
}

pub fn validate_depth_buffer(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    memory.check(address, DEPTH_BUFFER_BYTES, NlAccess::Read)
}

pub fn validate_scan_target(memory: &mut dyn Memory, target: u32) -> Result<(), Fault> {
    if target != SCAN_TARGET_TV && target != SCAN_TARGET_DRC {
        return Err(refuse(
            memory,
            "invalid GX2 scan target",
            target,
            NlAccess::Read,
        ));
    }
    Ok(())
}

pub fn validate_context_state(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    if address == 0 {
        return Ok(());
    }
    memory.check(address, CONTEXT_STATE_BYTES, NlAccess::Read)
}

pub fn write_scan_size_outputs(
    memory: &mut dyn Memory,
    out_size: u32,
    out_alignment: u32,
    size: u32,
    alignment: u32,
) -> Result<(), Fault> {
    memory.check(out_size, 4, NlAccess::Write)?;
    memory.check(out_alignment, 4, NlAccess::Write)?;
    write_be32(memory, out_size, size)?;
    write_be32(memory, out_alignment, alignment)
}

pub fn copy_scan_buffer(
    memory: &dyn Memory,
    scan: &ScanTarget,
    output: &mut [u8],
) -> Result<bool, Fault> {
    if !scan.valid {
        return Ok(false);
    }
    let Some(expected) = (scan.width as usize)
        .checked_mul(scan.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
    else {
        return Ok(false);
    };
    if output.len() != expected {
        return Ok(false);
    }
    let row_bytes = scan.width as usize * 4;
    let pitch_bytes = scan.pitch.wrapping_mul(4);
    for y in 0..scan.height {
        let start = y as usize * row_bytes;
        memory.read(
            scan.address.wrapping_add(y.wrapping_mul(pitch_bytes)),
            &mut output[start..start + row_bytes],
        )?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn default_state_matches_gx2_defaults() {
        let state = default_state();
        assert_eq!(state.depth_stencil[0], 1);
        assert_eq!(state.color_control, [0xCC, 0, 0, 1]);
        assert_eq!(state.blend_controls[3], [3, 4, 5, 0, 1, 4, 5, 0]);
        assert_eq!(state.target_channel_masks, [0xF; 8]);
        assert_eq!(state.primitive_restart_index, u32::MAX);
    }

    #[test]
    fn uniform_registers_validate_and_decode_big_endian() {
        let mut ram = Ram(vec![0; 0x100]);
        ram.write(BASE, &0x1122_3344u32.to_be_bytes()).unwrap();
        ram.write(BASE + 4, &0xAABB_CCDDu32.to_be_bytes()).unwrap();

        let mut regs = [0u32; UNIFORM_REG_COUNT];
        set_uniform_registers(&mut ram, 4, 2, BASE, &mut regs).unwrap();
        assert_eq!(regs[4], 0x1122_3344);
        assert_eq!(regs[5], 0xAABB_CCDD);

        assert!(set_uniform_registers(&mut ram, 1023, 2, BASE, &mut regs).is_err());
        assert!(set_uniform_registers(&mut ram, 1 << 16, 1, BASE, &mut regs).is_err());
    }

    #[test]
    fn invalidate_and_indexed_draw_validation() {
        let mut ram = Ram(vec![0; 0x100]);
        assert_eq!(validate_invalidate(&mut ram, 0, 0, 0).unwrap(), None);
        assert_eq!(
            validate_invalidate(&mut ram, 1, BASE, 0x12).unwrap(),
            Some(0x100)
        );
        assert_eq!(
            validate_invalidate(&mut ram, 1, 0, u32::MAX).unwrap(),
            Some(u32::MAX)
        );
        assert!(validate_invalidate(&mut ram, 1, 0x2000_0000, 16).is_err());

        validate_indexed_draw(&mut ram, 4, 0, BASE).unwrap();
        validate_indexed_draw(&mut ram, 4, 1, BASE).unwrap();
        assert!(validate_indexed_draw(&mut ram, 4, 2, BASE).is_err());
        assert!(validate_indexed_draw(&mut ram, u32::MAX, 1, BASE).is_err());
    }

    #[test]
    fn descriptor_helpers_and_scan_copy() {
        let mut ram = Ram(vec![0; 0x200]);
        calc_color_buffer_aux_info(&mut ram, BASE, BASE + 0xB0, BASE + 0xB4).unwrap();
        assert_eq!(
            read_be32(&ram, BASE + COLOR_AUX_SIZE_OFFSET).unwrap(),
            0x800
        );
        assert_eq!(read_be32(&ram, BASE + 0xB0).unwrap(), 0x800);
        assert_eq!(read_be32(&ram, BASE + 0xB4).unwrap(), 0x800);

        write_be32(&mut ram, BASE + SURFACE_SWIZZLE_OFFSET, 0x1234_5678).unwrap();
        set_surface_swizzle(&mut ram, BASE, 0xAB).unwrap();
        assert_eq!(
            read_be32(&ram, BASE + SURFACE_SWIZZLE_OFFSET).unwrap(),
            0x1234_AB78
        );

        init_depth_buffer_hiz_enable(&mut ram, BASE, true).unwrap();
        assert_ne!(
            read_be32(&ram, BASE + DEPTH_HIZ_ENABLE_OFFSET).unwrap() & (1 << 25),
            0
        );
        init_depth_buffer_hiz_enable(&mut ram, BASE, false).unwrap();
        assert_eq!(
            read_be32(&ram, BASE + DEPTH_HIZ_ENABLE_OFFSET).unwrap() & (1 << 25),
            0
        );

        set_clear_depth_stencil(&mut ram, BASE, 0x3F80_0000, 0x1234).unwrap();
        assert_eq!(
            read_be32(&ram, BASE + DEPTH_CLEAR_VALUE_OFFSET).unwrap(),
            0x3F80_0000
        );
        assert_eq!(
            read_be32(&ram, BASE + DEPTH_CLEAR_STENCIL_OFFSET).unwrap(),
            0x34
        );

        write_be32(&mut ram, BASE, 0x0000_050A).unwrap();
        assert_eq!(shader_gprs(&ram, BASE).unwrap(), 0x0A);
        assert_eq!(shader_stack_entries(&ram, BASE).unwrap(), 0x05);

        let scan = ScanTarget {
            valid: true,
            address: BASE + 0x100,
            size: 32,
            width: 2,
            height: 2,
            pitch: 4,
        };
        ram.write(BASE + 0x100, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        ram.write(BASE + 0x110, &[9, 10, 11, 12, 13, 14, 15, 16])
            .unwrap();
        let mut out = [0u8; 16];
        assert!(copy_scan_buffer(&ram, &scan, &mut out).unwrap());
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    }

    #[test]
    fn calculators_and_validators_match_gx2_limits() {
        let mut ram = Ram(vec![0; 0x200]);
        assert_eq!(gpu_version(), 2);
        assert_eq!(calc_gs_ring_buffer_size(3), 49152);
        assert_eq!(
            calc_fetch_shader_size_ex(&mut ram, 4, 0).unwrap(),
            crate::fetch_shader::calc_fetch_shader_size(4)
        );
        assert!(calc_fetch_shader_size_ex(&mut ram, 4, 1).is_err());

        assert!(validate_shader_struct(&mut ram, 2, BASE).is_ok());
        assert!(validate_shader_struct(&mut ram, 0, BASE + 0x100).is_err());
        assert!(validate_sampler_binding(&mut ram, true, 17, BASE).is_ok());
        assert!(validate_sampler_binding(&mut ram, false, 18, BASE).is_err());
        assert!(validate_render_target(&mut ram, 0, BASE).is_ok());
        assert!(validate_render_target(&mut ram, 8, BASE).is_err());
        assert!(validate_depth_buffer(&mut ram, BASE).is_ok());
        assert!(validate_scan_target(&mut ram, 1).is_ok());
        assert!(validate_scan_target(&mut ram, 4).is_ok());
        assert!(validate_scan_target(&mut ram, 2).is_err());
        assert!(validate_context_state(&mut ram, 0).is_ok());
        assert!(validate_context_state(&mut ram, BASE).is_err());

        write_scan_size_outputs(&mut ram, BASE, BASE + 4, 0x1000, 0x200).unwrap();
        assert_eq!(read_be32(&ram, BASE).unwrap(), 0x1000);
        assert_eq!(read_be32(&ram, BASE + 4).unwrap(), 0x200);
    }
}
