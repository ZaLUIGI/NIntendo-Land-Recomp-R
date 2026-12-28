//! Functions of the title that run on one of its threads: the console's
//! callbacks, and the tasks a call waits for.

use std::ptr;
use std::sync::LazyLock;

use nl_machine::Context;

use crate::machine::Callback;
use crate::scheduler::{Error, NlScheduler};
use crate::title_memory::with_memory;

const STACK_GAP: u32 = 0x100;
const STACK_ALIGNMENT: u32 = 16;

/// The stack of a called function. The interrupted code may be about to use
/// its own frame or the space just below it, so this one is clear of both.
fn called_stack(stack: u32) -> u32 {
    stack.wrapping_sub(STACK_GAP) & !(STACK_ALIGNMENT - 1)
}

fn traces_callbacks() -> bool {
    static TRACES: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("NWIIU_CALLBACK_TRACE").is_some());
    *TRACES
}

/// Puts `saved` back into `context`, keeping the instruction count.
///
/// # Safety
/// `context` must be valid and in no other use.
unsafe fn restore(context: *mut Context, saved: Context) {
    // SAFETY: the caller vouches for the pointer.
    unsafe {
        let count = (*context).cpu.instruction_count;
        context.write(saved);
        (*context).cpu.instruction_count = count;
    }
}

impl NlScheduler {
    /// `external` callbacks may interrupt the thread that asks for them.
    pub fn queue_callback(
        &self,
        function: u32,
        argument: u32,
        external: bool,
    ) -> Result<(), Error> {
        if function != 0 {
            self.exit_thread()?;
        }
        let mut state = self.state();
        state.machine.queue_callback(function, argument, !external);
        Ok(())
    }

    /// # Safety
    /// `context` must be a context of this scheduler, in no other use.
    pub(crate) unsafe fn begin_callback(
        &self,
        context: *mut Context,
        thread: u32,
        callback: Callback,
    ) -> Result<(), Error> {
        if !callback.alarm {
            with_memory(self.memory(), |memory| {
                self.sound().before_callback(memory, callback.argument)
            })?;
        }
        // SAFETY: the caller vouches for the context.
        unsafe {
            if traces_callbacks() {
                let cpu = &(*context).cpu;
                eprintln!(
                    "CALLBACK begin function={:08X} thread={thread:08X} saved_pc={:08X} \
                     sp={:08X} r3={:08X}",
                    callback.function, cpu.pc, cpu.gpr[1], cpu.gpr[3]
                );
            }
            self.state().interrupted = Some(ptr::read(context));
            (*context).cpu.pc = callback.function;
            (*context).cpu.lr = self.exit_thread()?;
            let cpu = &mut (*context).cpu;
            cpu.gpr[1] = called_stack(cpu.gpr[1]);
            cpu.gpr[3] = callback.argument;
            // A finished request tells its callback 0, for success.
            cpu.gpr[4] = if callback.alarm { thread } else { 0 };
        }
        Ok(())
    }

    pub fn clear_callbacks(&self) {
        let mut state = self.state();
        state.machine.clear_callbacks();
        state.interrupted = None;
    }

    /// Ends the callback or the task that the current thread runs. False if it
    /// runs neither.
    pub fn return_from_callback(&self) -> Result<bool, Error> {
        let (callback, address, context) = {
            let state = self.state();
            let callback = state.machine.active_callback();
            let address = state.current()?.address;
            (callback, address, state.current_context()?)
        };
        let Some(callback) = callback else {
            // SAFETY: the pointer is one of ours.
            return Ok(unsafe { self.return_from_task(address, context) });
        };
        if traces_callbacks()
            && let Some(saved) = &self.state().interrupted
        {
            // SAFETY: the pointer is one of ours.
            let pc = unsafe { (*context).cpu.pc };
            eprintln!(
                "CALLBACK return thread={address:08X} callback_pc={pc:08X} \
                 restore_pc={:08X} sp={:08X} r3={:08X}",
                saved.cpu.pc, saved.cpu.gpr[1], saved.cpu.gpr[3]
            );
        }
        if !callback.alarm {
            with_memory(self.memory(), |memory| {
                self.sound().after_callback(memory, callback.argument)
            })?;
        }
        let saved = self.state().interrupted.take();
        if let Some(saved) = saved {
            // SAFETY: the pointer is one of ours.
            unsafe { restore(context, saved) };
        }
        self.state().machine.end_callback();
        self.apply_changes()?;
        Ok(true)
    }

    /// Calls `function` on the current thread. `cpu` comes back to what it is
    /// now once the function returns.
    ///
    /// # Safety
    /// `cpu` must be valid and in no other use.
    pub unsafe fn start_task(
        &self,
        cpu: *mut Context,
        function: u32,
        argument: u32,
    ) -> Result<(), Error> {
        {
            let mut state = self.state();
            let address = state.current()?.address;
            // SAFETY: the caller vouches for the context.
            let frame = unsafe { ptr::read(cpu) };
            state.task_frames.entry(address).or_default().push(frame);
        }
        // SAFETY: as above.
        unsafe {
            (*cpu).cpu.pc = function;
            (*cpu).cpu.lr = self.exit_thread()?;
            let cpu = &mut (*cpu).cpu;
            cpu.gpr[1] = called_stack(cpu.gpr[1]);
            cpu.gpr[3] = argument;
        }
        Ok(())
    }

    /// # Safety
    /// `context` must be the context of the thread at `address`.
    unsafe fn return_from_task(&self, address: u32, context: *mut Context) -> bool {
        let mut state = self.state();
        let frames = state.task_frames.get_mut(&address);
        let Some(frame) = frames.and_then(Vec::pop) else {
            return false;
        };
        // SAFETY: the caller vouches for the context.
        let result = unsafe { (*context).cpu.gpr[3] };
        // SAFETY: as above.
        unsafe { restore(context, frame) };
        state.task_results.insert(address, result);
        true
    }

    /// What the current thread's last task returned, once.
    pub fn take_task_result(&self) -> Result<Option<u32>, Error> {
        let mut state = self.state();
        let address = state.current()?.address;
        Ok(state.task_results.remove(&address))
    }
}
