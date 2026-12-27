//! The title's memory as the scheduler uses it, and why it refused something.

use std::cell::RefCell;
use std::ffi::CString;

use nl_guest::{Fault, Memory, NlAccess};
use nl_machine::{MemoryState, NlFault};
use nl_ppc::Access;

const WORD: u32 = 4;

/// A fault that the runtime has not thrown yet.
pub struct Refusal {
    reason: CString,
    address: u32,
    width: u32,
    pc: u32,
    access: u32,
}

impl Refusal {
    fn new(reason: &str, address: u32, width: u32, access: NlAccess) -> Self {
        Self {
            reason: CString::new(reason).unwrap_or_default(),
            address,
            width,
            pc: 0,
            access: as_access(access) as u32,
        }
    }

    /// Good as long as this refusal.
    pub fn fault(&self) -> NlFault {
        NlFault {
            reason: self.reason.as_ptr(),
            address: self.address,
            width: self.width,
            pc: self.pc,
            access: self.access,
        }
    }
}

impl From<NlFault> for Refusal {
    fn from(fault: NlFault) -> Self {
        // SAFETY: a fault of the memory points to a static, terminated text.
        let reason = unsafe { std::ffi::CStr::from_ptr(fault.reason) };
        Self {
            reason: reason.to_owned(),
            address: fault.address,
            width: fault.width,
            pc: fault.pc,
            access: fault.access,
        }
    }
}

fn as_access(access: NlAccess) -> Access {
    match access {
        NlAccess::Read => Access::Read,
        NlAccess::Write => Access::Write,
        NlAccess::Execute => Access::Execute,
    }
}

struct TitleMemory<'a> {
    memory: &'a MemoryState,
    refused: RefCell<Option<Refusal>>,
}

impl TitleMemory<'_> {
    fn note<T>(&self, result: Result<T, NlFault>) -> Result<T, Fault> {
        result.map_err(|fault| {
            *self.refused.borrow_mut() = Some(fault.into());
            Fault
        })
    }
}

impl Memory for TitleMemory<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        self.note(self.memory.read_bytes(address, bytes, 0))
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        self.note(self.memory.write_bytes(address, bytes, 0))
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let access = as_access(access);
        self.note(self.memory.validate_range(address, length, 0, access))
    }

    fn check_whole(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let access = as_access(access);
        self.note(self.memory.check(address, length, 0, access, true))
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.refuse_sized(reason, address, WORD, access)
    }

    fn refuse_sized(&mut self, reason: &str, address: u32, width: u32, access: NlAccess) -> Fault {
        *self.refused.get_mut() = Some(Refusal::new(reason, address, width, access));
        Fault
    }
}

/// Runs `work` on the title's memory and keeps what it was refused.
pub fn with_memory(
    memory: &MemoryState,
    work: impl FnOnce(&mut dyn Memory) -> Result<(), Fault>,
) -> Result<(), Refusal> {
    let mut title = TitleMemory {
        memory,
        refused: RefCell::new(None),
    };
    work(&mut title).map_err(|Fault| {
        let refused = title.refused.into_inner();
        refused.unwrap_or_else(|| Refusal::new("guest fault", 0, WORD, NlAccess::Read))
    })
}
