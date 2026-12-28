//! Holds the game to the console's screen, whose refreshes it counts its time
//! by.

use std::time::{Duration, Instant};

const REFRESHES_PER_SECOND: u32 = 60;

#[derive(Default)]
pub struct Pace {
    /// When the last frame was due.
    shown: Option<Instant>,
}

impl Pace {
    /// Waits until a frame that stays for `refreshes` is over.
    pub fn wait(&mut self, refreshes: u32) {
        std::thread::sleep(self.time_left(Instant::now(), refreshes));
    }

    /// A late frame may be made up for by the next one, but no further.
    fn time_left(&mut self, now: Instant, refreshes: u32) -> Duration {
        let length = Duration::from_secs(1) * refreshes / REFRESHES_PER_SECOND;
        let due = self.shown.map_or(now, |shown| shown + length);
        self.shown = Some(if now > due + length { now } else { due });
        due.saturating_duration_since(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILLISECOND: Duration = Duration::from_millis(1);

    #[test]
    fn a_fast_frame_waits_for_its_refreshes() {
        let start = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.time_left(start, 1), Duration::ZERO);
        let left = pace.time_left(start + 6 * MILLISECOND, 1);
        assert_eq!(left.as_millis(), 10);
        let left = pace.time_left(start + 20 * MILLISECOND, 2);
        assert_eq!(left.as_millis(), 29);
    }

    #[test]
    fn a_late_frame_shortens_the_next_wait() {
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.time_left(start, 1);
        assert_eq!(pace.time_left(start + 20 * MILLISECOND, 1), Duration::ZERO);
        let left = pace.time_left(start + 25 * MILLISECOND, 1);
        assert_eq!(left.as_millis(), 8);
    }

    #[test]
    fn a_long_stall_is_not_made_up_for() {
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.time_left(start, 1);
        let stalled = start + 500 * MILLISECOND;
        assert_eq!(pace.time_left(stalled, 1), Duration::ZERO);
        assert_eq!(pace.time_left(stalled, 1).as_millis(), 16);
    }

    #[test]
    fn no_interval_means_no_wait() {
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.time_left(start, 0);
        assert_eq!(pace.time_left(start + MILLISECOND, 0), Duration::ZERO);
    }
}
