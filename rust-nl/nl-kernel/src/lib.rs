//! Shares one host thread between the console's three cores.
//!
//! Each core gets one turn per round and gives it to its most important ready
//! thread. Titles rely on that order: a lesser thread never runs on a core
//! while a more important one is ready there.
//!
//! The scheduler keeps the processor state of each thread, runs it for a turn
//! and writes what changed to the title's memory.

mod alarms;
mod callbacks;
mod ffi;
mod machine;
mod round;
mod run;
mod scheduler;
#[cfg(test)]
mod scheduler_tests;
#[cfg(test)]
mod tests;
mod threads;
mod title_memory;

pub use ffi::NlThread;
pub use run::Stop;
pub use scheduler::{Error, NlScheduler, NlSchedulerParts};
pub use threads::NlThreadState;
pub use title_memory::Refusal;

/// A title starts on the main core and stays there. Titles keep separate data
/// for each core, so moving this thread would make it share another's.
pub const NL_MAIN_THREAD_AFFINITY: u8 = 0b010;

#[cfg(test)]
use machine::Machine;
#[cfg(test)]
use threads::Thread;
