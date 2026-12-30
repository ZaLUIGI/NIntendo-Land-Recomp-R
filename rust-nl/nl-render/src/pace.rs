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

pub struct Pace {
    last: Option<Instant>,
    speed: f32,
    slow: bool,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            last: None,
            speed: 1.0,
            slow: false,
        }
    }

    /// Takes a frame in that should follow the last one after `length`, and
    /// says whether the game is too slow for more work than its own.
    pub fn is_slow(&mut self, now: Instant, length: Duration) -> bool {
        let took = self.last.replace(now).map(|last| now - last);
        if let Some(took) = took.filter(|took| !took.is_zero() && *took < length * PAUSE) {
            let speed = (length.as_secs_f32() / took.as_secs_f32()).min(1.0);
            self.speed += (speed - self.speed) * WEIGHT;
            self.slow = self.speed < if self.slow { WELL } else { SLOW };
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
}
