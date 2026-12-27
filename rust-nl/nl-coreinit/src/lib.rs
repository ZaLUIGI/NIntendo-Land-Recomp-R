//! Coreinit heaps and time conversion helpers.

mod ffi;
mod heaps;
mod memory_ops;
mod sync;
mod time;

pub use heaps::{Heaps, base_heap};
pub use memory_ops::{memmove, memset, yaz0_decompress};
pub use sync::{NlSyncOutcome, NlSyncResult, Sync, WakeCallback};
pub use time::{NlCalendarTime, nanoseconds_to_ticks, ticks_to_calendar};
