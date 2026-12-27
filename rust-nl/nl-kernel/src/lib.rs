//! Shares one host thread between the console's three cores.
//!
//! Each core gets one turn per round and gives it to its most important ready
//! thread. Titles rely on that order: a lesser thread never runs on a core
//! while a more important one is ready there.
//!
//! The host keeps the processor state of each thread and runs it for a turn.
//! After any call that can change something it takes the changes and writes
//! them to the title's memory.

mod alarms;
mod machine;
mod round;
#[cfg(test)]
mod tests;
mod threads;

use machine::Machine;
pub use machine::{NlCallback, NlChange, NlChangeKind};
pub use threads::NlThreadState;
use threads::Thread;

/// A title starts on the main core and stays there. Titles keep separate data
/// for each core, so moving this thread would make it share another's.
pub const NL_MAIN_THREAD_AFFINITY: u8 = 0b010;

/// The threads of one title.
#[derive(Default)]
pub struct NlMachine(Machine);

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

/// The thread to run next. `callback.function` is 0 if it just goes on.
#[repr(C)]
#[derive(Default)]
pub struct NlTurn {
    pub thread: u32,
    pub callback: NlCallback,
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

/// Writes `value` to `out` if there is one.
///
/// # Safety
/// `out` must be writable.
unsafe fn store<T>(out: *mut T, value: Option<T>) -> bool {
    let Some(value) = value else {
        return false;
    };
    // SAFETY: the caller vouches for `out`.
    unsafe { out.write(value) };
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_machine_new() -> *mut NlMachine {
    Box::into_raw(Box::default())
}

/// # Safety
/// `machine` must come from `nl_machine_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_free(machine: *mut NlMachine) {
    // SAFETY: the caller gives up the machine that `nl_machine_new` made.
    drop(unsafe { Box::from_raw(machine) });
}

/// Adds a suspended thread. Fails if it exists and has not ended.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_add(
    machine: *mut NlMachine,
    address: u32,
    priority: i32,
    affinity: u8,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.add(address, priority, affinity)
}

/// Describes thread `address`. Fails if it is unknown.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointer be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_thread(
    machine: *mut NlMachine,
    address: u32,
    out: *mut NlThread,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, machine.thread(address).map(NlThread::from)) }
}

/// Describes the thread added at place `index`.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointer be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_thread_at(
    machine: *mut NlMachine,
    index: usize,
    out: *mut NlThread,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, machine.threads().get(index).map(NlThread::from)) }
}

/// Describes the running thread. Fails between turns.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointer be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_current(machine: *mut NlMachine, out: *mut NlThread) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, machine.current().map(NlThread::from)) }
}

/// The core of the running thread.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_core(machine: *mut NlMachine) -> u32 {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.core() as u32
}

/// Takes the oldest change that the title's memory does not show yet.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointer be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_take_change(
    machine: *mut NlMachine,
    out: *mut NlChange,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, machine.take_change()) }
}

/// Sets the cores that a thread may run on. Fails if it is unknown.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_set_affinity(
    machine: *mut NlMachine,
    address: u32,
    affinity: u8,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    let thread = machine.thread_mut(address);
    thread
        .map(|thread| thread.affinity = affinity & 0b111)
        .is_some()
}

/// Lets a suspended thread run. Fails if it is unknown.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_resume(machine: *mut NlMachine, address: u32) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.resume(address)
}

/// Keeps other threads off the current core. Fails if it is taken.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_pin(machine: *mut NlMachine) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.pin()
}

/// Opens the current core again. Fails if the current thread did not pin it.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_unpin(machine: *mut NlMachine) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.unpin()
}

/// Makes a thread wait for `object`. Fails if it is unknown or has ended.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_block(
    machine: *mut NlMachine,
    address: u32,
    object: u32,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.block(address, object)
}

/// Makes the current thread wait until `tick`, or for `object` if that comes
/// first and is not 0.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_block_until(
    machine: *mut NlMachine,
    object: u32,
    tick: u64,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.block_until(object, tick)
}

/// Ends a thread's wait. Fails if it does not wait.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_wake(machine: *mut NlMachine, address: u32) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.wake(address)
}

/// No turn ends in the code from `start` up to `end`, nor in a function it calls directly.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_keep_whole(machine: *mut NlMachine, start: u32, end: u32) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.keep_whole(start..end);
}

/// Whether a turn may end at `pc` with the return address `lr`.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_may_end_turn(
    machine: *mut NlMachine,
    pc: u32,
    lr: u32,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.may_end_turn(pc, lr)
}

/// Ends the wait of every thread that waits for `object`.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_wake_waiters(machine: *mut NlMachine, object: u32) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.wake_waiters(object);
}

/// True once after a wait of the thread for an object ran out of time.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_take_timeout(machine: *mut NlMachine, address: u32) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    let thread = machine.thread_mut(address);
    thread.is_some_and(|thread| std::mem::take(&mut thread.timed_out))
}

/// Ends the current thread.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_exit(machine: *mut NlMachine) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.exit()
}

/// Sets an alarm, or gives one that is set a new time.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_arm_alarm(
    machine: *mut NlMachine,
    alarm: u32,
    tick: u64,
    period: u64,
    handler: u32,
) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.arm_alarm(alarm, tick, period, handler);
}

/// Fails if the alarm was not set.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_disarm_alarm(machine: *mut NlMachine, alarm: u32) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.disarm_alarm(alarm)
}

/// Has the title's `function` called with `argument`. `on_caller` keeps it back
/// until the current thread waits.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_queue_callback(
    machine: *mut NlMachine,
    function: u32,
    argument: u32,
    on_caller: bool,
) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.queue_callback(function, argument, on_caller);
}

/// The callback that the current thread runs. Fails if there is none.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointer be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_callback(
    machine: *mut NlMachine,
    out: *mut NlCallback,
) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, machine.active_callback()) }
}

/// Lets the current thread go on where its callback interrupted it.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_end_callback(machine: *mut NlMachine) -> bool {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.end_callback()
}

/// Forgets the callbacks, both the queued ones and the one that runs.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_clear_callbacks(machine: *mut NlMachine) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.clear_callbacks();
}

/// Tells the scheduler when sound callbacks must wait.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_set_sound_gates(
    machine: *mut NlMachine,
    sound_protected: bool,
    disabled_interrupts: u8,
) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.set_sound_gates(sound_protected, disabled_interrupts);
}

/// Picks the thread that runs next, moving `now` on while every thread waits.
/// Fails if they would wait for ever.
///
/// # Safety
/// `machine` must come from `nl_machine_new` and the other pointers be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_start_turn(
    machine: *mut NlMachine,
    now: *mut u64,
    out: *mut NlTurn,
) -> bool {
    // SAFETY: the caller passes a machine and a time that nothing else uses.
    let (machine, now) = unsafe { (&mut (*machine).0, &mut *now) };
    let turn = machine.start_turn(now).map(|turn| NlTurn {
        thread: turn.thread,
        callback: turn.callback.unwrap_or_default(),
    });
    // SAFETY: the caller vouches for `out`.
    unsafe { store(out, turn) }
}

/// Ends the turn. With `goes_on`, a thread that still runs gets more turns.
///
/// # Safety
/// `machine` must come from `nl_machine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_machine_end_turn(machine: *mut NlMachine, goes_on: bool) {
    // SAFETY: the caller passes a machine that nothing else uses.
    let machine = unsafe { &mut (*machine).0 };
    machine.end_turn(goes_on);
}
