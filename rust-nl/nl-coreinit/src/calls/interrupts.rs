//! The interrupt mask of each core.

use nl_guest::{Call, Fault, Guest, NlAccess};

use crate::state::{CORES, Shared};

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSDisableInterrupts",
        run: |shared, guest| set(shared, guest, |_| false),
    },
    Call {
        symbol: "OSEnableInterrupts",
        run: |shared, guest| set(shared, guest, |_| true),
    },
    Call {
        symbol: "OSRestoreInterrupts",
        run: |shared, guest| set(shared, guest, |argument| argument != 0),
    },
    Call {
        symbol: "OSIsInterruptEnabled",
        run: |shared, guest| {
            let core = running_core(guest)?;
            let enabled = shared.borrow().interrupts[core];
            guest.answer(u32::from(enabled))
        },
    },
];

fn running_core(guest: &mut Guest) -> Result<usize, Fault> {
    if guest.console.scheduled() {
        let core = guest.console.running()?.core as usize;
        if core < CORES {
            return Ok(core);
        }
    }
    let pc = guest.console.pc();
    Err(guest
        .memory
        .refuse("interrupt state requires Cafe core", pc, NlAccess::Read))
}

/// Sets the running core's mask from the argument and answers what it was.
fn set(shared: &Shared, guest: &mut Guest, enabled: fn(u32) -> bool) -> Result<(), Fault> {
    let core = running_core(guest)?;
    let enabled = enabled(guest.gpr[3]);
    let previous = std::mem::replace(&mut shared.borrow_mut().interrupts[core], enabled);
    guest.answer(u32::from(previous))
}
