//! Alarms a title has set, in the order they go off.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Armed {
    tick: u64,
    period: u64,
    handler: u32,
}

/// An alarm that has just gone off.
pub struct Fired {
    pub alarm: u32,
    pub handler: u32,
    /// When it goes off again, or 0 if it does not.
    pub next_tick: u64,
}

#[derive(Default)]
pub struct Alarms {
    armed: BTreeMap<u32, Armed>,
    order: BTreeSet<(u64, u32)>,
}

impl Alarms {
    /// An alarm that is already set gets the new time.
    pub fn arm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32) {
        self.disarm(alarm);
        let armed = Armed {
            tick,
            period,
            handler,
        };
        self.armed.insert(alarm, armed);
        self.order.insert((tick, alarm));
    }

    pub fn disarm(&mut self, alarm: u32) -> bool {
        let Some(armed) = self.armed.remove(&alarm) else {
            return false;
        };
        self.order.remove(&(armed.tick, alarm));
        true
    }

    pub fn take_due(&mut self, now: u64) -> Option<Fired> {
        let &(tick, alarm) = self.order.first().filter(|(tick, _)| *tick <= now)?;
        let Armed {
            period, handler, ..
        } = self.armed[&alarm];
        self.disarm(alarm);
        let mut next_tick = 0;
        if period != 0 {
            // Periods that have passed unseen count as one.
            next_tick = tick.wrapping_add(period.wrapping_mul((now - tick) / period + 1));
            self.arm(alarm, next_tick, period, handler);
        }
        Some(Fired {
            alarm,
            handler,
            next_tick,
        })
    }

    /// The time of the first alarm for which `lets_go_on(alarm, handler)`.
    pub fn next_useful(&self, lets_go_on: impl Fn(u32, u32) -> bool) -> Option<u64> {
        self.order
            .iter()
            .find(|(_, alarm)| lets_go_on(*alarm, self.armed[alarm].handler))
            .map(|(tick, _)| *tick)
    }
}
