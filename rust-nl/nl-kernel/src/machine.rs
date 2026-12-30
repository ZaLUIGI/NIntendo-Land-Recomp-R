//! The threads of a title and what each of them waits for.

use std::collections::VecDeque;
use std::ops::Range;

use crate::alarms::Alarms;
use crate::round::{CORES, Round};
use crate::threads::{NlThreadState, Thread, Wait};

/// A function of the title that the console calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Callback {
    pub function: u32,
    pub argument: u32,
    /// The thread that asked for it and that it must not interrupt, or 0.
    pub owner: u32,
    /// An alarm's handler, which may run on a thread that waits.
    pub alarm: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// Thread `address` is now in state `value`.
    State,
    /// Thread `address` no longer waits on the object `value`.
    TimedOut,
    /// Alarm `address` went off and does so again at `value`, unless it is 0.
    AlarmFired,
}

/// Something the title's memory has to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub address: u32,
    pub value: u64,
}

/// A waiting thread lent to a callback. It waits on when the callback ends.
struct Lent {
    thread: usize,
    wait: Wait,
    woken: bool,
}

/// Enough for a sound thread to do its work for one callback.
const TURNS_AFTER_WAKING: u8 = 8;

/// The thread that runs next, and the callback it starts with.
#[derive(Debug, PartialEq, Eq)]
pub struct Turn {
    pub thread: u32,
    pub callback: Option<Callback>,
}

#[derive(Default)]
pub struct Machine {
    threads: Vec<Thread>,
    current: Option<usize>,
    round: Round,
    ready_order: u64,
    alarms: Alarms,
    queued: VecDeque<Callback>,
    active: Option<(usize, Callback)>,
    lent: Option<Lent>,
    changes: VecDeque<Change>,
    /// Code in which a turn may not end.
    whole: Vec<Range<u32>>,
    /// True while the title holds AXUserBegin protection.
    sound_protected: bool,
    /// Bit `core` is set while interrupts are disabled on that core.
    disabled_interrupts: u8,
}

impl Machine {
    /// Fails if the thread exists and has not ended. A title may use the
    /// memory of an ended thread for a new one.
    pub fn add(&mut self, address: u32, priority: i32, affinity: u8) -> bool {
        let thread = Thread::new(address, priority, affinity);
        match self.index(address) {
            None => self.threads.push(thread),
            Some(index) if self.threads[index].state == NlThreadState::Moribund => {
                self.threads[index] = thread;
            }
            Some(_) => return false,
        }
        true
    }

    pub fn index(&self, address: u32) -> Option<usize> {
        self.threads
            .iter()
            .position(|thread| thread.address == address)
    }

    pub fn threads(&self) -> &[Thread] {
        &self.threads
    }

    pub fn thread(&self, address: u32) -> Option<&Thread> {
        self.index(address).map(|index| &self.threads[index])
    }

    pub fn thread_mut(&mut self, address: u32) -> Option<&mut Thread> {
        self.index(address).map(|index| &mut self.threads[index])
    }

    pub fn current(&self) -> Option<&Thread> {
        self.current.map(|index| &self.threads[index])
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn core(&self) -> usize {
        self.round.core
    }

    pub fn take_change(&mut self) -> Option<Change> {
        self.changes.pop_front()
    }

    /// Keeps other threads off the current core. Fails if the core or the
    /// thread is already pinned otherwise.
    pub fn pin(&mut self) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let core = self.round.core;
        let is_here = |thread: &Thread| usize::from(thread.pinned_core) == core;
        let taken = self
            .threads
            .iter()
            .enumerate()
            .any(|(index, thread)| index != current && is_here(thread));
        let thread = &mut self.threads[current];
        if taken || (usize::from(thread.pinned_core) < CORES && !is_here(thread)) {
            return false;
        }
        thread.pinned_core = core as u8;
        true
    }

    pub fn unpin(&mut self) -> bool {
        let core = self.round.core;
        let current = self.current.map(|index| &mut self.threads[index]);
        match current.filter(|thread| usize::from(thread.pinned_core) == core) {
            Some(thread) => {
                thread.unpin();
                true
            }
            None => false,
        }
    }

    fn set_state(&mut self, index: usize, state: NlThreadState) {
        self.threads[index].state = state;
        self.changes.push_back(Change {
            kind: ChangeKind::State,
            address: self.threads[index].address,
            value: state as u64,
        });
    }

    fn make_ready(&mut self, index: usize) {
        let thread = &mut self.threads[index];
        thread.wait = Wait::default();
        if thread.state == NlThreadState::Waiting {
            let by_sound = self
                .active
                .as_ref()
                .is_some_and(|(_, callback)| !callback.alarm);
            thread.turns_ahead = if by_sound { TURNS_AFTER_WAKING } else { 0 };
        }
        thread.ready_order = self.ready_order;
        self.ready_order += 1;
        self.set_state(index, NlThreadState::Ready);
    }

    pub fn resume(&mut self, address: u32) -> bool {
        let Some(index) = self.index(address) else {
            return false;
        };
        if self.threads[index].state == NlThreadState::Suspended {
            self.make_ready(index);
        }
        true
    }

    /// Makes a thread wait for `object`. Fails if it is unknown or has ended.
    pub fn block(&mut self, address: u32, object: u32) -> bool {
        let Some(index) = self.index(address) else {
            return false;
        };
        if self.threads[index].state == NlThreadState::Moribund {
            return false;
        }
        self.threads[index].wait.object = object;
        self.set_state(index, NlThreadState::Waiting);
        true
    }

    /// Makes the current thread wait until `tick`, or for `object` if that
    /// comes first and is not 0.
    pub fn block_until(&mut self, object: u32, tick: u64) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let thread = &mut self.threads[current];
        thread.wait = Wait {
            object,
            until: Some(tick),
        };
        if object != 0 {
            thread.timed_out = false;
        }
        self.set_state(current, NlThreadState::Waiting);
        true
    }

    /// Fails if the thread is unknown or does not wait.
    pub fn wake(&mut self, address: u32) -> bool {
        let Some(index) = self.index(address) else {
            return false;
        };
        if let Some(lent) = self.lent.as_mut().filter(|lent| lent.thread == index) {
            lent.woken = true;
            // The callback may be what waits. A thread woken too soon waits again.
            if self.threads[index].waits() {
                self.make_ready(index);
            }
            return true;
        }
        if !self.threads[index].waits() {
            return false;
        }
        self.make_ready(index);
        let other_cores = 0b111 & !(1 << self.round.core);
        if self.current.is_some()
            && self.threads[index].affinity & other_cores != 0
            && self.round.woken == 0
        {
            self.round.woken = address;
        }
        true
    }

    pub fn keep_whole(&mut self, code: Range<u32>) {
        self.whole.push(code);
    }

    /// Whether a turn may end at `pc`. A call made from code that is kept
    /// whole is part of it, which the return address `lr` tells.
    pub fn may_end_turn(&self, pc: u32, lr: u32) -> bool {
        !self
            .whole
            .iter()
            .any(|code| code.contains(&pc) || code.contains(&lr))
    }

    pub fn wake_waiters(&mut self, object: u32) {
        if let Some(lent) = self.lent.as_mut().filter(|lent| lent.wait.object == object) {
            lent.woken = true;
        }
        for index in 0..self.threads.len() {
            if self.threads[index].waits_on(object) {
                self.make_ready(index);
            }
        }
    }

    /// Ends the current thread.
    pub fn exit(&mut self) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        self.set_state(current, NlThreadState::Moribund);
        true
    }

    pub fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32) {
        self.alarms.arm(alarm, tick, period, handler);
    }

    pub fn disarm_alarm(&mut self, alarm: u32) -> bool {
        self.alarms.disarm(alarm)
    }

    /// `on_caller` keeps the callback back until the current thread waits.
    pub fn queue_callback(&mut self, function: u32, argument: u32, on_caller: bool) {
        if function == 0 {
            return;
        }
        let owner = self.current().filter(|_| on_caller);
        self.queued.push_back(Callback {
            function,
            argument,
            owner: owner.map_or(0, |thread| thread.address),
            alarm: false,
        });
    }

    fn fire_due_alarms(&mut self, now: u64) {
        while let Some(fired) = self.alarms.take_due(now) {
            self.changes.push_back(Change {
                kind: ChangeKind::AlarmFired,
                address: fired.alarm,
                value: fired.next_tick,
            });
            self.wake_waiters(fired.alarm);
            let callback = Callback {
                function: fired.handler,
                argument: fired.alarm,
                owner: 0,
                alarm: true,
            };
            if fired.handler != 0 && !self.queued.contains(&callback) {
                self.queued.push_back(callback);
            }
        }
    }

    fn wake_at_deadline(&mut self, index: usize) {
        let thread = &mut self.threads[index];
        if thread.wait.object != 0 {
            thread.timed_out = true;
            self.changes.push_back(Change {
                kind: ChangeKind::TimedOut,
                address: thread.address,
                value: thread.wait.object.into(),
            });
        }
        self.make_ready(index);
    }

    fn wake_elapsed(&mut self, now: u64) {
        self.fire_due_alarms(now);
        for index in 0..self.threads.len() {
            if self.threads[index].deadline().is_some_and(|at| at <= now) {
                self.wake_at_deadline(index);
            }
        }
    }

    /// Moves `now` to the next time that lets a thread go on. Fails if there
    /// is none.
    fn skip_to_deadline(&mut self, now: &mut u64) -> bool {
        let earliest = (0..self.threads.len())
            .filter_map(|index| Some((self.threads[index].deadline()?, index)))
            .min();
        let handlers_can_run = self.active.is_none() && self.threads.iter().any(Thread::waits);
        let alarm = self.alarms.next_useful(|alarm, handler| {
            handler != 0 && handlers_can_run
                || self.threads.iter().any(|thread| thread.waits_on(alarm))
        });
        let Some(target) = earliest.map(|(at, _)| at).into_iter().chain(alarm).min() else {
            return false;
        };
        *now = target.max(*now);
        if let Some((_, index)) = earliest.filter(|(at, _)| at <= now) {
            self.wake_at_deadline(index);
        }
        true
    }

    pub fn set_sound_gates(&mut self, sound_protected: bool, disabled_interrupts: u8) {
        self.sound_protected = sound_protected;
        self.disabled_interrupts = disabled_interrupts;
    }

    fn sound_allowed_on(&self, index: usize) -> bool {
        !self.sound_protected && (self.disabled_interrupts & self.threads[index].affinity) == 0
    }

    /// Picks the thread that runs next, moving `now` on while every thread
    /// waits. Returns nothing if they would wait for ever.
    pub fn start_turn(&mut self, now: &mut u64) -> Option<Turn> {
        loop {
            self.wake_elapsed(*now);
            self.round.interrupting = self
                .active
                .map_or(0, |(index, _)| self.threads[index].address);
            let before = self.round.clone();
            let next = self.round.next(&self.threads, 0);
            let (index, callback) = match self.startable_callback(next.is_some()) {
                Some(place) if self.queued[place].alarm => {
                    (next.or_else(|| self.lend_waiting_thread()), Some(place))
                }
                Some(place)
                    if !self.sound_protected && self.owner_is_blocked(self.queued[place].owner) =>
                {
                    // The callback's thread takes the place of `next` in the round.
                    let after = std::mem::replace(&mut self.round, before);
                    match self.round.next(&self.threads, self.queued[place].owner) {
                        Some(index) if self.sound_allowed_on(index) => (Some(index), Some(place)),
                        _ => {
                            self.round = after;
                            (next, None)
                        }
                    }
                }
                _ => (next, None),
            };
            if let Some(index) = index {
                return Some(self.give_turn(index, callback));
            }
            if !self.skip_to_deadline(now) {
                return None;
            }
        }
    }

    /// The place in the queue of the callback that may start now. With no
    /// thread ready only an alarm's handler can, and it passes the others.
    fn startable_callback(&self, thread_is_ready: bool) -> Option<usize> {
        if self.active.is_some() {
            return None;
        }
        self.queued
            .iter()
            .position(|callback| callback.alarm || (thread_is_ready && self.sound_may_go_on()))
    }

    /// On the console, time passes between two sound callbacks, in which the
    /// threads that wait for the first one do their part.
    fn sound_may_go_on(&self) -> bool {
        let has_work =
            |thread: &Thread| thread.turns_ahead > 0 && thread.state == NlThreadState::Ready;
        !self.sound_protected && !self.threads.iter().any(has_work)
    }

    /// `callback` is the place in the queue of the one to start with.
    fn give_turn(&mut self, index: usize, callback: Option<usize>) -> Turn {
        let callback = callback.and_then(|place| self.queued.remove(place));
        if let Some(callback) = callback {
            self.active = Some((index, callback));
        }
        self.current = Some(index);
        let turns = &mut self.threads[index].turns_ahead;
        *turns = turns.saturating_sub(1);
        self.set_state(index, NlThreadState::Running);
        Turn {
            thread: self.threads[index].address,
            callback,
        }
    }

    fn owner_is_blocked(&self, owner: u32) -> bool {
        self.thread(owner).is_none_or(|thread| {
            !matches!(thread.state, NlThreadState::Ready | NlThreadState::Running)
        })
    }

    fn lend_waiting_thread(&mut self) -> Option<usize> {
        let index = self.threads.iter().position(Thread::waits)?;
        self.lent = Some(Lent {
            thread: index,
            wait: self.threads[index].wait,
            woken: false,
        });
        self.round.core = self.threads[index].affinity.trailing_zeros() as usize;
        Some(index)
    }

    /// Ends the current thread's turn. With `goes_on` it stays ready, unless
    /// it now waits or has ended.
    pub fn end_turn(&mut self, goes_on: bool) {
        if let Some(index) = self.current.take()
            && goes_on
            && self.threads[index].state == NlThreadState::Running
        {
            self.make_ready(index);
        }
    }

    /// The callback that the current thread runs.
    pub fn active_callback(&self) -> Option<Callback> {
        self.active
            .filter(|(index, _)| self.current == Some(*index))
            .map(|(_, callback)| callback)
    }

    /// Lets the current thread go on where its callback interrupted it.
    pub fn end_callback(&mut self) -> bool {
        let Some(index) = self.current.filter(|_| self.active_callback().is_some()) else {
            return false;
        };
        self.active = None;
        match self.lent.take_if(|lent| lent.thread == index) {
            Some(lent) if !lent.woken => {
                self.threads[index].wait = lent.wait;
                self.set_state(index, NlThreadState::Waiting);
            }
            _ => self.make_ready(index),
        }
        true
    }

    /// Forgets the callbacks, both the queued ones and the one that runs.
    pub fn clear_callbacks(&mut self) {
        self.queued.clear();
        self.round.restart();
        self.active = None;
        self.lent = None;
    }
}
