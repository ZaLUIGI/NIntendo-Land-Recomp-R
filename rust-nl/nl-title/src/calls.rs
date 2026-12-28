//! What the console libraries ask of the title while they answer a call: its
//! memory, and the scheduler's threads, alarms and callbacks.

use std::cell::{Cell, RefCell};

use nl_guest::{Console, Fault, Memory, NlAccess, NlHook, NlNewThread, NlRunning, NlThreadStatus};
use nl_kernel::{NlScheduler, NlThreadState};
use nl_machine::{Context, NlFault};
use nl_ppc::Access;

use crate::fault::{Failure, GuestFault};
use crate::title::{Core, new_context};

const WORD: u32 = 4;

/// What the title does once a handler is done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Return,
    Reschedule,
    Exit,
}

/// What a call leaves behind beside its registers.
#[derive(Default)]
struct Outcome {
    action: Cell<Action>,
    /// Why the call gave up.
    fault: RefCell<Option<Failure>>,
    /// From a request that cannot report it, so it counts after the call.
    scheduler: RefCell<Option<Failure>>,
}

/// The title as one call sees it.
#[derive(Clone, Copy)]
pub struct Caller<'a> {
    core: &'a Core,
    /// The registers of the calling thread, or null for the host's own calls.
    cpu: *mut Context,
    /// Whether the scheduler may be asked: not while a title is put together.
    scheduled: bool,
    pc: u32,
    outcome: &'a Outcome,
}

pub fn access_of(access: NlAccess) -> Access {
    match access {
        NlAccess::Read => Access::Read,
        NlAccess::Write => Access::Write,
        NlAccess::Execute => Access::Execute,
    }
}

impl Core {
    /// Makes one call of a library or of the host's own code.
    ///
    /// # Safety
    /// `cpu` must be null or the context of the running thread, with no other
    /// reference to it while the call lasts.
    pub unsafe fn with_console<T>(
        &self,
        cpu: *mut Context,
        pc: u32,
        work: impl FnOnce(Caller) -> Result<T, Fault>,
    ) -> Result<(T, Action), Failure> {
        let outcome = Outcome::default();
        let made = work(Caller {
            core: self,
            cpu,
            scheduled: self.scheduler().is_some(),
            pc,
            outcome: &outcome,
        });
        if let Some(failure) = outcome.scheduler.into_inner() {
            return Err(failure);
        }
        match made {
            Ok(value) => Ok((value, outcome.action.get())),
            Err(Fault) => Err(outcome
                .fault
                .into_inner()
                .unwrap_or_else(|| Failure::Error("guest fault".to_owned()))),
        }
    }
}

impl<'a> Caller<'a> {
    fn scheduler(&self) -> Option<&'a NlScheduler> {
        self.core.scheduler().filter(|_| self.scheduled)
    }

    fn keep(&self, failure: Failure) -> Fault {
        *self.outcome.fault.borrow_mut() = Some(failure);
        Fault
    }

    fn note<T>(&self, result: Result<T, NlFault>) -> Result<T, Fault> {
        result.map_err(|fault| self.keep(fault.into()))
    }

    /// Runs a request on the scheduler that the caller hears about.
    fn attempt(
        &self,
        work: impl FnOnce(&NlScheduler) -> Result<(), nl_kernel::Error>,
    ) -> Result<(), Fault> {
        match self.scheduler() {
            Some(scheduler) => work(scheduler).map_err(|error| self.keep(error.into())),
            None => Ok(()),
        }
    }

    /// Runs a request on the scheduler that has no answer. Its failure counts
    /// once the call is done.
    fn schedule(&self, work: impl FnOnce(&NlScheduler) -> Result<(), nl_kernel::Error>) {
        if let Some(scheduler) = self.scheduler()
            && let Err(error) = work(scheduler)
        {
            *self.outcome.scheduler.borrow_mut() = Some(error.into());
        }
    }

    fn give_up_turn(&self) {
        self.outcome.action.set(Action::Reschedule);
    }

    fn block(&self, scheduler: &NlScheduler, object: u32) -> Result<(), nl_kernel::Error> {
        let thread = scheduler.current_thread()?.address;
        scheduler.block(thread, object)
    }

    fn return_to_caller(&self) -> bool {
        if self.cpu.is_null() {
            return false;
        }
        // SAFETY: a context that is not null is the running thread's.
        unsafe { (*self.cpu).cpu.pc = (*self.cpu).cpu.lr };
        true
    }
}

impl Memory for Caller<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        self.note(self.core.memory().read_bytes(address, bytes, self.pc))
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        self.note(self.core.memory().write_bytes(address, bytes, self.pc))
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let memory = self.core.memory();
        self.note(memory.validate_range(address, length, self.pc, access_of(access)))
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.refuse_sized(reason, address, WORD, access)
    }

    fn check_whole(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let memory = self.core.memory();
        self.note(memory.check(address, length, self.pc, access_of(access), true))
    }

    fn refuse_sized(&mut self, reason: &str, address: u32, width: u32, access: NlAccess) -> Fault {
        self.keep(Failure::Fault(GuestFault {
            reason: reason.to_owned(),
            address,
            width,
            pc: self.pc,
            access: access_of(access) as u32,
        }))
    }

    fn slice(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.core.memory().read_slice(address, length, self.pc)
    }
}

impl Console for Caller<'_> {
    fn core(&self) -> u32 {
        let core = self.scheduler().and_then(|scheduler| scheduler.core().ok());
        core.unwrap_or(0)
    }

    fn current_thread(&self) -> u32 {
        let thread = self
            .scheduler()
            .and_then(|scheduler| scheduler.current_thread().ok());
        thread.map_or(0, |thread| thread.address)
    }

    fn ticks(&self) -> u64 {
        self.scheduler().map_or(0, NlScheduler::now)
    }

    fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32) {
        if let Some(scheduler) = self.scheduler() {
            scheduler.arm_alarm(alarm, tick, period, handler);
        }
    }

    fn disarm_alarm(&mut self, alarm: u32) -> bool {
        self.scheduler()
            .is_some_and(|scheduler| scheduler.disarm_alarm(alarm))
    }

    fn block_current(&mut self, object: u32) {
        self.schedule(|scheduler| {
            self.block(scheduler, object)?;
            self.give_up_turn();
            Ok(())
        });
    }

    fn wake_waiters(&mut self, object: u32) {
        self.schedule(|scheduler| scheduler.wake_waiters(object));
    }

    fn queue_callback(
        &mut self,
        function: u32,
        argument: u32,
        on_caller: bool,
    ) -> Result<(), Fault> {
        self.attempt(|scheduler| scheduler.queue_callback(function, argument, !on_caller))
    }

    fn start_task(&mut self, function: u32, argument: u32) -> Result<(), Fault> {
        if self.cpu.is_null() {
            return Ok(());
        }
        self.attempt(|scheduler| {
            // SAFETY: a context that is not null is the running thread's.
            unsafe { scheduler.start_task(self.cpu, function, argument)? };
            self.give_up_turn();
            Ok(())
        })
    }

    fn take_task_result(&mut self) -> Option<u32> {
        self.scheduler()?.take_task_result().ok().flatten()
    }

    fn scheduled(&self) -> bool {
        self.scheduler().is_some()
    }

    fn sleep(&mut self, ticks: u64) {
        self.schedule(|scheduler| {
            if !self.cpu.is_null() {
                scheduler.block_until(0, ticks)?;
                self.return_to_caller();
                self.give_up_turn();
            }
            Ok(())
        });
    }

    fn pin_core(&mut self) -> Result<(), Fault> {
        self.attempt(NlScheduler::pin)
    }

    fn unpin_core(&mut self) -> Result<(), Fault> {
        self.attempt(NlScheduler::unpin)
    }

    fn run_hook(&mut self, hook: NlHook, value: u32) -> Result<(), Fault> {
        // SAFETY: whoever set the hook keeps its context alive.
        unsafe { (hook.run)(hook.context, value) };
        Ok(())
    }

    fn pc(&self) -> u32 {
        self.pc
    }

    fn running(&mut self) -> Result<NlRunning, Fault> {
        let Some(scheduler) = self.scheduler() else {
            return Ok(NlRunning::default());
        };
        let found = scheduler
            .current_thread()
            .and_then(|thread| Ok((thread, scheduler.core()?)));
        match found {
            Ok((thread, core)) => Ok(NlRunning {
                thread: thread.address,
                core,
                priority: thread.priority,
            }),
            Err(error) => Err(self.keep(error.into())),
        }
    }

    fn float_control(&self) -> u32 {
        if self.cpu.is_null() {
            return 0;
        }
        // SAFETY: a context that is not null is the running thread's.
        unsafe { (*self.cpu).cpu.fpscr }
    }

    fn thread_state(&self, thread: u32) -> NlThreadStatus {
        let found = self
            .scheduler()
            .and_then(|scheduler| scheduler.thread(thread));
        match found {
            None => NlThreadStatus::Unknown,
            Some(thread) if thread.state == NlThreadState::Moribund => NlThreadStatus::Ended,
            Some(_) => NlThreadStatus::Live,
        }
    }

    fn add_suspended_thread(&mut self, thread: &NlNewThread) -> Result<(), Fault> {
        self.attempt(|scheduler| {
            let mut created = new_context();
            let cpu = &mut created.cpu;
            cpu.pc = thread.entry;
            cpu.lr = thread.lr;
            cpu.gpr[1] = thread.sp;
            cpu.gpr[2] = thread.r2;
            cpu.gpr[3] = thread.argc;
            cpu.gpr[4] = thread.argv;
            cpu.gpr[13] = thread.r13;
            cpu.fpscr = thread.fpscr;
            // SAFETY: the context is this call's own, and it is copied.
            unsafe { scheduler.add(thread.thread, &created, thread.priority, thread.affinity) }
        })
    }

    fn resume_thread(&mut self, thread: u32) {
        self.schedule(|scheduler| scheduler.resume(thread));
    }

    fn set_affinity(&mut self, thread: u32, affinity: u8) {
        self.schedule(|scheduler| scheduler.set_affinity(thread, affinity));
    }

    fn block_current_timed(&mut self, object: u32, ticks: u64) {
        self.schedule(|scheduler| {
            scheduler.block_until(object, ticks)?;
            self.give_up_turn();
            Ok(())
        });
    }

    fn take_wait_timeout(&mut self, thread: u32) -> bool {
        let mut timed_out = false;
        self.schedule(|scheduler| {
            timed_out = scheduler.take_timeout(thread)?;
            Ok(())
        });
        timed_out
    }

    fn wake_thread(&mut self, thread: u32) {
        self.schedule(|scheduler| scheduler.wake(thread));
    }

    fn leave_thread(&mut self, value: i32) {
        self.schedule(|scheduler| {
            if !scheduler.return_from_callback()? {
                scheduler.exit_current(value)?;
            }
            self.give_up_turn();
            Ok(())
        });
    }

    fn reschedule(&mut self) {
        if self.return_to_caller() {
            self.give_up_turn();
        }
    }

    fn stop_title(&mut self) {
        self.outcome.action.set(Action::Exit);
    }
}
