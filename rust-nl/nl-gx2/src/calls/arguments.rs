//! Reading a call's arguments from registers, the stack and guest structures.

use nl_guest::{Fault, Guest, NlAccess};

use crate::memory::refuse;

const REGISTER_ARGUMENTS: usize = 8;
/// Later arguments follow the caller's back chain and saved link register.
const STACK_ARGUMENT_OFFSET: u32 = 8;

pub fn integers<const N: usize>(guest: &mut Guest) -> Result<[u32; N], Fault> {
    let mut arguments = [0; N];
    let (registers, stack) = arguments.split_at_mut(N.min(REGISTER_ARGUMENTS));
    registers.copy_from_slice(&guest.gpr[3..3 + registers.len()]);
    if stack.is_empty() {
        return Ok(arguments);
    }
    let bytes = stack.len() as u32 * 4;
    let top = guest.gpr[1];
    let Some(address) = top.checked_add(STACK_ARGUMENT_OFFSET) else {
        return Err(bad_stack(guest, top));
    };
    if u64::from(address) + u64::from(bytes) > 1 << 32 {
        return Err(bad_stack(guest, top));
    }
    guest.memory.check(address, bytes, NlAccess::Read)?;
    for (index, slot) in stack.iter_mut().enumerate() {
        *slot = guest.read_word(address + index as u32 * 4)?;
    }
    Ok(arguments)
}

fn bad_stack(guest: &mut Guest, top: u32) -> Fault {
    let reason = "invalid Cafe stack argument area";
    refuse(guest.memory, reason, top, NlAccess::Read)
}

/// The bit patterns of the single-precision arguments.
pub fn floats<const N: usize>(guest: &Guest) -> [u32; N] {
    std::array::from_fn(|index| (f64::from_bits(guest.fpr[1 + index][0]) as f32).to_bits())
}

/// The words of the structure that register 3 points at.
pub fn structure<const N: usize>(guest: &mut Guest) -> Result<[u32; N], Fault> {
    let address = guest.gpr[3];
    guest.memory.check(address, N as u32 * 4, NlAccess::Read)?;
    let mut words = [0; N];
    for (index, word) in words.iter_mut().enumerate() {
        *word = guest.read_word(address.wrapping_add(index as u32 * 4))?;
    }
    Ok(words)
}
