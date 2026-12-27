//! A refused access or instruction, and how it leaves recompiled code.

use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

use nl_ppc::Access;

/// What the runtime turns into its `GuestFault`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NlFault {
    /// Zero-terminated and never freed.
    pub reason: *const c_char,
    pub address: u32,
    pub width: u32,
    pub pc: u32,
    /// 0 read, 1 write, 2 execute.
    pub access: u32,
}

impl NlFault {
    pub fn new(reason: &'static CStr, address: u32, width: u32, pc: u32, access: Access) -> Self {
        Self {
            reason: reason.as_ptr(),
            address,
            width,
            pc,
            access: access as u32,
        }
    }

    /// A fault of the instruction at `pc` itself.
    pub fn instruction(reason: &'static CStr, pc: u32) -> Self {
        Self::new(reason, pc, 4, pc, Access::Execute)
    }
}

/// Throws the runtime's exception for a fault.
pub type NlThrow = unsafe extern "C-unwind" fn(*const NlFault) -> !;

static THROW: OnceLock<NlThrow> = OnceLock::new();

pub fn set_throw(throw: NlThrow) {
    THROW.get_or_init(|| throw);
}

/// The one way a fault unwinds: through the recompiled code that asked.
#[cold]
pub fn raise(fault: NlFault) -> ! {
    let throw = THROW.get().expect("the runtime creates memory first");
    // SAFETY: the runtime's function only reads the fault.
    unsafe { throw(&fault) }
}
