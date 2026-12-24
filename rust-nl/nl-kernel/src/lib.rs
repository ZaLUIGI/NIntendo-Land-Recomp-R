//! Shares one host thread between the console's three cores.
//!
//! Each core gets one turn per round and gives it to its most important ready
//! thread. Titles rely on that order: a lesser thread never runs on a core
//! while a more important one is ready there.

#[cfg(test)]
mod tests;

const CORES: usize = 3;

/// The main core leads, as most titles wait on it.
const CORE_ORDER: [usize; CORES] = [1, 0, 2];

/// A title starts on the main core and stays there. Titles keep separate data
/// for each core, so moving this thread would make it share another's.
pub const NL_MAIN_THREAD_AFFINITY: u8 = 0b010;

/// One guest thread, as the scheduler sees it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlThread {
    pub address: u32,
    /// Lower numbers are more important.
    pub priority: i32,
    /// Grows each time a thread becomes ready, so equals take turns.
    pub ready_order: u64,
    /// One bit per core the thread may run on.
    pub affinity: u8,
    /// The core only this thread may use, or a number past the last core.
    pub pinned_core: u8,
    pub ready: bool,
}

/// Where the round stands. All zeros is a new round.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlScheduler {
    /// The core of the running thread.
    pub core: u32,
    /// A thread just woken for another core, or 0. It goes ahead of the round.
    pub woken: u32,
    /// The thread each core ran in this round.
    turns: [u32; 3],
    done: [bool; 3],
}

impl NlThread {
    fn may_use(&self, core: usize) -> bool {
        self.affinity & (1 << core) != 0
            && (usize::from(self.pinned_core) >= CORES || usize::from(self.pinned_core) == core)
    }
}

impl NlScheduler {
    pub fn start_round(&mut self) {
        self.turns = [0; CORES];
        self.done = [false; CORES];
    }

    /// The index of the thread to run next. `excluded` is left out.
    pub fn next(&mut self, threads: &[NlThread], excluded: u32) -> Option<usize> {
        let woken = std::mem::take(&mut self.woken);
        if woken != 0 {
            for core in (0..CORES).filter(|&core| core != self.core as usize) {
                let best = self.most_important(threads, core, excluded);
                if let Some(index) = best.filter(|&index| threads[index].address == woken) {
                    return Some(self.give_turn(threads, core, index));
                }
            }
        }
        for _ in 0..2 {
            for core in CORE_ORDER {
                if self.done[core] {
                    continue;
                }
                if let Some(index) = self.most_important(threads, core, excluded) {
                    return Some(self.give_turn(threads, core, index));
                }
                self.done[core] = true;
            }
            self.start_round();
        }
        None
    }

    fn give_turn(&mut self, threads: &[NlThread], core: usize, index: usize) -> usize {
        self.core = core as u32;
        self.turns[core] = threads[index].address;
        self.done[core] = true;
        index
    }

    fn most_important(&self, threads: &[NlThread], core: usize, excluded: u32) -> Option<usize> {
        let owner = threads
            .iter()
            .find(|thread| usize::from(thread.pinned_core) == core)
            .map(|thread| thread.address);
        let ran_elsewhere =
            |address| (0..CORES).any(|other| other != core && self.turns[other] == address);
        threads
            .iter()
            .enumerate()
            .filter(|(_, thread)| {
                thread.ready
                    && thread.address != excluded
                    && thread.may_use(core)
                    && owner.is_none_or(|owner| owner == thread.address)
                    && !ran_elsewhere(thread.address)
            })
            .min_by_key(|(_, thread)| (thread.priority, thread.ready_order))
            .map(|(index, _)| index)
    }
}

/// Returns the index of the thread to run next, or -1 when none is ready, and
/// sets the scheduler's core to the one it runs on.
///
/// # Safety
/// `scheduler` must be valid and `threads` must point to `count` threads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_next(
    scheduler: *mut NlScheduler,
    threads: *const NlThread,
    count: usize,
    excluded: u32,
) -> i32 {
    if count == 0 {
        return -1;
    }
    // SAFETY: the caller passes `count` valid threads.
    let threads = unsafe { std::slice::from_raw_parts(threads, count) };
    // SAFETY: the caller passes a valid scheduler that nothing else is using.
    let scheduler = unsafe { &mut *scheduler };
    scheduler
        .next(threads, excluded)
        .map_or(-1, |index| index as i32)
}

/// Gives every core a turn again.
///
/// # Safety
/// `scheduler` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_scheduler_start_round(scheduler: *mut NlScheduler) {
    // SAFETY: the caller passes a valid scheduler that nothing else is using.
    unsafe { &mut *scheduler }.start_round();
}
