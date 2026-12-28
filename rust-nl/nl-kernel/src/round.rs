//! Which thread each core runs next.

use crate::threads::{NlThreadState, Thread};

pub(crate) const CORES: usize = 3;

/// The main core leads, as most titles wait on it.
const CORE_ORDER: [usize; CORES] = [1, 0, 2];

#[derive(Clone, Default)]
pub struct Round {
    /// The core of the running thread.
    pub core: usize,
    /// A thread just woken for another core, or 0. It goes ahead of the round.
    pub woken: u32,
    /// The thread that runs a callback, or 0. Callbacks interrupt the console's
    /// threads, so it goes ahead of its core's others.
    pub interrupting: u32,
    /// The thread each core ran in this round.
    turns: [u32; CORES],
    done: [bool; CORES],
}

impl Thread {
    fn may_use(&self, core: usize) -> bool {
        self.affinity & (1 << core) != 0
            && (usize::from(self.pinned_core) >= CORES || usize::from(self.pinned_core) == core)
    }
}

impl Round {
    pub fn restart(&mut self) {
        self.turns = [0; CORES];
        self.done = [false; CORES];
    }

    /// The index of the thread to run next. `excluded` is left out.
    pub fn next(&mut self, threads: &[Thread], excluded: u32) -> Option<usize> {
        let woken = std::mem::take(&mut self.woken);
        if woken != 0 {
            for core in (0..CORES).filter(|&core| core != self.core) {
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
            self.restart();
        }
        None
    }

    fn give_turn(&mut self, threads: &[Thread], core: usize, index: usize) -> usize {
        self.core = core;
        self.turns[core] = threads[index].address;
        self.done[core] = true;
        index
    }

    fn most_important(&self, threads: &[Thread], core: usize, excluded: u32) -> Option<usize> {
        // A pinned thread that sleeps may wait for one that needs its core.
        let owner = threads
            .iter()
            .find(|thread| {
                usize::from(thread.pinned_core) == core && thread.state == NlThreadState::Ready
            })
            .map(|thread| thread.address);
        let ran_elsewhere =
            |address| (0..CORES).any(|other| other != core && self.turns[other] == address);
        threads
            .iter()
            .enumerate()
            .filter(|(_, thread)| {
                thread.state == NlThreadState::Ready
                    && thread.address != excluded
                    && thread.may_use(core)
                    && owner.is_none_or(|owner| owner == thread.address)
                    && !ran_elsewhere(thread.address)
            })
            .min_by_key(|(_, thread)| {
                let waits_for_callback = thread.address != self.interrupting;
                (waits_for_callback, thread.priority, thread.ready_order)
            })
            .map(|(index, _)| index)
    }
}
