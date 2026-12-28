use crate::{NlAccess, NlHook, NlNewThread, NlRunning, NlThreadStatus};

const STRING_START_CAPACITY: usize = 64;

/// The game did something it may not. The runtime knows what, and stops it.
#[derive(Debug, PartialEq, Eq)]
pub struct Fault;

/// The game's memory.
pub trait Memory {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault>;
    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault>;
    /// Fails unless the game may use the whole range that way.
    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault>;
    /// Stops the game for a reason other than a bad range.
    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault;
    /// Like `check`, but the range must also lie in a single mapping.
    fn check_whole(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.check(address, length, access)
    }
    /// Like `refuse`, for an object that is not one word wide.
    fn refuse_sized(&mut self, reason: &str, address: u32, _width: u32, access: NlAccess) -> Fault {
        self.refuse(reason, address, access)
    }
    /// Borrows a contiguous readable range when backed by flat memory.
    fn slice(&self, _address: u32, _length: usize) -> Option<&[u8]> {
        None
    }
}

/// The clock, the alarms and the cores.
pub trait Console {
    /// The core the calling thread runs on.
    fn core(&self) -> u32;
    /// The calling thread's address, or zero without a scheduler.
    fn current_thread(&self) -> u32 {
        0
    }
    fn ticks(&self) -> u64;
    /// Calls `handler` at `tick` with the address of the alarm, and then every
    /// `period` ticks unless that is zero.
    fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32);
    /// Returns whether the alarm was armed.
    fn disarm_alarm(&mut self, alarm: u32) -> bool;
    /// Blocks the calling thread on `object` and re-runs this call once woken.
    fn block_current(&mut self, _object: u32) {}
    /// Wakes the threads that wait on the object at this address.
    fn wake_waiters(&mut self, object: u32);
    /// Has the title run `function` with `argument` soon, unless `function` is
    /// zero. `on_caller` asks for the calling thread instead of any.
    fn queue_callback(
        &mut self,
        function: u32,
        argument: u32,
        on_caller: bool,
    ) -> Result<(), Fault>;
    /// Runs `function(argument)` on the calling thread and re-runs this call
    /// when it returns, making its return value available via `take_task_result`.
    fn start_task(&mut self, _function: u32, _argument: u32) -> Result<(), Fault> {
        Ok(())
    }
    /// Whether threads are scheduled, so that there is a clock and cores.
    fn scheduled(&self) -> bool {
        true
    }
    /// Sleeps the calling thread, which resumes after this call.
    fn sleep(&mut self, _ticks: u64) {}
    /// Keeps the calling thread on its core until `unpin_core`.
    fn pin_core(&mut self) -> Result<(), Fault> {
        Ok(())
    }
    fn unpin_core(&mut self) -> Result<(), Fault> {
        Ok(())
    }
    /// Has the runtime run one of its own functions with `value`.
    fn run_hook(&mut self, _hook: NlHook, _value: u32) -> Result<(), Fault> {
        Ok(())
    }
    /// Where the call was made from.
    fn pc(&self) -> u32 {
        0
    }
    /// The calling thread. Fails if the scheduler runs none.
    fn running(&mut self) -> Result<NlRunning, Fault> {
        Ok(NlRunning {
            thread: self.current_thread(),
            core: self.core(),
            priority: 0,
        })
    }
    /// The calling thread's floating-point status and control register.
    fn float_control(&self) -> u32 {
        0
    }
    fn thread_state(&self, _thread: u32) -> NlThreadStatus {
        NlThreadStatus::Unknown
    }
    fn add_suspended_thread(&mut self, _thread: &NlNewThread) -> Result<(), Fault> {
        Ok(())
    }
    fn resume_thread(&mut self, _thread: u32) {}
    fn set_affinity(&mut self, _thread: u32, _affinity: u8) {}
    /// Blocks like `block_current`, but for `ticks` at most.
    fn block_current_timed(&mut self, _object: u32, _ticks: u64) {}
    /// True once, after the thread's timed wait ran out.
    fn take_wait_timeout(&mut self, _thread: u32) -> bool {
        false
    }
    fn wake_thread(&mut self, _thread: u32) {}
    /// Returns from the callback the calling thread runs, or else ends it with
    /// `value`. Another thread may run next.
    fn leave_thread(&mut self, _value: i32) {}
    /// Lets another thread run; the calling one resumes after this call.
    fn reschedule(&mut self) {}
    fn stop_title(&mut self) {}
    /// Returns the result of the task started by this thread if it just returned.
    fn take_task_result(&mut self) -> Option<u32> {
        None
    }
}

/// The thread that made a call.
pub struct Guest<'a> {
    pub gpr: &'a mut [u32; 32],
    pub fpr: &'a mut [[u64; 2]; 32],
    /// Where the call returns to.
    pub lr: u32,
    pub memory: &'a mut dyn Memory,
    pub console: &'a mut dyn Console,
}

impl Guest<'_> {
    /// Ends a call that returns `value`.
    pub fn answer(&mut self, value: u32) -> Result<(), Fault> {
        self.gpr[3] = value;
        Ok(())
    }

    pub fn answer_float(&mut self, value: f64) -> Result<(), Fault> {
        self.fpr[1][0] = value.to_bits();
        Ok(())
    }

    pub fn read_word(&self, address: u32) -> Result<u32, Fault> {
        let mut bytes = [0; 4];
        self.memory.read(address, &mut bytes)?;
        Ok(u32::from_be_bytes(bytes))
    }

    pub fn write_word(&mut self, address: u32, value: u32) -> Result<(), Fault> {
        self.memory.write(address, &value.to_be_bytes())
    }

    /// The text at `address`, or nothing if it is null, not UTF-8 or has no
    /// end within `limit` bytes.
    pub fn string(&self, address: u32, limit: u32) -> Result<Option<String>, Fault> {
        if address == 0 {
            return Ok(None);
        }
        let mut text = Vec::with_capacity(STRING_START_CAPACITY);
        for offset in 0..limit {
            let mut byte = [0];
            self.memory.read(address.wrapping_add(offset), &mut byte)?;
            if byte[0] == 0 {
                return Ok(String::from_utf8(text).ok());
            }
            text.push(byte[0]);
        }
        Ok(None)
    }
}
