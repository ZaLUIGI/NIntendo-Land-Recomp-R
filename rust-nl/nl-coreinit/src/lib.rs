//! The coreinit library: its state, its calls, and what the runtime asks of it.

mod calls;
mod ffi;
mod heaps;
mod memory_ops;
mod state;
mod sync;
mod sys;
mod time;

pub use ffi::{NlCoreinit, NlFontStatus, nl_coreinit_free, nl_coreinit_new};
pub use sys::init_boot_thread;
