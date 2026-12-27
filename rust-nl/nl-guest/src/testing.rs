//! A small stand-in for the game in the tests of the libraries.

use std::ops::Range;

use crate::{
    Console, Fault, Guest, Library, Memory, NlAccess, NlHook, NlNewThread, NlRunning,
    NlThreadStatus,
};

pub const BASE: u32 = 0x1000_0000;

/// Memory from `BASE` up that may be read, written and run.
pub struct Ram(pub Vec<u8>);

impl Ram {
    fn range(&self, address: u32, length: usize) -> Result<Range<usize>, Fault> {
        let start = address.checked_sub(BASE).ok_or(Fault)? as usize;
        let end = start + length;
        if end > self.0.len() {
            Err(Fault)
        } else {
            Ok(start..end)
        }
    }
}

impl Memory for Ram {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        bytes.copy_from_slice(&self.0[self.range(address, bytes.len())?]);
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;
        self.0[range].copy_from_slice(bytes);
        Ok(())
    }

    fn check(&self, address: u32, length: u32, _: NlAccess) -> Result<(), Fault> {
        self.range(address, length as usize).map(|_| ())
    }

    fn refuse(&mut self, _: &str, _: u32, _: NlAccess) -> Fault {
        Fault
    }
}

/// A clock that stands still until the test moves it.
#[derive(Default)]
pub struct Clock {
    pub core: u32,
    pub thread: u32,
    pub ticks: u64,
    /// The address, the tick, the period and the handler of each armed alarm.
    pub alarms: Vec<(u32, u64, u64, u32)>,
    /// The objects the calling thread blocked on.
    pub blocked: Vec<u32>,
    /// The objects whose waiters were woken.
    pub woken: Vec<u32>,
    /// The function, the argument and whether the caller runs it.
    pub callbacks: Vec<(u32, u32, bool)>,
    /// Tasks started synchronously on the calling thread.
    pub started_tasks: Vec<(u32, u32)>,
    /// Result returned by the next `take_task_result` call.
    pub task_result: Option<u32>,
    /// How long the calling thread asked to sleep, each time.
    pub slept: Vec<u64>,
    /// The values the runtime's hooks were run with.
    pub hooked: Vec<u32>,
    pub priority: i32,
    /// The threads the scheduler knows, and whether each still runs.
    pub threads: Vec<(u32, NlThreadStatus)>,
    pub added: Vec<NlNewThread>,
    pub resumed: Vec<u32>,
    pub woken_threads: Vec<u32>,
    /// The object and the longest time of each timed block.
    pub timed_blocks: Vec<(u32, u64)>,
    /// Whether the next timed wait has run out.
    pub timed_out: bool,
    pub rescheduled: u32,
}

impl Console for Clock {
    fn core(&self) -> u32 {
        self.core
    }

    fn current_thread(&self) -> u32 {
        self.thread
    }

    fn ticks(&self) -> u64 {
        self.ticks
    }

    fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32) {
        self.disarm_alarm(alarm);
        self.alarms.push((alarm, tick, period, handler));
    }

    fn disarm_alarm(&mut self, alarm: u32) -> bool {
        let armed = self.alarms.len();
        self.alarms.retain(|armed| armed.0 != alarm);
        self.alarms.len() < armed
    }

    fn block_current(&mut self, object: u32) {
        self.blocked.push(object);
    }

    fn wake_waiters(&mut self, object: u32) {
        self.woken.push(object);
    }

    fn queue_callback(
        &mut self,
        function: u32,
        argument: u32,
        on_caller: bool,
    ) -> Result<(), Fault> {
        if function != 0 {
            self.callbacks.push((function, argument, on_caller));
        }
        Ok(())
    }

    fn start_task(&mut self, function: u32, argument: u32) -> Result<(), Fault> {
        self.started_tasks.push((function, argument));
        Ok(())
    }

    fn sleep(&mut self, ticks: u64) {
        self.slept.push(ticks);
    }

    fn run_hook(&mut self, _hook: NlHook, value: u32) -> Result<(), Fault> {
        self.hooked.push(value);
        Ok(())
    }

    fn take_task_result(&mut self) -> Option<u32> {
        self.task_result.take()
    }

    fn running(&mut self) -> Result<NlRunning, Fault> {
        Ok(NlRunning {
            thread: self.thread,
            core: self.core,
            priority: self.priority,
        })
    }

    fn thread_state(&self, thread: u32) -> NlThreadStatus {
        self.threads
            .iter()
            .find(|known| known.0 == thread)
            .map_or(NlThreadStatus::Unknown, |known| known.1)
    }

    fn add_suspended_thread(&mut self, thread: &NlNewThread) -> Result<(), Fault> {
        self.added.push(*thread);
        Ok(())
    }

    fn resume_thread(&mut self, thread: u32) {
        self.resumed.push(thread);
    }

    fn block_current_timed(&mut self, object: u32, ticks: u64) {
        self.timed_blocks.push((object, ticks));
    }

    fn take_wait_timeout(&mut self, _thread: u32) -> bool {
        std::mem::take(&mut self.timed_out)
    }

    fn wake_thread(&mut self, thread: u32) {
        self.woken_threads.push(thread);
    }

    fn reschedule(&mut self) {
        self.rescheduled += 1;
    }
}

pub struct Game {
    pub ram: Ram,
    pub clock: Clock,
    pub gpr: [u32; 32],
    pub fpr: [[u64; 2]; 32],
    pub lr: u32,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            ram: Ram(vec![0; 0x10000]),
            clock: Clock::default(),
            gpr: [0; 32],
            fpr: [[0; 2]; 32],
            lr: 0,
        }
    }
}

impl Game {
    /// Calls `symbol` with `arguments` and returns register 3.
    pub fn call(
        &mut self,
        library: &mut dyn Library,
        symbol: &str,
        arguments: &[u32],
    ) -> Result<u32, Fault> {
        let index = (0..library.len())
            .find(|&index| library.name(index).symbol == symbol)
            .expect("the library has the call");
        self.gpr[3..3 + arguments.len()].copy_from_slice(arguments);
        let mut guest = Guest {
            gpr: &mut self.gpr,
            fpr: &mut self.fpr,
            lr: self.lr,
            memory: &mut self.ram,
            console: &mut self.clock,
        };
        library.call(index, &mut guest)?;
        Ok(self.gpr[3])
    }

    pub fn text(&mut self, address: u32, text: &str) {
        self.bytes(address, text.len() + 1)
            .copy_from_slice(format!("{text}\0").as_bytes());
    }

    pub fn set_word(&mut self, address: u32, value: u32) {
        self.bytes(address, 4).copy_from_slice(&value.to_be_bytes());
    }

    pub fn word(&mut self, address: u32) -> u32 {
        let mut word = [0; 4];
        word.copy_from_slice(self.bytes(address, 4));
        u32::from_be_bytes(word)
    }

    pub fn bytes(&mut self, address: u32, length: usize) -> &mut [u8] {
        let range = self.ram.range(address, length).expect("inside the memory");
        &mut self.ram.0[range]
    }
}
