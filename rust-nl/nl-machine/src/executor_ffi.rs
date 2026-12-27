//! The C interface of the executor, behind the runtime's `Executor`.
//!
//! Every function takes an `executor` that `nl_executor_new` filled in and
//! `nl_executor_free` has not seen, and the runtime's `CPUContext` and
//! `GuestMemory` where it asks for them.

use std::ffi::{c_char, c_void};
use std::ptr;

use crate::context::Context;
use crate::executor::{
    ExecutorState, Natives, NlDispatch, NlExecutor, NlExecutorHost, NlHleCall, NlSliceEnd, NlThunk,
    Trace, register_native, run_slice, step,
};
use crate::fault::NlFault;
use crate::flat;
use crate::memory_ffi::{NlMemory, done};

/// # Safety
/// `executor` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_new(executor: *mut NlExecutor, host: &'static NlExecutorHost) {
    let natives = Natives::default();
    let dispatch = NlDispatch {
        pages: natives.pages(),
        dispatched: 0,
    };
    let state = Box::new(ExecutorState {
        host,
        natives,
        trace: Trace::default(),
        dispatch,
        fallbacks: 0,
    });
    // SAFETY: the caller vouches for the pointer.
    unsafe { (*executor).state = Box::into_raw(state) };
}

/// # Safety
/// `executor` must be live or empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_free(executor: *mut NlExecutor) {
    // SAFETY: the state came from a box, and the handle forgets it.
    unsafe {
        let state = std::mem::replace(&mut (*executor).state, ptr::null_mut());
        if !state.is_null() {
            drop(Box::from_raw(state));
        }
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_register_native(
    executor: *mut NlExecutor,
    address: u32,
    count: u64,
    thunk: NlThunk,
) {
    // SAFETY: the caller vouches for the executor.
    unsafe { register_native(executor, address, count, thunk) };
}

/// Returns why the patch is refused, or null.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_register_patch(
    executor: *mut NlExecutor,
    address: u32,
    thunk: NlThunk,
) -> *const c_char {
    // SAFETY: the caller vouches for the executor.
    match unsafe { (*(*executor).state).natives.patch(address, thunk) } {
        Ok(()) => ptr::null(),
        Err(reason) => reason.as_ptr(),
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_is_patched(executor: *const NlExecutor, address: u32) -> bool {
    // SAFETY: the caller vouches for the executor.
    unsafe { (*(*executor).state).is_patched(address) }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_dispatch_count(executor: *const NlExecutor) -> u64 {
    // SAFETY: the caller vouches for the executor.
    unsafe { (*(*executor).state).dispatch.dispatched }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_fallback_count(executor: *const NlExecutor) -> u64 {
    // SAFETY: the caller vouches for the executor.
    unsafe { (*(*executor).state).fallbacks }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_set_trace(executor: *mut NlExecutor, enabled: bool) {
    // SAFETY: the caller vouches for the executor.
    unsafe { (*(*executor).state).trace.enabled = enabled };
}

/// Copies the traced calls, the oldest first, and returns their number.
///
/// # Safety
/// `calls` must have room for 32 and `truncated` be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_trace(
    executor: *const NlExecutor,
    calls: *mut NlHleCall,
    truncated: *mut bool,
) -> usize {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let trace = &(*(*executor).state).trace;
        let mut count = 0;
        if trace.enabled {
            let (ordered, lost) = trace.ordered();
            for call in ordered {
                calls.add(count).write(*call);
                count += 1;
            }
            truncated.write(lost);
        }
        count
    }
}

/// Good as long as the executor.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_executor_dispatch(executor: *mut NlExecutor) -> *mut NlDispatch {
    // SAFETY: the caller vouches for the executor.
    unsafe { &raw mut (*(*executor).state).dispatch }
}

/// # Safety
/// See the module. `fault` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_executor_step(
    executor: *mut NlExecutor,
    cpu: *mut c_void,
    memory: *mut NlMemory,
    fault: *mut NlFault,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { done(step(executor, cpu.cast::<Context>(), memory), fault) }
}

/// # Safety
/// See the module. `fault` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nl_executor_run_slice(
    executor: *mut NlExecutor,
    cpu: *mut c_void,
    memory: *mut NlMemory,
    endpoint: u64,
    thread: u32,
    fault: *mut NlFault,
) -> NlSliceEnd {
    let context = cpu.cast::<Context>();
    flat::set_context(context, memory);
    // SAFETY: the caller vouches for the pointers.
    unsafe { run_slice(executor, context, memory, endpoint, thread, fault) }
}
