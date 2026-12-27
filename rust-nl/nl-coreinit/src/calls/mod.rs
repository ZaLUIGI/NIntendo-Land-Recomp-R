//! The calls of the `coreinit` module that the runtime binds.

mod events;
mod heaps;
mod interrupts;
mod memory;
mod mutexes;
mod system;
#[cfg(test)]
mod tests;
mod threads;

use nl_guest::{Call, Fault, Guest, Library, Module, Name, NlAccess};

pub use mutexes::GHS_MUTEX;

use crate::state::Shared;

const STUB_CALLS: &[Call<()>] = &[Call::answers_zero("unrendered_stub")];

const GROUPS: &[&[Call<Shared>]] = &[
    threads::CALLS,
    mutexes::CALLS,
    events::CALLS,
    heaps::CALLS,
    memory::CALLS,
    system::CALLS,
    interrupts::CALLS,
];

struct CoreinitCalls(Shared);

impl CoreinitCalls {
    fn find(mut index: usize) -> &'static Call<Shared> {
        for group in GROUPS {
            if let Some(call) = group.get(index) {
                return call;
            }
            index -= group.len();
        }
        panic!("no such coreinit call");
    }
}

impl Library for CoreinitCalls {
    fn len(&self) -> usize {
        GROUPS.iter().map(|group| group.len()).sum()
    }

    fn name(&self, index: usize) -> Name {
        Name {
            module: "coreinit",
            symbol: Self::find(index).symbol,
        }
    }

    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault> {
        (Self::find(index).run)(&mut self.0, guest)
    }
}

/// The calls of `coreinit`, and the two the runtime provides alongside them.
pub fn libraries(state: Shared) -> Vec<Box<dyn Library>> {
    vec![
        Box::new(CoreinitCalls(state)),
        Box::new(Module::<()>::new("erreula", STUB_CALLS)),
        Box::new(Module::<()>::new("runtime", memory::RUNTIME_CALLS)),
    ]
}

/// Stops the title unless threads are scheduled. `address` and `width` say what
/// the call was about.
fn require_scheduler(
    guest: &mut Guest,
    reason: &str,
    address: u32,
    width: u32,
) -> Result<(), Fault> {
    if guest.console.scheduled() {
        return Ok(());
    }
    Err(guest
        .memory
        .refuse_sized(reason, address, width, NlAccess::Read))
}

/// Like `require_scheduler`, for a fault that points at the call itself.
fn require_scheduler_here(guest: &mut Guest, reason: &str) -> Result<(), Fault> {
    let pc = guest.console.pc();
    require_scheduler(guest, reason, pc, 4)
}

/// Writes a word that has to lie in a single mapping.
fn write_checked_word(guest: &mut Guest, address: u32, value: u32) -> Result<(), Fault> {
    guest.memory.check_whole(address, 4, NlAccess::Write)?;
    guest.write_word(address, value)
}

/// Reads a word that has to lie in a single mapping.
fn read_checked_word(guest: &mut Guest, address: u32) -> Result<u32, Fault> {
    guest.memory.check_whole(address, 4, NlAccess::Read)?;
    guest.read_word(address)
}
