//! The C interface of the memory, behind the runtime's `GuestMemory`.
//!
//! Every function takes a `memory` that `nl_memory_new` filled in and
//! `nl_memory_free` has not seen. Functions that return `bool` report a fault
//! in `fault` and then return false.

use std::ffi::c_char;
use std::{ptr, slice};

use nl_ppc::Access;

use crate::fault::{NlFault, NlThrow, set_throw};
use crate::memory::{MemoryError, MemoryState, NlErrorKind, NlMemoryCallbacks, NlPermissions};

/// The first fields of the runtime's `GuestMemory`. Recompiled code reads
/// `flat_base` itself.
#[repr(C)]
pub struct NlMemory {
    pub flat_base: *const u8,
    pub state: *mut MemoryState,
}

#[repr(C)]
pub struct NlError {
    pub kind: NlErrorKind,
    pub message: *const c_char,
}

impl From<Result<(), MemoryError>> for NlError {
    fn from(result: Result<(), MemoryError>) -> Self {
        match result {
            Ok(()) => Self {
                kind: NlErrorKind::None,
                message: ptr::null(),
            },
            Err(error) => Self {
                kind: error.kind,
                message: error.message.as_ptr(),
            },
        }
    }
}

/// # Safety
/// `memory` must be a live `NlMemory`.
pub unsafe fn state<'a>(memory: *const NlMemory) -> &'a MemoryState {
    // SAFETY: the caller vouches for the handle.
    unsafe { &*(*memory).state }
}

/// # Safety
/// `value` and `fault` must be writable.
unsafe fn report<T>(result: Result<T, NlFault>, value: *mut T, fault: *mut NlFault) -> bool {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        match result {
            Ok(found) => value.write(found),
            Err(found) => {
                fault.write(found);
                return false;
            }
        }
    }
    true
}

/// # Safety
/// `fault` must be writable.
pub unsafe fn done(result: Result<(), NlFault>, fault: *mut NlFault) -> bool {
    let mut nothing = ();
    // SAFETY: the caller vouches for the fault.
    unsafe { report(result, &mut nothing, fault) }
}

/// # Safety
/// `data` must point to `length` bytes, or `length` must be 0.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if length == 0 {
        return &[];
    }
    // SAFETY: the caller vouches for the range.
    unsafe { slice::from_raw_parts(data, length) }
}

fn access_of(access: u32) -> Access {
    match access {
        0 => Access::Read,
        1 => Access::Write,
        _ => Access::Execute,
    }
}

/// Fills in `memory`, with the callbacks' memory if there are any. `throw` is
/// how faults leave recompiled code.
///
/// # Safety
/// `memory` must be writable and `callbacks` null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_new(
    memory: *mut NlMemory,
    callbacks: *const NlMemoryCallbacks,
    throw: NlThrow,
) -> NlError {
    set_throw(throw);
    // SAFETY: the caller vouches for the pointer.
    let made = match unsafe { callbacks.as_ref() } {
        Some(callbacks) => MemoryState::with_callbacks(callbacks),
        None => Ok(MemoryState::default()),
    };
    let result = made.map(|state| {
        let handle = NlMemory {
            flat_base: state.flat_base(),
            state: Box::into_raw(Box::new(state)),
        };
        // SAFETY: the caller vouches for the pointer.
        unsafe { memory.write(handle) };
    });
    result.into()
}

/// # Safety
/// `memory` must be a live `NlMemory` or an empty one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_free(memory: *mut NlMemory) {
    // SAFETY: the state came from a box, and the handle forgets it.
    unsafe {
        let state = std::mem::replace(&mut (*memory).state, ptr::null_mut());
        if !state.is_null() {
            drop(Box::from_raw(state));
        }
    }
}

/// # Safety
/// `initial` must point to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_map(
    memory: *mut NlMemory,
    address: u32,
    size: u32,
    permissions: NlPermissions,
    initial: *const u8,
    length: usize,
) -> NlError {
    // SAFETY: the caller vouches for the handle and the bytes.
    unsafe {
        let initial = bytes(initial, length);
        (*(*memory).state)
            .map(address, size, permissions, initial)
            .into()
    }
}

/// # Safety
/// No other thread may use the memory during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_use_flat_space(memory: *mut NlMemory) -> NlError {
    // SAFETY: the caller vouches for the handle.
    unsafe {
        let state = &mut *(*memory).state;
        let result = state.use_flat_space();
        (*memory).flat_base = state.flat_base();
        result.into()
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_mapped_bytes(memory: *const NlMemory) -> u64 {
    // SAFETY: the caller vouches for the handle.
    unsafe { state(memory).mapped_bytes() }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_resident_bytes(memory: *const NlMemory) -> u64 {
    // SAFETY: the caller vouches for the handle.
    unsafe { state(memory).resident_bytes() }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_read8(
    memory: *const NlMemory,
    address: u32,
    pc: u32,
    value: *mut u8,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { report(state(memory).read8(address, pc), value, fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_write8(
    memory: *mut NlMemory,
    address: u32,
    value: u8,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).write8(address, value, pc), fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_read16(
    memory: *const NlMemory,
    address: u32,
    pc: u32,
    value: *mut u16,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { report(state(memory).read16(address, pc), value, fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_write16(
    memory: *mut NlMemory,
    address: u32,
    value: u16,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).write16(address, value, pc), fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_read32(
    memory: *const NlMemory,
    address: u32,
    pc: u32,
    value: *mut u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { report(state(memory).read32(address, pc), value, fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_write32(
    memory: *mut NlMemory,
    address: u32,
    value: u32,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).write32(address, value, pc), fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_read64(
    memory: *const NlMemory,
    address: u32,
    pc: u32,
    value: *mut u64,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { report(state(memory).read64(address, pc), value, fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_write64(
    memory: *mut NlMemory,
    address: u32,
    value: u64,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).write64(address, value, pc), fault) }
}

/// # Safety
/// `output` must have room for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_read_bytes(
    memory: *const NlMemory,
    address: u32,
    output: *mut u8,
    length: usize,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers and the range.
    unsafe {
        let output = if length == 0 {
            &mut []
        } else {
            slice::from_raw_parts_mut(output, length)
        };
        done(state(memory).read_bytes(address, output, pc), fault)
    }
}

/// # Safety
/// `input` must point to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_write_bytes(
    memory: *mut NlMemory,
    address: u32,
    input: *const u8,
    length: usize,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers and the range.
    unsafe {
        let input = bytes(input, length);
        done(state(memory).write_bytes(address, input, pc), fault)
    }
}

/// # Safety
/// `pattern` must point to `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_fill(
    memory: *mut NlMemory,
    address: u32,
    size: u32,
    pattern: *const u8,
    length: usize,
    pc: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers and the range.
    unsafe {
        let pattern = bytes(pattern, length);
        done(state(memory).fill(address, size, pattern, pc), fault)
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_validate(
    memory: *const NlMemory,
    address: u32,
    width: u32,
    pc: u32,
    access: u32,
    fault: *mut NlFault,
) -> bool {
    let access = access_of(access);
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).check(address, width, pc, access, true), fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_memory_validate_range(
    memory: *const NlMemory,
    address: u32,
    size: u32,
    pc: u32,
    access: u32,
    fault: *mut NlFault,
) -> bool {
    let access = access_of(access);
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        done(
            state(memory).validate_range(address, size, pc, access),
            fault,
        )
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_fetch32(
    memory: *const NlMemory,
    address: u32,
    value: *mut u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { report(state(memory).fetch32(address), value, fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_patch16(
    memory: *mut NlMemory,
    address: u32,
    value: u16,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).patch16(address, value), fault) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_memory_patch32(
    memory: *mut NlMemory,
    address: u32,
    value: u32,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(state(memory).patch32(address, value), fault) }
}
