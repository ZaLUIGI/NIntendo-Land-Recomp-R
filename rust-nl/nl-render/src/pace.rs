//! Tells when the game falls behind, so that its own frames go first.

use std::time::{Duration, Instant};

/// The game is slow below this share of its full speed.
const SLOW: f32 = 0.75;
/// It is well again above this one. The space between keeps a game near the
/// limit from going back and forth.
const WELL: f32 = 0.83;
/// How much one frame counts.
const WEIGHT: f32 = 1.0 / 30.0;
/// A frame that takes so many times its length is a pause, not a slow game.
const PAUSE: u32 = 6;
/// Wait before trying extra work again after a slowdown.
const RETRY_WAIT: Duration = Duration::from_secs(2);
/// Longest wait between retries while a scene stays heavy.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);
/// How long the game must stay well before the retry wait resets.
const STABLE: Duration = Duration::from_secs(5);

pub struct Pace {
    last: Option<Instant>,
    speed: f32,
    slow: bool,
    retry_at: Option<Instant>,
    retry_wait: Duration,
    well_since: Option<Instant>,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            last: None,
            speed: 1.0,
            slow: false,
            retry_at: None,
            retry_wait: RETRY_WAIT,
            well_since: None,
        }
    }

    /// Takes a frame in that should follow the last one after `length`, and
    /// says whether the game is too slow for more work than its own.
    pub fn is_slow(&mut self, now: Instant, length: Duration) -> bool {
        let took = self.last.replace(now).map(|last| now - last);
        if let Some(took) = took.filter(|took| !took.is_zero() && *took < length * PAUSE) {
            let speed = (length.as_secs_f32() / took.as_secs_f32()).min(1.0);
            self.speed += (speed - self.speed) * WEIGHT;
            if !self.slow && self.speed < SLOW {
                self.slow = true;
                let quick_relapse = self
                    .well_since
                    .is_some_and(|since| now.saturating_duration_since(since) < STABLE);
                self.retry_wait = if quick_relapse {
                    (self.retry_wait * 2).min(MAX_RETRY_WAIT)
                } else {
                    RETRY_WAIT
                };
                self.retry_at = Some(now + self.retry_wait);
                self.well_since = None;
            } else if self.slow && self.speed >= WELL && self.retry_at.is_none_or(|at| now >= at) {
                self.slow = false;
                self.retry_at = None;
                self.well_since = Some(now);
            }
        }
        self.slow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::REFRESH;

    /// Whether the game is slow after three seconds at this rate.
    fn after(pace: &mut Pace, now: &mut Instant, rate: u32) -> bool {
        for _ in 0..rate * 3 {
            *now += Duration::from_secs(1) / rate;
            pace.is_slow(*now, REFRESH);
        }
        pace.slow
    }

    #[test]
    fn a_slow_game_has_to_recover_well() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        assert!(!after(&mut pace, &mut now, 60));
        assert!(!after(&mut pace, &mut now, 47));
        assert!(after(&mut pace, &mut now, 36));
        assert!(after(&mut pace, &mut now, 47));
        assert!(!after(&mut pace, &mut now, 53));
    }

    #[test]
    fn a_pause_is_not_a_slow_game() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        for _ in 0..100 {
            now += Duration::from_secs(1);
            assert!(!pace.is_slow(now, REFRESH));
        }
    }

    fn after_secs(pace: &mut Pace, now: &mut Instant, rate: u32, secs: u32) -> bool {
        for _ in 0..rate * secs {
            *now += Duration::from_secs(1) / rate;
            pace.is_slow(*now, REFRESH);
        }
        pace.slow
    }

    #[test]
    fn repeated_slowdowns_wait_longer_before_retrying() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        assert!(after_secs(&mut pace, &mut now, 36, 1));
        assert!(after_secs(&mut pace, &mut now, 60, 1));
        assert!(!after_secs(&mut pace, &mut now, 60, 2));
        // Relapsing quickly doubles the retry wait to 4 s.
        assert!(after_secs(&mut pace, &mut now, 36, 1));
        assert!(after_secs(&mut pace, &mut now, 60, 3));
        assert!(!after_secs(&mut pace, &mut now, 60, 2));
        // Staying well for STABLE resets the wait back to 2 s.
        assert!(!after_secs(&mut pace, &mut now, 60, 5));
        assert!(after_secs(&mut pace, &mut now, 36, 1));
        assert!(!after_secs(&mut pace, &mut now, 60, 3));
    }
}
