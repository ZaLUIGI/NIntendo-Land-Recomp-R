//! The scheduler together with the processor state of every thread.
//!
//! Handlers and native code reach the scheduler while it runs a turn, so every
//! method takes `&self` and borrows the state only between calls that leave
//! this crate.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::ops::Range;
use std::ptr::{self, NonNull};

use nl_coreinit::NlCoreinit;
use nl_machine::{Context, MemoryState, NlExecutor, NlFault, NlMemory};
use nl_sound::NlSound;

use crate::ffi::NlThread;
use crate::machine::{Change, ChangeKind, Machine};
use crate::run::OpenTurn;
use crate::threads::Thread;
use crate::title_memory::{Refusal, with_memory};

/// The console runs many instructions in one tick of its clock. With fewer the
/// threads that wait for an idle core, such as those that load, hardly run.
pub const INSTRUCTIONS_PER_TICK: u64 = 4;
const BOOT_THREAD_AFFINITY: u8 = 0b111;
const LAST_PRIORITY: i32 = 31;
const THREAD_STATE_OFFSET: u32 = 0x324;
const THREAD_EXIT_VALUE_OFFSET: u32 = 0x334;
const THREAD_JOIN_QUEUE_OFFSET: u32 = 0x368;
const ALARM_NEXT_FIRE_OFFSET: u32 = 0x18;
const ALARM_STATE_OFFSET: u32 = 0x3C;

/// What the scheduler works with. All of it must outlive the scheduler.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlSchedulerParts {
    pub coreinit: *const NlCoreinit,
    pub sound: *const NlSound,
    pub executor: *mut NlExecutor,
    pub memory: *mut NlMemory,
    /// Passed to `exit_thread`.
    pub host: *mut c_void,
    /// The address at which the title imports `OSExitThread`. Must not throw.
    pub exit_thread: unsafe extern "C" fn(host: *mut c_void, address: *mut u32) -> bool,
}

pub enum Error {
    BadPriority,
    TooManyThreads,
    BadAffinity,
    DuplicateThread,
    UnknownThread,
    NoCurrentThread,
    NoExitThread,
    AlreadyPinned,
    NotPinned,
    EndedThread,
    NotWaiting,
    BadQuantum,
    Refused(Refusal),
}

impl Error {
    pub fn message(&self) -> &'static CStr {
        match self {
            Self::BadPriority => c"thread priority must be 0..31",
            Self::TooManyThreads => c"Cafe runtime thread metadata exhausted",
            Self::BadAffinity => c"thread affinity must select a Cafe core",
            Self::DuplicateThread => c"duplicate Cafe thread",
            Self::UnknownThread => c"unknown Cafe thread",
            Self::NoCurrentThread => c"no current Cafe thread",
            Self::NoExitThread => c"guest callback requires OSExitThread",
            Self::AlreadyPinned => c"Cafe core already pinned",
            Self::NotPinned => c"Cafe thread is not pinned to this core",
            Self::EndedThread => c"cannot block moribund Cafe thread",
            Self::NotWaiting => c"Cafe thread is not waiting",
            Self::BadQuantum => c"scheduler quantum must be positive",
            Self::Refused(_) => c"",
        }
    }
}

impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<NlFault> for Error {
    fn from(fault: NlFault) -> Self {
        Self::Refused(fault.into())
    }
}

#[derive(Default)]
pub struct State {
    pub machine: Machine,
    /// The context of each thread of `machine`, in the same order. They never
    /// move, since running code keeps a pointer to its own.
    contexts: Vec<NonNull<Context>>,
    /// The instruction count at which the current turn started.
    pub slice_start: u64,
    /// Instructions of earlier turns that did not fill a tick.
    spare_instructions: u64,
    pub last_thread: u32,
    /// What the running callback interrupted.
    pub interrupted: Option<Context>,
    pub task_frames: BTreeMap<u32, Vec<Context>>,
    pub task_results: BTreeMap<u32, u32>,
    exit_thread: Option<u32>,
    pub turn: Option<OpenTurn>,
    /// The fault that the runtime is about to throw.
    pub refusal: Option<Refusal>,
}

impl State {
    /// The ticks that `instructions` more take.
    fn ticks_after(&self, instructions: u64) -> u64 {
        self.spare_instructions.wrapping_add(instructions) / INSTRUCTIONS_PER_TICK
    }

    /// Counts a finished turn and returns its ticks.
    pub fn spend(&mut self, instructions: u64) -> u64 {
        let ticks = self.ticks_after(instructions);
        self.spare_instructions =
            self.spare_instructions.wrapping_add(instructions) % INSTRUCTIONS_PER_TICK;
        ticks
    }

    pub fn context(&self, address: u32) -> Option<*mut Context> {
        let index = self.machine.index(address)?;
        Some(self.contexts[index].as_ptr())
    }

    pub fn context_at(&self, index: usize) -> Option<*mut Context> {
        self.contexts.get(index).map(|context| context.as_ptr())
    }

    pub fn current(&self) -> Result<&Thread, Error> {
        self.machine.current().ok_or(Error::NoCurrentThread)
    }

    pub fn current_context(&self) -> Result<*mut Context, Error> {
        let index = self.machine.current_index();
        index
            .and_then(|index| self.context_at(index))
            .ok_or(Error::NoCurrentThread)
    }
}

impl Drop for State {
    fn drop(&mut self) {
        for context in &self.contexts {
            // SAFETY: `add` boxed it, and the scheduler is going away.
            drop(unsafe { Box::from_raw(context.as_ptr()) });
        }
    }
}

pub struct NlScheduler {
    parts: NlSchedulerParts,
    state: RefCell<State>,
}

impl NlScheduler {
    /// # Safety
    /// The parts must be live for as long as the scheduler and used only on
    /// its thread.
    pub unsafe fn new(parts: NlSchedulerParts) -> Self {
        Self {
            parts,
            state: RefCell::default(),
        }
    }

    pub(crate) fn state(&self) -> RefMut<'_, State> {
        self.state.borrow_mut()
    }

    pub fn coreinit(&self) -> &NlCoreinit {
        // SAFETY: `new` was promised a live one.
        unsafe { &*self.parts.coreinit }
    }

    pub fn sound(&self) -> &NlSound {
        // SAFETY: as for `coreinit`.
        unsafe { &*self.parts.sound }
    }

    /// Not to be kept across anything that may map memory.
    pub fn memory(&self) -> &MemoryState {
        // SAFETY: as for `coreinit`.
        unsafe { nl_machine::state(self.parts.memory) }
    }

    pub fn executor(&self) -> (*mut NlExecutor, *mut NlMemory) {
        (self.parts.executor, self.parts.memory)
    }

    pub fn exit_thread(&self) -> Result<u32, Error> {
        if let Some(address) = self.state().exit_thread {
            return Ok(address);
        }
        let mut address = 0;
        // SAFETY: `new` was promised a function that takes `host`.
        if !unsafe { (self.parts.exit_thread)(self.parts.host, &mut address) } {
            return Err(Error::NoExitThread);
        }
        self.state().exit_thread = Some(address);
        Ok(address)
    }

    /// # Safety
    /// `context` must be readable.
    pub unsafe fn add(
        &self,
        address: u32,
        context: *const Context,
        priority: i32,
        affinity: u8,
    ) -> Result<(), Error> {
        if !(0..=LAST_PRIORITY).contains(&priority) {
            return Err(Error::BadPriority);
        }
        if affinity == 0 || affinity & !0b111 != 0 {
            return Err(Error::BadAffinity);
        }
        // SAFETY: the caller vouches for the context.
        let context = unsafe { ptr::read(context) };
        let mut state = self.state();
        if !state.machine.add(address, priority, affinity) {
            return Err(Error::DuplicateThread);
        }
        let index = state.machine.index(address).ok_or(Error::UnknownThread)?;
        match state.context_at(index) {
            // A new thread in the memory of an ended one takes over its place.
            // SAFETY: the pointer is one of ours.
            Some(place) => unsafe { place.write(context) },
            None => state
                .contexts
                .push(NonNull::from(Box::leak(Box::new(context)))),
        }
        Ok(())
    }

    /// The thread that the runtime starts itself beside the main one.
    ///
    /// # Safety
    /// `context` must be readable.
    pub unsafe fn add_boot_thread(
        &self,
        address: u32,
        context: *const Context,
        priority: i32,
    ) -> Result<(), Error> {
        if !(0..=LAST_PRIORITY).contains(&priority) {
            return Err(Error::BadPriority);
        }
        if self.state().machine.threads().len() != 1 {
            return Err(Error::TooManyThreads);
        }
        // SAFETY: the caller vouches for the context.
        unsafe { self.add(address, context, priority, BOOT_THREAD_AFFINITY)? };
        self.state().machine.resume(address);
        Ok(())
    }

    /// Writes what the scheduler changed to the title's memory. A refused
    /// change is lost and the ones after it wait.
    pub fn apply_changes(&self) -> Result<(), Error> {
        loop {
            let change = self.state().machine.take_change();
            let Some(change) = change else {
                return Ok(());
            };
            self.apply(change)?;
        }
    }

    fn apply(&self, change: Change) -> Result<(), Error> {
        let Change {
            kind,
            address,
            value,
        } = change;
        match kind {
            ChangeKind::State => {
                let place = address.wrapping_add(THREAD_STATE_OFFSET);
                self.memory().write8(place, value as u8, 0)?;
            }
            ChangeKind::TimedOut => with_memory(self.memory(), |memory| {
                self.coreinit()
                    .cancel_timed_wait(memory, address, value as u32)
            })?,
            ChangeKind::AlarmFired if value != 0 => {
                let place = address.wrapping_add(ALARM_NEXT_FIRE_OFFSET);
                self.memory().write64(place, value, 0)?;
            }
            ChangeKind::AlarmFired => {
                let place = address.wrapping_add(ALARM_STATE_OFFSET);
                self.memory().write32(place, 0, 0)?;
            }
        }
        Ok(())
    }

    /// Adds a thread that is ready to run. The caller has still to write the
    /// changes.
    ///
    /// # Safety
    /// As for `add`.
    pub unsafe fn add_ready(
        &self,
        address: u32,
        context: *const Context,
        priority: i32,
        affinity: u8,
    ) -> Result<(), Error> {
        // SAFETY: the caller vouches for the context.
        unsafe { self.add(address, context, priority, affinity)? };
        self.state().machine.resume(address);
        Ok(())
    }

    /// The context of a thread, which stays where it is.
    pub fn context(&self, address: u32) -> Option<*mut Context> {
        self.state().context(address)
    }

    pub fn has_thread(&self, address: u32) -> bool {
        self.state().machine.thread(address).is_some()
    }

    pub fn thread(&self, address: u32) -> Option<NlThread> {
        self.state().machine.thread(address).map(NlThread::from)
    }

    /// The thread added at place `index` and its context.
    pub fn thread_at(&self, index: usize) -> Option<(NlThread, *mut Context)> {
        let state = self.state();
        let thread = state.machine.threads().get(index)?;
        Some((thread.into(), state.context_at(index)?))
    }

    /// The running thread. Fails between turns.
    pub fn current_thread(&self) -> Result<NlThread, Error> {
        self.state().current().map(NlThread::from)
    }

    /// The core of the running thread.
    pub fn core(&self) -> Result<u32, Error> {
        let state = self.state();
        state.current().map(|_| state.machine.core() as u32)
    }

    /// The thread of the last turn, or 0.
    pub fn last_thread(&self) -> u32 {
        self.state().last_thread
    }

    /// No turn ends in the code of `range`, nor in a function it calls
    /// directly.
    pub fn keep_whole(&self, range: Range<u32>) {
        self.state().machine.keep_whole(range);
    }

    pub fn arm_alarm(&self, alarm: u32, tick: u64, period: u64, handler: u32) {
        self.state().machine.arm_alarm(alarm, tick, period, handler);
    }

    /// False if the alarm was not set.
    pub fn disarm_alarm(&self, alarm: u32) -> bool {
        self.state().machine.disarm_alarm(alarm)
    }

    pub fn resume(&self, address: u32) -> Result<(), Error> {
        if !self.state().machine.resume(address) {
            return Err(Error::UnknownThread);
        }
        self.apply_changes()
    }

    pub fn set_affinity(&self, address: u32, affinity: u8) -> Result<(), Error> {
        let mut state = self.state();
        let thread = state.machine.thread_mut(address);
        thread.ok_or(Error::UnknownThread)?.affinity = affinity & 0b111;
        Ok(())
    }

    fn known(&self, address: u32) -> Result<(), Error> {
        let state = self.state();
        state
            .machine
            .thread(address)
            .map(|_| ())
            .ok_or(Error::UnknownThread)
    }

    pub fn block(&self, address: u32, object: u32) -> Result<(), Error> {
        self.known(address)?;
        if !self.state().machine.block(address, object) {
            return Err(Error::EndedThread);
        }
        self.apply_changes()
    }

    pub fn wake(&self, address: u32) -> Result<(), Error> {
        self.known(address)?;
        if !self.state().machine.wake(address) {
            return Err(Error::NotWaiting);
        }
        self.apply_changes()
    }

    pub fn wake_waiters(&self, object: u32) -> Result<(), Error> {
        self.state().machine.wake_waiters(object);
        self.apply_changes()
    }

    /// The title's time: the ticks plus what the running turn has counted.
    pub fn now(&self) -> u64 {
        let ticks = self.coreinit().ticks();
        let state = self.state();
        let Ok(context) = state.current_context() else {
            return ticks;
        };
        // SAFETY: the pointer is one of ours.
        let count = unsafe { (*context).cpu.instruction_count };
        ticks.wrapping_add(state.ticks_after(count.wrapping_sub(state.slice_start)))
    }

    pub fn block_until(&self, object: u32, delta: u64) -> Result<(), Error> {
        self.state().current()?;
        let tick = self.now().wrapping_add(delta);
        self.state().machine.block_until(object, tick);
        self.apply_changes()
    }

    pub fn take_timeout(&self, address: u32) -> Result<bool, Error> {
        let mut state = self.state();
        let thread = state.machine.thread_mut(address);
        let thread = thread.ok_or(Error::UnknownThread)?;
        Ok(std::mem::take(&mut thread.timed_out))
    }

    pub fn pin(&self) -> Result<(), Error> {
        let mut state = self.state();
        state.current()?;
        if !state.machine.pin() {
            return Err(Error::AlreadyPinned);
        }
        Ok(())
    }

    pub fn unpin(&self) -> Result<(), Error> {
        if !self.state().machine.unpin() {
            return Err(Error::NotPinned);
        }
        Ok(())
    }

    /// Ends the current thread with `value` for the threads that join it.
    pub fn exit_current(&self, value: i32) -> Result<(), Error> {
        let (address, context) = {
            let state = self.state();
            (state.current()?.address, state.current_context()?)
        };
        // SAFETY: the pointer is one of ours.
        let pc = unsafe { (*context).cpu.pc };
        let place = address.wrapping_add(THREAD_EXIT_VALUE_OFFSET);
        self.memory().write32(place, value as u32, pc)?;
        self.state().machine.exit();
        self.wake_waiters(address.wrapping_add(THREAD_JOIN_QUEUE_OFFSET))
    }
}
