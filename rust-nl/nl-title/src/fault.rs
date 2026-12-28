//! How a fault leaves guest code: it unwinds as a panic payload of its own,
//! which the panic hook never sees.

use std::any::Any;
use std::ffi::CStr;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use nl_kernel::Refusal;
use nl_machine::{NlFault, set_throw};

/// A refused access or instruction, with its reason copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestFault {
    pub reason: String,
    pub address: u32,
    pub width: u32,
    pub pc: u32,
    pub access: u32,
}

impl From<NlFault> for GuestFault {
    fn from(fault: NlFault) -> Self {
        // SAFETY: a fault's reason is zero-terminated and still there.
        let reason = unsafe { CStr::from_ptr(fault.reason) };
        Self {
            reason: reason.to_string_lossy().into_owned(),
            address: fault.address,
            width: fault.width,
            pc: fault.pc,
            access: fault.access,
        }
    }
}

impl From<Refusal> for GuestFault {
    fn from(refusal: Refusal) -> Self {
        refusal.fault().into()
    }
}

/// What ends a call of guest code or of a library before its time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The title did something the console refuses: it stops with a report.
    Fault(GuestFault),
    /// The program cannot go on.
    Error(String),
}

impl Failure {
    pub fn message(self) -> String {
        match self {
            Self::Fault(fault) => fault.reason,
            Self::Error(message) => message,
        }
    }
}

impl From<NlFault> for Failure {
    fn from(fault: NlFault) -> Self {
        Self::Fault(fault.into())
    }
}

impl From<nl_kernel::Error> for Failure {
    fn from(error: nl_kernel::Error) -> Self {
        match error {
            nl_kernel::Error::Refused(refusal) => Self::Fault(refusal.into()),
            other => Self::Error(other.message().to_string_lossy().into_owned()),
        }
    }
}

/// The payload of a fault on its way through native code.
struct Unwinding(GuestFault);

unsafe extern "C-unwind" fn unwind(fault: *const NlFault) -> ! {
    // SAFETY: nl-machine hands over a fault that lives until this unwinds.
    let fault = unsafe { *fault };
    resume_unwind(Box::new(Unwinding(fault.into())))
}

/// Makes faults of nl-machine unwind to `guarded`.
pub fn install() {
    set_throw(unwind);
}

fn fault_of(payload: Box<dyn Any + Send>) -> GuestFault {
    match payload.downcast::<Unwinding>() {
        Ok(unwinding) => unwinding.0,
        // A panic goes on its way.
        Err(panic) => resume_unwind(panic),
    }
}

/// Runs `work`, which may hold native blocks, and catches the fault that leaves
/// it. The state of a title stays as the fault found it.
pub fn guarded(work: impl FnOnce()) -> Result<(), GuestFault> {
    catch_unwind(AssertUnwindSafe(work)).map_err(fault_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_ppc::Access;

    #[test]
    fn a_fault_is_caught_with_what_it_says() {
        install();
        let raised = NlFault::new(c"unmapped", 8, 4, 12, Access::Write);
        let caught = guarded(|| nl_machine::raise(raised));
        assert_eq!(caught, Err(raised.into()));
    }

    #[test]
    #[should_panic(expected = "a real one")]
    fn a_panic_is_not_taken_for_a_fault() {
        let _ = guarded(|| panic!("a real one"));
    }
}
