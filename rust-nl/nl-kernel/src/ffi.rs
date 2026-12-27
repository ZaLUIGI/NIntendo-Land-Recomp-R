//! What the runtime calls, behind its `Machine`.
//!
//! Every function takes a `scheduler` from `nl_scheduler_new` that
//! `nl_scheduler_free` has not seen, and the runtime's `CPUContext` where it
//! speaks of one. Outputs must be writable.

use std::ffi::{c_char, c_void};
use std::ptr;

use nl_machine::{Context, NlFault, NlSliceEnd};
use nl_ppc::Access;

use crate::run::Stop;
use crate::scheduler::{Error, NlScheduler, NlSchedulerParts};
use crate::threads::{NlThreadState, Thread};

/// One thread, as the host may see it.
#[repr(C)]
pub struct NlThread {
    pub address: u32,
    pub priority: i32,
    pub affinity: u8,
    pub state: NlThreadState,
    pub wait_object: u32,
    pub sleeping: bool,
}

impl From<&Thread> for NlThread {
    fn from(thread: &Thread) -> Self {
        Self {
            address: thread.address,
            priority: thread.priority,
            affinity: thread.affinity,
            state: thread.state,
            wait_object: thread.wait.object,
            sleeping: thread.wait.until.is_some(),
        }
    }
}

/// Which exception the runtime throws.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NlStatusKind {
    Ok,
    InvalidArgument,
    RuntimeError,
    LogicError,
    /// `nl_scheduler_fault` says what was refused.
    Fault,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlStatus {
    pub kind: NlStatusKind,
    /// Static text.
    pub message: *const c_char,
}

#[repr(u8)]
pub enum NlRunEndKind {
    Budget,
    Deadlock,
    /// `slice` stopped the title. `nl_scheduler_finish_turn` closes the turn.
    Slice,
    Failed,
}

#[repr(C)]
pub struct NlRunEnd {
    pub kind: NlRunEndKind,
    pub status: NlStatus,
    pub slice: NlSliceEnd,
    pub fault: NlFault,
    pub thread: u32,
    pub cpu: *mut c_void,
    pub executed: u64,
}

/// # Safety
/// `scheduler` must be live.
unsafe fn scheduler<'a>(scheduler: *const NlScheduler) -> &'a NlScheduler {
    // SAFETY: the caller vouches for the pointer.
    unsafe { &*scheduler }
}

fn report(scheduler: &NlScheduler, result: Result<(), Error>) -> NlStatus {
    let (kind, message) = match result {
        Ok(()) => (NlStatusKind::Ok, c""),
        Err(error) => {
            let message = error.message();
            let kind = match error {
                Error::Refused(refusal) => {
                    scheduler.state().refusal = Some(refusal);
                    NlStatusKind::Fault
                }
                Error::TooManyThreads => NlStatusKind::RuntimeError,
                Error::NoCurrentThread
                | Error::NoExitThread
                | Error::AlreadyPinned
                | Error::NotPinned => NlStatusKind::LogicError,
                _ => NlStatusKind::InvalidArgument,
            };
            (kind, message)
        }
    };
    NlStatus {
        kind,
        message: message.as_ptr(),
    }
}

/// Reports `result` and writes its value to `out`.
///
/// # Safety
/// `out` must be writable.
unsafe fn answer<T>(scheduler: &NlScheduler, result: Result<T, Error>, out: *mut T) -> NlStatus {
    // SAFETY: the caller vouches for `out`.
    let stored = result.map(|value| unsafe { out.write(value) });
    report(scheduler, stored)
}

/// # Safety
/// The parts must outlive the scheduler and stay on its thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_new(parts: NlSchedulerParts) -> *mut NlScheduler {
    // SAFETY: the caller vouches for the parts.
    Box::into_raw(Box::new(unsafe { NlScheduler::new(parts) }))
}

/// # Safety
/// `machine` must come from `nl_scheduler_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_free(machine: *mut NlScheduler) {
    if !machine.is_null() {
        // SAFETY: the caller hands back what `nl_scheduler_new` boxed.
        drop(unsafe { Box::from_raw(machine) });
    }
}

/// The fault of the last status of that kind.
///
/// # Safety
/// See the module. The text is good until the next fault.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_fault(machine: *const NlScheduler) -> NlFault {
    // SAFETY: the caller vouches for the scheduler.
    let state = unsafe { scheduler(machine) }.state();
    state.refusal.as_ref().map_or_else(
        || NlFault::new(c"", 0, 0, 0, Access::Read),
        |refusal| refusal.fault(),
    )
}

/// Adds a suspended thread.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_add(
    machine: *const NlScheduler,
    address: u32,
    cpu: *const c_void,
    priority: i32,
    affinity: u8,
) -> NlStatus {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let machine = scheduler(machine);
        report(
            machine,
            machine.add(address, cpu.cast(), priority, affinity),
        )
    }
}

/// Adds the one thread the runtime may start beside the main one, ready.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_add_boot_thread(
    machine: *const NlScheduler,
    address: u32,
    cpu: *const c_void,
    priority: i32,
) -> NlStatus {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let machine = scheduler(machine);
        report(
            machine,
            machine.add_boot_thread(address, cpu.cast(), priority),
        )
    }
}

/// Adds a thread that is ready to run. The caller has still to write the
/// changes.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_add_ready(
    machine: *const NlScheduler,
    address: u32,
    cpu: *const c_void,
    priority: i32,
    affinity: u8,
) -> NlStatus {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let machine = scheduler(machine);
        let added = machine.add(address, cpu.cast(), priority, affinity);
        if added.is_ok() {
            machine.state().machine.resume(address);
        }
        report(machine, added)
    }
}

/// The context of a thread, which stays where it is.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_context(
    machine: *const NlScheduler,
    address: u32,
    out: *mut *mut c_void,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        let context = machine.state().context(address);
        let context = context.map(<*mut Context>::cast);
        answer(machine, context.ok_or(Error::UnknownThread), out)
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_has_thread(
    machine: *const NlScheduler,
    address: u32,
) -> bool {
    // SAFETY: the caller vouches for the scheduler.
    unsafe { scheduler(machine) }
        .state()
        .machine
        .thread(address)
        .is_some()
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_thread(
    machine: *const NlScheduler,
    address: u32,
    out: *mut NlThread,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        let thread = machine.state().machine.thread(address).map(NlThread::from);
        answer(machine, thread.ok_or(Error::UnknownThread), out)
    }
}

/// The thread added at place `index` and its context.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_thread_at(
    machine: *const NlScheduler,
    index: usize,
    out: *mut NlThread,
    cpu: *mut *const c_void,
) -> bool {
    // SAFETY: the caller vouches for the scheduler.
    let state = unsafe { scheduler(machine) }.state();
    let thread = state.machine.threads().get(index);
    let Some((thread, context)) = thread.zip(state.context_at(index)) else {
        return false;
    };
    // SAFETY: the caller vouches for the outputs.
    unsafe {
        out.write(thread.into());
        cpu.write(context.cast_const().cast());
    }
    true
}

/// The running thread. Fails between turns.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_current(
    machine: *const NlScheduler,
    out: *mut NlThread,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        let thread = machine.state().current().map(NlThread::from);
        answer(machine, thread, out)
    }
}

/// The core of the running thread.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_core(machine: *const NlScheduler, out: *mut u32) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        let core = {
            let state = machine.state();
            state.current().map(|_| state.machine.core() as u32)
        };
        answer(machine, core, out)
    }
}

/// The thread of the last turn, or 0.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_last_thread(machine: *const NlScheduler) -> u32 {
    // SAFETY: the caller vouches for the scheduler.
    unsafe { scheduler(machine) }.state().last_thread
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_set_affinity(
    machine: *const NlScheduler,
    address: u32,
    affinity: u8,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.set_affinity(address, affinity))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_resume(
    machine: *const NlScheduler,
    address: u32,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.resume(address))
}

/// Writes what is still to be written to the title's memory.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_apply_changes(machine: *const NlScheduler) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.apply_changes())
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_block(
    machine: *const NlScheduler,
    address: u32,
    object: u32,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.block(address, object))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_block_until(
    machine: *const NlScheduler,
    object: u32,
    delta: u64,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.block_until(object, delta))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_wake(machine: *const NlScheduler, address: u32) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.wake(address))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_wake_waiters(
    machine: *const NlScheduler,
    object: u32,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.wake_waiters(object))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_take_timeout(
    machine: *const NlScheduler,
    address: u32,
    out: *mut bool,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        answer(machine, machine.take_timeout(address), out)
    }
}

/// No turn ends in the code from `start` up to `end`, nor in a function it
/// calls directly.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_keep_whole(
    machine: *const NlScheduler,
    start: u32,
    end: u32,
) {
    // SAFETY: the caller vouches for the scheduler.
    let mut state = unsafe { scheduler(machine) }.state();
    state.machine.keep_whole(start..end);
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_pin(machine: *const NlScheduler) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.pin())
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_unpin(machine: *const NlScheduler) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.unpin())
}

/// The title's time.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_ticks(machine: *const NlScheduler) -> u64 {
    // SAFETY: the caller vouches for the scheduler.
    unsafe { scheduler(machine) }.now()
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_exit_current(
    machine: *const NlScheduler,
    value: i32,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(machine, machine.exit_current(value))
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_arm_alarm(
    machine: *const NlScheduler,
    alarm: u32,
    tick: u64,
    period: u64,
    handler: u32,
) {
    // SAFETY: the caller vouches for the scheduler.
    let mut state = unsafe { scheduler(machine) }.state();
    state.machine.arm_alarm(alarm, tick, period, handler);
}

/// Fails if the alarm was not set.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_disarm_alarm(
    machine: *const NlScheduler,
    alarm: u32,
) -> bool {
    // SAFETY: the caller vouches for the scheduler.
    let mut state = unsafe { scheduler(machine) }.state();
    state.machine.disarm_alarm(alarm)
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_queue_callback(
    machine: *const NlScheduler,
    function: u32,
    argument: u32,
    external: bool,
) -> NlStatus {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    report(
        machine,
        machine.queue_callback(function, argument, external),
    )
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_clear_callbacks(machine: *const NlScheduler) {
    // SAFETY: the caller vouches for the scheduler.
    unsafe { scheduler(machine) }.clear_callbacks();
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_return_from_callback(
    machine: *const NlScheduler,
    ended: *mut bool,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        answer(machine, machine.return_from_callback(), ended)
    }
}

/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_start_task(
    machine: *const NlScheduler,
    cpu: *mut c_void,
    function: u32,
    argument: u32,
) -> NlStatus {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let machine = scheduler(machine);
        report(machine, machine.start_task(cpu.cast(), function, argument))
    }
}

/// `found` says whether `result` was written.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_take_task_result(
    machine: *const NlScheduler,
    result: *mut u32,
    found: *mut bool,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        let taken = machine.take_task_result().map(|value| {
            found.write(value.is_some());
            if let Some(value) = value {
                result.write(value);
            }
        });
        report(machine, taken)
    }
}

/// Runs turns until `budget` instructions are done or the title stops.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_run(
    machine: *const NlScheduler,
    budget: u64,
    quantum: u64,
) -> NlRunEnd {
    // SAFETY: the caller vouches for the scheduler.
    let machine = unsafe { scheduler(machine) };
    let mut end = NlRunEnd {
        kind: NlRunEndKind::Failed,
        status: report(machine, Ok(())),
        slice: NlSliceEnd::Quantum,
        fault: NlFault::new(c"", 0, 0, 0, Access::Read),
        thread: 0,
        cpu: ptr::null_mut(),
        executed: 0,
    };
    match machine.run(budget, quantum) {
        Ok(Stop::Budget { executed }) => {
            end.kind = NlRunEndKind::Budget;
            end.executed = executed;
        }
        Ok(Stop::Deadlock { executed }) => {
            end.kind = NlRunEndKind::Deadlock;
            end.executed = executed;
        }
        Ok(Stop::Slice {
            end: slice,
            fault,
            thread,
            context,
        }) => {
            end.kind = NlRunEndKind::Slice;
            (end.slice, end.fault, end.thread, end.cpu) = (slice, fault, thread, context);
        }
        Err(error) => end.status = report(machine, Err(error)),
    }
    end
}

/// Closes the turn that stopped the title; `executed` gets what the run ran.
///
/// # Safety
/// See the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_finish_turn(
    machine: *const NlScheduler,
    executed: *mut u64,
) -> NlStatus {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let machine = scheduler(machine);
        answer(machine, machine.finish_turn(), executed)
    }
}
