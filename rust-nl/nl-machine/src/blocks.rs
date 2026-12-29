//! What recompiled code calls, declared in nl-ppc/src/host.rs. A refused
//! access unwinds with the runtime's exception.

use std::ffi::{c_char, c_void};

use nl_ppc::Access;

use crate::context::Context;
use crate::executor::{NlExecutor, NlThunk};
use crate::fault::{NlFault, raise};
use crate::memory_ffi::{NlMemory, state};

fn or_raise<T>(result: Result<T, NlFault>) -> T {
    match result {
        Ok(value) => value,
        Err(fault) => raise(fault),
    }
}

// `memory` is the runtime's `GuestMemory` that the block was given.
macro_rules! accessors {
    ($read:ident, $write:ident, $value:ty, $load:ident, $store:ident) => {
        #[unsafe(no_mangle)]
        extern "C-unwind" fn $read(memory: *const NlMemory, address: u32, pc: u32) -> $value {
            // SAFETY: recompiled code hands back the pointer it was given.
            or_raise(unsafe { state(memory) }.$load(address, pc))
        }

        #[unsafe(no_mangle)]
        extern "C-unwind" fn $write(memory: *mut NlMemory, address: u32, value: $value, pc: u32) {
            // SAFETY: as for reading.
            or_raise(unsafe { state(memory) }.$store(address, value, pc));
        }
    };
}

accessors!(nl_ppc_read8, nl_ppc_write8, u8, read8, write8);
accessors!(nl_ppc_read16, nl_ppc_write16, u16, read16, write16);
accessors!(nl_ppc_read32, nl_ppc_write32, u32, read32, write32);
accessors!(nl_ppc_read64, nl_ppc_write64, u64, read64, write64);

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_check(
    memory: *const NlMemory,
    address: u32,
    size: u32,
    pc: u32,
    access: Access,
) {
    // SAFETY: recompiled code hands back the pointer it was given.
    or_raise(unsafe { state(memory) }.validate_range(address, size, pc, access));
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_has_patch(executor: *const NlExecutor, start: u32, end: u32) -> bool {
    // SAFETY: the executor put itself into the processor state.
    unsafe { (*(*executor).state).natives.has_patch(start, end) }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_call(
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut c_void,
    after: u32,
) -> bool {
    // SAFETY: recompiled code hands back the pointers it was given.
    unsafe { crate::executor::call(executor, context, memory, after) }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_register(
    executor: *mut NlExecutor,
    address: u32,
    count: u64,
    thunk: NlThunk,
) {
    // SAFETY: the runtime passes its executor to the registering function.
    unsafe { crate::executor::register_native(executor, address, count, thunk) };
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_fault(
    reason: *const c_char,
    address: u32,
    width: u32,
    pc: u32,
    access: Access,
) -> ! {
    raise(NlFault {
        reason,
        address,
        width,
        pc,
        access: access as u32,
    })
}
