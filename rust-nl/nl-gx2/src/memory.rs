//! Bitfield helpers and big/little-endian guest memory access.

use nl_guest::{Fault, Memory, NlAccess};

pub const COLOR_BUFFER_BYTES: u32 = 0x9C;
pub const DEPTH_BUFFER_BYTES: u32 = 0xAC;
pub const TEXTURE_BYTES: u32 = 0x9C;
pub const SAMPLER_BYTES: u32 = 0x0C;
pub const CONTEXT_STATE_BYTES: u32 = 0xA100;

pub const fn bits(value: u32, first: u32, count: u32) -> u32 {
    (value >> first) & ((1u32 << count) - 1)
}

pub const fn set_field(word: u32, value: u32, shift: u32, width: u32) -> u32 {
    let mask = if width >= 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    };
    word | ((value & mask) << shift)
}

pub fn read_be32(memory: &dyn Memory, address: u32) -> Result<u32, Fault> {
    let mut bytes = [0u8; 4];
    memory.read(address, &mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

pub fn write_be16(memory: &mut dyn Memory, address: u32, value: u16) -> Result<(), Fault> {
    memory.write(address, &value.to_be_bytes())
}

pub fn write_be32(memory: &mut dyn Memory, address: u32, value: u32) -> Result<(), Fault> {
    memory.write(address, &value.to_be_bytes())
}

pub fn write_le32(memory: &mut dyn Memory, address: u32, value: u32) -> Result<(), Fault> {
    memory.write(address, &value.to_le_bytes())
}

pub fn zero_range(memory: &mut dyn Memory, address: u32, size: u32) -> Result<(), Fault> {
    const CHUNK: [u8; 1024] = [0u8; 1024];
    let mut offset = 0u32;
    while offset < size {
        let len = (size - offset).min(CHUNK.len() as u32);
        memory.write(address.wrapping_add(offset), &CHUNK[..len as usize])?;
        offset += len;
    }
    Ok(())
}

pub fn fill_pattern4(
    memory: &mut dyn Memory,
    address: u32,
    size: u32,
    pattern: [u8; 4],
) -> Result<(), Fault> {
    let mut chunk = [0u8; 1024];
    for slot in chunk.as_chunks_mut::<4>().0 {
        *slot = pattern;
    }
    let mut offset = 0u32;
    while offset < size {
        let len = (size - offset).min(chunk.len() as u32);
        memory.write(address.wrapping_add(offset), &chunk[..len as usize])?;
        offset += len;
    }
    Ok(())
}

pub fn refuse(memory: &mut dyn Memory, reason: &str, address: u32, access: NlAccess) -> Fault {
    memory.refuse(reason, address, access)
}
