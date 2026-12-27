//! The game's memory and the executor that runs its code: recompiled blocks
//! where there are any, an interpreter for everything else.

mod blocks;
mod context;
mod executor;
mod executor_ffi;
mod fault;
mod flat;
mod interpreter;
mod memory;
mod memory_ffi;
mod native;
mod pages;
#[cfg(test)]
mod tests;

pub use context::{Context, MaybeWord};
pub use executor::{NlExecutor, NlSliceEnd};
pub use executor_ffi::nl_executor_run_slice;
pub use fault::NlFault;
pub use memory::MemoryState;
pub use memory::NlPermissions;
pub use memory_ffi::{NlMemory, nl_memory_free, nl_memory_map, nl_memory_new, state};
