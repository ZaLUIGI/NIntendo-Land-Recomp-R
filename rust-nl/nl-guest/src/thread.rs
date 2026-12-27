//! What a library and the scheduler tell each other about threads.

/// The thread the scheduler runs.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NlRunning {
    pub thread: u32,
    pub core: u32,
    pub priority: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlThreadStatus {
    Unknown,
    Live,
    Ended,
}

/// A thread for the scheduler, with the registers it starts from.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NlNewThread {
    pub thread: u32,
    pub entry: u32,
    pub lr: u32,
    pub sp: u32,
    pub r2: u32,
    pub argc: u32,
    pub argv: u32,
    pub r13: u32,
    pub fpscr: u32,
    pub priority: i32,
    pub affinity: u8,
}
