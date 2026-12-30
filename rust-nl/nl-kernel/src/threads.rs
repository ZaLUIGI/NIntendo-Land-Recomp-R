//! What the scheduler knows about each thread.

/// The core a thread is pinned to when it is not pinned.
const NO_CORE: u8 = 0xFF;

/// The numbers are the ones a title sees in its thread structure.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlThreadState {
    Suspended = 0,
    Ready = 1,
    Running = 2,
    Waiting = 4,
    Moribund = 8,
}

#[derive(Clone, Debug)]
pub struct Thread {
    pub address: u32,
    /// Lower numbers are more important.
    pub priority: i32,
    /// One bit per core the thread may run on.
    pub affinity: u8,
    /// The core only this thread may use, or a number past the last core.
    pub pinned_core: u8,
    pub state: NlThreadState,
    /// Grows each time a thread becomes ready, so equals take turns.
    pub ready_order: u64,
    /// Turns that the next sound callback leaves to this thread, which the
    /// last one woke.
    pub turns_ahead: u8,
    pub wait: Wait,
    pub timed_out: bool,
}

/// What ends a thread's wait: a wake on `object`, a time, or either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wait {
    pub object: u32,
    pub until: Option<u64>,
}

impl Thread {
    pub fn new(address: u32, priority: i32, affinity: u8) -> Self {
        Self {
            address,
            priority,
            affinity,
            pinned_core: NO_CORE,
            state: NlThreadState::Suspended,
            ready_order: 0,
            turns_ahead: 0,
            wait: Wait::default(),
            timed_out: false,
        }
    }

    pub fn unpin(&mut self) {
        self.pinned_core = NO_CORE;
    }

    pub fn waits(&self) -> bool {
        self.state == NlThreadState::Waiting
    }

    pub fn waits_on(&self, object: u32) -> bool {
        self.waits() && self.wait.object == object
    }

    /// When the thread's wait ends by itself.
    pub fn deadline(&self) -> Option<u64> {
        self.wait.until.filter(|_| self.waits())
    }
}
