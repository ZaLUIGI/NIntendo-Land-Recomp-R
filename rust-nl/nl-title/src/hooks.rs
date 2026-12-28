//! The functions of a title that a profile binds by name.

use std::ffi::c_void;

use nl_machine::{NlFault, NlMemory, nl_native_yaz0_decode, raise};
use nl_ppc::Access;

/// Stands in for the block at an address: `cpu` and `memory` are those of the
/// thread that reached it.
pub type NativeThunk = unsafe extern "C-unwind" fn(cpu: *mut c_void, memory: *mut c_void);

unsafe extern "C-unwind" fn yaz0_decode(cpu: *mut c_void, memory: *mut c_void) {
    let mut fault = NlFault::new(c"", 0, 0, 0, Access::Read);
    // SAFETY: the executor passes its processor state and memory.
    let done = unsafe { nl_native_yaz0_decode(cpu, memory.cast::<NlMemory>(), &mut fault) };
    if !done {
        raise(fault);
    }
}

/// The core's hooks work on the processor and the memory as they are.
#[cfg(feature = "core-hooks")]
macro_rules! core_hook {
    ($name:ident, $hook:ident) => {
        unsafe extern "C-unwind" fn $name(cpu: *mut c_void, memory: *mut c_void) {
            // SAFETY: the executor passes its processor state and memory.
            unsafe { nl_core::$hook(cpu, memory.cast::<NlMemory>()) }
        }
    };
}

#[cfg(feature = "core-hooks")]
core_hook!(frame_tick, nl_native_frame_tick);
#[cfg(feature = "core-hooks")]
core_hook!(remote_read, nl_native_remote_read);
#[cfg(feature = "core-hooks")]
core_hook!(gamepad_read, nl_native_gamepad_read);

/// The names that `nwiiu-recompile` accepts.
const HOOKS: &[(&[u8], NativeThunk)] = &[
    (b"Yaz0Decode", yaz0_decode),
    #[cfg(feature = "core-hooks")]
    (b"nl_frame_tick", frame_tick),
    #[cfg(feature = "core-hooks")]
    (b"nl_padscore_hook", remote_read),
    #[cfg(feature = "core-hooks")]
    (b"nl_vpad_hook", gamepad_read),
];

pub fn find_native_hook(name: &[u8]) -> Option<NativeThunk> {
    let found = HOOKS.iter().find(|(known, _)| *known == name);
    found.map(|&(_, thunk)| thunk)
}

pub fn native_hook_names() -> impl Iterator<Item = &'static [u8]> {
    HOOKS.iter().map(|&(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_hook_names_are_bound() {
        assert!(find_native_hook(b"Yaz0Decode").is_some());
        assert!(find_native_hook(b"NoSuchHook").is_none());
        assert!(native_hook_names().any(|name| name == b"Yaz0Decode"));
    }
}
