//! What the executor of nl-machine asks of the title.

use std::ffi::c_void;

use nl_guest::NlText;
use nl_machine::{
    Context, NlExecutor, NlExecutorHost, NlHleResult, NlImport, NlThunk, NlWork, run_blocks,
};
use nl_ppc::Cpu;

use crate::calls::Action;
use crate::fault::{Failure, guarded};
use crate::title::Core;

/// Where a context names its executor: the last field recompiled code knows.
const EXECUTOR_OFFSET: usize = size_of::<Cpu>() - size_of::<*const NlExecutor>();

pub static HOST: NlExecutorHost = NlExecutorHost {
    import,
    branch_override,
    call_blocks,
    call_hle,
    guard,
};

/// # Safety
/// `executor` must be the first field of a live `Core`.
unsafe fn core<'a>(executor: *mut NlExecutor) -> &'a Core {
    // SAFETY: the caller vouches for the pointer.
    unsafe { &*executor.cast::<Core>() }
}

fn text(bytes: &[u8]) -> NlText {
    NlText {
        bytes: bytes.as_ptr(),
        length: bytes.len(),
    }
}

unsafe extern "C" fn import(executor: *mut NlExecutor, address: u32, found: *mut NlImport) -> bool {
    // SAFETY: nl-machine passes the executor the title made.
    let core = unsafe { core(executor) };
    let Some(import) = core.imports.get(&address) else {
        return false;
    };
    let import = NlImport {
        module: text(&import.module),
        symbol: text(&import.symbol),
        handled: core.handled.contains_key(&address),
    };
    // SAFETY: nl-machine passes room for the import.
    unsafe { found.write(import) };
    true
}

unsafe extern "C" fn branch_override(
    executor: *mut NlExecutor,
    address: u32,
    target: *mut u32,
) -> bool {
    // SAFETY: nl-machine passes the executor the title made.
    let core = unsafe { core(executor) };
    let Some(&found) = core.branch_overrides.get(&address) else {
        return false;
    };
    // SAFETY: nl-machine passes room for the target.
    unsafe { target.write(found) };
    true
}

unsafe extern "C-unwind" fn call_blocks(
    executor: *mut NlExecutor,
    thunk: NlThunk,
    cpu: *mut c_void,
    memory: *mut c_void,
    last_entry: *mut u32,
) -> bool {
    // SAFETY: nl-machine passes the executor the title made, and it passes its
    // own arguments through.
    unsafe {
        let ran = guarded(|| {
            cpu.byte_add(EXECUTOR_OFFSET)
                .cast::<*const NlExecutor>()
                .write(executor);
            *last_entry = run_blocks(executor, thunk, cpu.cast(), memory);
        });
        match ran {
            Ok(()) => true,
            Err(fault) => {
                core(executor).keep(Failure::Fault(fault));
                false
            }
        }
    }
}

unsafe extern "C-unwind" fn call_hle(executor: *mut NlExecutor, cpu: *mut c_void) -> NlHleResult {
    // SAFETY: nl-machine passes the executor the title made and the running
    // thread's context.
    let (core, action) = unsafe {
        let core = core(executor);
        let context = cpu.cast::<Context>();
        let index = core.handled.get(&(*context).cpu.pc).copied();
        let action = match index {
            Some(index) => core.call_handler(index, context),
            None => Err(Failure::Error("no handler for an import".to_owned())),
        };
        (core, action)
    };
    match action {
        Ok(Action::Return) => NlHleResult::Return,
        Ok(Action::Reschedule) => NlHleResult::Reschedule,
        Ok(Action::Exit) => NlHleResult::Exit,
        Err(failure) => {
            core.keep(failure);
            NlHleResult::Threw
        }
    }
}

unsafe extern "C-unwind" fn guard(
    executor: *mut NlExecutor,
    work: NlWork,
    argument: *mut c_void,
) -> bool {
    // SAFETY: nl-machine passes work with its own argument.
    match guarded(|| unsafe { work(argument) }) {
        Ok(()) => true,
        Err(fault) => {
            // SAFETY: nl-machine passes the executor the title made.
            unsafe { core(executor) }.keep(Failure::Fault(fault));
            false
        }
    }
}
