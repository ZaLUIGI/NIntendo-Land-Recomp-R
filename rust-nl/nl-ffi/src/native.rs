//! The core's hooks as functions the runtime runs in place of guest code, on
//! the processor and memory of the thread that reached them.

use std::ffi::c_void;

use nl_machine::{Context, MemoryState, NlMemory, state};

use crate::guest::{Guest, HookMemory};
use crate::session;

struct Access<'a> {
    memory: &'a MemoryState,
    pc: u32,
}

impl HookMemory for Access<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> bool {
        self.memory.read_bytes(address, bytes, self.pc).is_ok()
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> bool {
        self.memory.write_bytes(address, bytes, self.pc).is_ok()
    }
}

/// Gives a hook the registers and the memory, and takes the registers back. A
/// range the memory refuses is for the hook to leave alone.
fn call(context: &mut Context, memory: &MemoryState, hook: impl FnOnce(&mut Guest)) {
    let mut access = Access {
        memory,
        pc: context.cpu.pc,
    };
    let mut guest = Guest {
        gpr: context.cpu.gpr,
        memory: &mut access,
    };
    hook(&mut guest);
    context.cpu.gpr = guest.gpr;
}

/// # Safety
/// `cpu` must be the runtime's `CPUContext` and `memory` its `GuestMemory`,
/// neither in other use.
unsafe fn run(cpu: *mut c_void, memory: *mut NlMemory, hook: impl FnOnce(&mut Guest)) {
    // SAFETY: the caller vouches for the pointers.
    unsafe { call(&mut *cpu.cast::<Context>(), state(memory), hook) }
}

/// Runs at the start of the game's end-of-frame routine.
///
/// # Safety
/// `cpu` must be the runtime's `CPUContext` and `memory` its `GuestMemory`,
/// neither in other use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_native_frame_tick(cpu: *mut c_void, memory: *mut NlMemory) {
    // SAFETY: the caller vouches for the pointers.
    unsafe { run(cpu, memory, |_| session::lock().frame_ended()) }
}

/// Runs when the game's GamePad read returns, before the game looks at what
/// it got.
///
/// # Safety
/// As for `nl_native_frame_tick`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_native_gamepad_read(cpu: *mut c_void, memory: *mut NlMemory) {
    // SAFETY: the caller vouches for the pointers.
    unsafe { run(cpu, memory, |guest| session::lock().gamepad_read(guest)) }
}

/// Runs when the game's Wii Remote read returns, before the game looks at
/// what it got.
///
/// # Safety
/// As for `nl_native_frame_tick`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_native_remote_read(cpu: *mut c_void, memory: *mut NlMemory) {
    // SAFETY: the caller vouches for the pointers.
    unsafe { run(cpu, memory, |guest| session::lock().remote_read(guest)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_machine::NlPermissions;

    const DATA: u32 = 0x1000;
    const UNMAPPED: u32 = 0x9000;

    fn run_on(hook: impl FnOnce(&mut Guest)) -> (Box<Context>, MemoryState) {
        let mut memory = MemoryState::default();
        let read_write = NlPermissions {
            readable: true,
            writable: true,
            executable: false,
        };
        memory.map(DATA, 0x1000, read_write, &[]).unwrap();
        // SAFETY: zero is a value of every field of the processor state.
        let mut context: Box<Context> = Box::new(unsafe { std::mem::zeroed() });
        call(&mut context, &memory, hook);
        (context, memory)
    }

    #[test]
    fn a_hook_writes_guest_memory_and_registers() {
        let (context, memory) = run_on(|guest| {
            assert!(guest.replace_first_sample(DATA, DATA + 0x100, &[1, 2, 3]));
        });
        let mut bytes = [0; 3];
        memory.read_bytes(DATA, &mut bytes, 0).unwrap();
        assert_eq!(bytes, [1, 2, 3]);
        assert_eq!(context.cpu.gpr[crate::guest::SAMPLES_READ], 1);
    }

    #[test]
    fn a_hook_is_refused_an_unmapped_address() {
        run_on(|guest| {
            assert!(!guest.read_bytes(UNMAPPED, &mut [0; 4]));
            assert!(!guest.write_word(UNMAPPED, 1));
        });
    }
}
