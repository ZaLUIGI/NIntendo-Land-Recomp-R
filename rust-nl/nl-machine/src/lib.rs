//! The game's memory and the executor that runs its code: recompiled blocks
//! where there are any, an interpreter for everything else.

mod blocks;
mod context;
mod executor;
mod executor_ffi;
mod fault;
mod flat;
mod float_mode;
mod interpreter;
mod memory;
mod memory_ffi;
mod native;
mod pages;
#[cfg(test)]
mod tests;

pub use context::{Context, MaybeWord};
pub use executor::{
    NlBlockSlot, NlDispatch, NlExecutor, NlExecutorHost, NlHleCall, NlHleResult, NlImport,
    NlSliceEnd, NlThunk, NlWork, TRACE_CAPACITY,
};
pub use executor_ffi::{
    nl_executor_dispatch, nl_executor_dispatch_count, nl_executor_fallback_count, nl_executor_free,
    nl_executor_is_patched, nl_executor_new, nl_executor_register_native,
    nl_executor_register_patch, nl_executor_run_slice, nl_executor_set_trace, nl_executor_step,
    nl_executor_trace,
};
pub use fault::{NlFault, NlThrow, raise, set_throw};
pub use memory::NlPermissions;
pub use memory::{MemoryError, MemoryState};
pub use memory_ffi::{NlMemory, nl_memory_free, nl_memory_map, nl_memory_new, state};
pub use native::nl_native_yaz0_decode;
