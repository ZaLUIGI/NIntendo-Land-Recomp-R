//! Runs one turn after another until the title stops or the budget is spent.

use std::ffi::c_void;

use nl_machine::{Context, NlFault, NlSliceEnd, nl_executor_run_slice};
use nl_ppc::Access;

use crate::machine::Turn;
use crate::scheduler::{Error, NlScheduler};

/// A turn whose slice stopped the title and that the runtime has not reported.
#[derive(Clone, Copy)]
pub struct OpenTurn {
    before: u64,
    executed: u64,
    context: *mut Context,
    exited: bool,
}

pub enum Stop {
    Budget {
        executed: u64,
    },
    Deadlock {
        executed: u64,
    },
    /// The turn stays open until `finish_turn`.
    Slice {
        end: NlSliceEnd,
        fault: NlFault,
        thread: u32,
        context: *mut c_void,
    },
}

/// # Safety
/// `context` must be valid.
unsafe fn count(context: *const Context) -> u64 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { (*context).cpu.instruction_count }
}

impl NlScheduler {
    pub fn run(&self, budget: u64, quantum: u64) -> Result<Stop, Error> {
        if quantum == 0 {
            return Err(Error::BadQuantum);
        }
        let mut executed = 0;
        while executed < budget {
            let Some(turn) = self.start_turn()? else {
                return Ok(Stop::Deadlock { executed });
            };
            let context = self.state().current_context()?;
            if let Some(callback) = turn.callback {
                // SAFETY: the context is the one of the turn's thread.
                unsafe { self.begin_callback(context, turn.thread, callback)? };
            }
            // SAFETY: as above.
            let before = unsafe { count(context) };
            {
                let mut state = self.state();
                state.last_thread = turn.thread;
                state.slice_start = before;
            }
            let endpoint = before.saturating_add(quantum.min(budget - executed));
            // SAFETY: as above.
            let (end, fault) = unsafe { self.run_slice(context, endpoint, turn.thread) };
            let open = OpenTurn {
                before,
                executed,
                context,
                exited: end == NlSliceEnd::Exit,
            };
            if !matches!(end, NlSliceEnd::Quantum | NlSliceEnd::Reschedule) {
                self.state().turn = Some(open);
                return Ok(Stop::Slice {
                    end,
                    fault,
                    thread: turn.thread,
                    context: context.cast(),
                });
            }
            executed = self.end_turn(open, true)?;
        }
        Ok(Stop::Budget { executed })
    }

    /// Closes the turn that stopped the title and returns what has run.
    pub fn finish_turn(&self) -> Result<u64, Error> {
        let turn = self.state().turn.take();
        let turn = turn.ok_or(Error::NoCurrentThread)?;
        self.end_turn(turn, false)
    }

    pub(crate) fn start_turn(&self) -> Result<Option<Turn>, Error> {
        let coreinit = self.coreinit();
        let ticks = coreinit.ticks();
        let mut now = ticks;
        let protected = self.sound().is_protected();
        let disabled = coreinit.disabled_interrupts_mask();
        let turn = {
            let mut state = self.state();
            state.machine.set_sound_gates(protected, disabled);
            state.machine.start_turn(&mut now)
        };
        coreinit.advance_ticks(now.wrapping_sub(ticks));
        self.apply_changes()?;
        Ok(turn)
    }

    /// Runs up to `endpoint`, and past it while the thread is in code that no
    /// turn may end in.
    ///
    /// # Safety
    /// `context` must be a context of this scheduler, in no other use.
    unsafe fn run_slice(
        &self,
        context: *mut Context,
        mut endpoint: u64,
        thread: u32,
    ) -> (NlSliceEnd, NlFault) {
        let (executor, memory) = self.executor();
        let mut fault = NlFault::new(c"", 0, 0, 0, Access::Read);
        loop {
            // SAFETY: the parts are live, and no borrow of the state is held.
            unsafe {
                let end = nl_executor_run_slice(
                    executor,
                    context.cast(),
                    memory,
                    endpoint,
                    thread,
                    &mut fault,
                );
                let (pc, lr) = ((*context).cpu.pc, (*context).cpu.lr);
                if end != NlSliceEnd::Quantum || self.state().machine.may_end_turn(pc, lr) {
                    return (end, fault);
                }
                endpoint = count(context) + 1;
            }
        }
    }

    fn end_turn(&self, turn: OpenTurn, goes_on: bool) -> Result<u64, Error> {
        // SAFETY: the pointer is one of ours.
        let delta = unsafe { count(turn.context) }.wrapping_sub(turn.before);
        let ticks = self.state().spend(delta);
        self.coreinit().advance_ticks(ticks);
        {
            let mut state = self.state();
            if turn.exited {
                state.machine.exit();
            }
            state.machine.end_turn(goes_on);
        }
        self.apply_changes()?;
        Ok(turn.executed.wrapping_add(delta))
    }
}
