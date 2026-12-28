//! Functions of a title that run here instead of as guest code.

use std::ffi::c_void;

use crate::context::Context;
use crate::fault::NlFault;
use crate::memory::MemoryState;
use crate::memory_ffi::{NlMemory, done, state};

const YAZ0_SIZE_OFFSET: u32 = 0x04;
const YAZ0_DATA_OFFSET: u32 = 0x10;
/// What a call counts as, plus one instruction for every few decoded bytes.
const YAZ0_CALL_COST: u64 = 32;
const YAZ0_BYTES_PER_INSTRUCTION: u32 = 8;

/// Yaz0 (SZS), which costs billions of guest instructions a boot when the guest
/// decodes it. The stream at r4 is decoded to r3, and r3 returns the decoded size. A copy
/// that would overrun that size ends the call without being made, as the
/// guest's own decoder does.
fn yaz0_decode(context: &mut Context, memory: &MemoryState) -> Result<(), NlFault> {
    let cpu = &mut context.cpu;
    if std::env::var_os("NWIIU_YAZ0_TRACE").is_some() {
        eprintln!("YAZ0-HLE dst={:08X} src={:08X}", cpu.gpr[3], cpu.gpr[4]);
    }
    let pc = cpu.pc;
    let mut target = cpu.gpr[3];
    let mut source = cpu.gpr[4];
    let size = memory.read32(source.wrapping_add(YAZ0_SIZE_OFFSET), pc)?;
    source = source.wrapping_add(YAZ0_DATA_OFFSET);
    let mut next = || {
        let byte = memory.read8(source, pc);
        source = source.wrapping_add(1);
        byte
    };
    let mut remaining = i64::from(size);
    let mut flags = 0u32;
    let mut flag_bits = 0;
    while remaining > 0 {
        if flag_bits == 0 {
            flags = next()?.into();
            flag_bits = 8;
        }
        if flags & 0x80 != 0 {
            memory.write8(target, next()?, pc)?;
            target = target.wrapping_add(1);
            remaining -= 1;
        } else {
            let first = u32::from(next()?);
            let second = u32::from(next()?);
            let distance = (((first & 0x0F) << 8) | second) + 1;
            let mut length = first >> 4;
            if length == 0 {
                length = u32::from(next()?) + 0x10;
            }
            length += 2;
            remaining -= i64::from(length);
            if remaining < 0 {
                break;
            }
            for _ in 0..length {
                let byte = memory.read8(target.wrapping_sub(distance), pc)?;
                memory.write8(target, byte, pc)?;
                target = target.wrapping_add(1);
            }
        }
        flags <<= 1;
        flag_bits -= 1;
    }
    cpu.gpr[3] = size;
    cpu.instruction_count += YAZ0_CALL_COST + u64::from(size / YAZ0_BYTES_PER_INSTRUCTION);
    cpu.pc = cpu.lr;
    Ok(())
}

/// # Safety
/// `cpu` must be the runtime's `CPUContext` and `memory` its `GuestMemory`,
/// neither in other use, and `fault` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_native_yaz0_decode(
    cpu: *mut c_void,
    memory: *mut NlMemory,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        done(
            yaz0_decode(&mut *cpu.cast::<Context>(), state(memory)),
            fault,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::NlPermissions;

    const STREAM: u32 = 0x1000;
    const TARGET: u32 = 0x1800;

    /// Decodes `data`, which stands for `size` bytes, out of one page.
    fn decode(size: u32, data: &[u8]) -> (Context, MemoryState, Result<(), NlFault>) {
        let mut memory = MemoryState::default();
        let permissions = NlPermissions {
            readable: true,
            writable: true,
            executable: false,
        };
        memory.map(STREAM, 0x1000, permissions, &[]).ok().unwrap();
        memory.write32(STREAM + 4, size, 0).unwrap();
        memory.write_bytes(STREAM + 0x10, data, 0).unwrap();
        // SAFETY: a context is plain data, and zero is a value of each field.
        let mut context: Context = unsafe { std::mem::zeroed() };
        context.cpu.gpr[3] = TARGET;
        context.cpu.gpr[4] = STREAM;
        let result = yaz0_decode(&mut context, &memory);
        (context, memory, result)
    }

    #[test]
    fn a_back_reference_repeats_what_was_written() {
        let (context, memory, result) = decode(5, &[0x80, b'a', 0x20, 0x00]);
        assert!(result.is_ok());
        let mut output = [0; 5];
        memory.read_bytes(TARGET, &mut output, 0).unwrap();
        assert_eq!((&output, context.cpu.gpr[3]), (b"aaaaa", 5));
    }

    #[test]
    fn a_copy_past_the_size_is_not_made() {
        let (_, memory, result) = decode(3, &[0x80, b'a', 0x20, 0x00]);
        assert!(result.is_ok());
        assert_eq!(memory.read8(TARGET + 1, 0).unwrap(), 0);
    }

    #[test]
    fn literals_and_a_long_back_reference_expand_to_the_size() {
        let data = [0xE0, b'A', b'B', b'C', 0x70, 0x02, 0x00, 0x00, 0x05, 0x00];
        let (context, memory, result) = decode(35, &data);
        assert!(result.is_ok());
        let mut output = [0; 12];
        memory.read_bytes(TARGET, &mut output, 0).unwrap();
        assert_eq!((&output, context.cpu.gpr[3]), (b"ABCABCABCABC", 35));
    }

    #[test]
    fn a_back_reference_reaches_past_256_bytes() {
        // Two literals, a run of 273, then three bytes from 257 back.
        let data = [0xC0, b'x', b'y', 0x00, 0x01, 0xFF, 0x11, 0x00];
        let (_, memory, result) = decode(278, &data);
        assert!(result.is_ok());
        let mut output = [0; 3];
        memory.read_bytes(TARGET + 275, &mut output, 0).unwrap();
        assert_eq!(&output, b"xyx");
    }

    #[test]
    fn nothing_is_written_past_the_size() {
        let (_, memory, result) = decode(1, &[0xC0, b'a', b'b']);
        assert!(result.is_ok());
        assert_eq!(memory.read8(TARGET + 1, 0).unwrap(), 0);
    }

    #[test]
    fn a_refused_write_leaves_the_registers() {
        let (mut context, memory, _) = decode(1, &[0x80, b'a']);
        context.cpu.gpr[3] = 0x9000;
        let result = yaz0_decode(&mut context, &memory);
        assert_eq!(result.map_err(|fault| fault.address), Err(0x9000));
        assert_eq!(context.cpu.gpr[3], 0x9000);
    }
}
