//! What the runtime provides to recompiled code.

use std::ffi::{CStr, c_char, c_void};
use std::sync::LazyLock;

use crate::{Access, Cpu, Memory};

/// The runtime's executor, which only it can look into.
#[repr(transparent)]
pub struct Executor(c_void);

/// Runs recompiled code from the current program counter on.
pub type Thunk = extern "C-unwind" fn(&mut Cpu, &mut Memory);

// SAFETY: the runtime defines these with the same signatures. They accept any
// address, and a refused access unwinds.
unsafe extern "C-unwind" {
    pub safe fn nl_ppc_read8(memory: &Memory, address: u32, pc: u32) -> u8;
    pub safe fn nl_ppc_read16(memory: &Memory, address: u32, pc: u32) -> u16;
    pub safe fn nl_ppc_read32(memory: &Memory, address: u32, pc: u32) -> u32;
    pub safe fn nl_ppc_read64(memory: &Memory, address: u32, pc: u32) -> u64;
    pub safe fn nl_ppc_write8(memory: &mut Memory, address: u32, value: u8, pc: u32);
    pub safe fn nl_ppc_write16(memory: &mut Memory, address: u32, value: u16, pc: u32);
    pub safe fn nl_ppc_write32(memory: &mut Memory, address: u32, value: u32, pc: u32);
    pub safe fn nl_ppc_write64(memory: &mut Memory, address: u32, value: u64, pc: u32);
    pub safe fn nl_ppc_check(memory: &Memory, address: u32, size: u32, pc: u32, access: Access);

    pub safe fn nl_ppc_has_patch(executor: &Executor, start: u32, end: u32) -> bool;
    pub safe fn nl_ppc_call(
        executor: &Executor,
        cpu: &mut Cpu,
        memory: &mut Memory,
        after: u32,
    ) -> bool;
    pub safe fn nl_ppc_register(executor: &mut Executor, address: u32, count: u64, thunk: Thunk);
    /// Comes with the recompiled title, whose profile names the hooks.
    safe fn nl_recompiled_hook(address: u32) -> Option<Thunk>;
    fn nl_ppc_fault(reason: *const c_char, address: u32, width: u32, pc: u32, access: Access) -> !;
}

impl Executor {
    /// Makes `thunk` answer for the block of `count` instructions at `address`.
    #[inline]
    pub fn register(&mut self, address: u32, count: u64, thunk: Thunk) {
        nl_ppc_register(self, address, count, thunk);
    }
}

/// A function of the host that stands in for the block at an address.
pub struct Hook {
    address: u32,
    thunk: LazyLock<Option<Thunk>>,
}

impl Hook {
    /// `find` is `|| Hook::find(address)`.
    #[inline]
    pub const fn new(address: u32, find: fn() -> Option<Thunk>) -> Self {
        Self {
            address,
            thunk: LazyLock::new(find),
        }
    }

    #[inline]
    pub fn find(address: u32) -> Option<Thunk> {
        nl_recompiled_hook(address)
    }

    /// Returns whether the hook did the work. One that leaves the program
    /// counter where it was wants the block to run.
    #[inline]
    pub fn run(&self, cpu: &mut Cpu, memory: &mut Memory) -> bool {
        let Some(thunk) = *self.thunk else {
            return false;
        };
        thunk(cpu, memory);
        let moved = cpu.pc != self.address;
        if moved {
            // The caller reads no progress as a refusal.
            cpu.count();
        }
        moved
    }
}

#[inline]
pub fn fault(reason: &'static CStr, address: u32, width: u32, pc: u32, access: Access) -> ! {
    // SAFETY: the reason is zero-terminated and lives forever.
    unsafe { nl_ppc_fault(reason.as_ptr(), address, width, pc, access) }
}

/// Reports an instruction that cannot be carried out.
#[inline]
pub fn refuse(cpu: &Cpu, reason: &'static CStr) -> ! {
    fault(reason, cpu.pc, 4, cpu.pc, Access::Execute)
}
