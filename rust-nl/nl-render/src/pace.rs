//! Tells when the game falls behind, so that its own frames go first.

use std::time::{Duration, Instant};

/// How many extra pictures between two game frames to allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extras {
    All,
    One,
    Off,
}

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
/// How long one extra picture per frame must stay well before allowing all.
const STABLE_ONE: Duration = Duration::from_secs(1);
/// Above this per-picture cost, more than one extra picture risks late frames.
const ONE_COST: Duration = Duration::from_millis(4);
/// Above this combined per-frame cost, even one extra picture risks late frames.
const OFF_COST: Duration = Duration::from_millis(7);
/// Consecutive expensive frames before stepping down.
const COST_STRIKES: u32 = 3;
/// Consecutive noticeably lighter frames before retrying after leaving a heavy scene.
const LIGHT_FRAMES: u32 = 10;

pub struct Pace {
    last: Option<Instant>,
    speed: f32,
    level: Extras,
    retry_at: Option<Instant>,
    retry_wait: Duration,
    well_since: Option<Instant>,
    heavy_work: Option<usize>,
    cost_strikes: u32,
    /// The last extra picture took too long for more than one a frame.
    dear: bool,
    light_frames: u32,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            last: None,
            speed: 1.0,
            level: Extras::All,
            retry_at: None,
            retry_wait: RETRY_WAIT,
            well_since: None,
            heavy_work: None,
            cost_strikes: 0,
            dear: false,
            light_frames: 0,
        }
    }

    /// Takes a frame in that should follow the last one after `length`, and
    /// returns how many extra pictures to allow for it.
    pub fn extras(&mut self, now: Instant, length: Duration, work: usize) -> Extras {
        let took = self.last.replace(now).map(|last| now - last);
        if let Some(took) = took.filter(|took| !took.is_zero() && *took < length * PAUSE) {
            let speed = (length.as_secs_f32() / took.as_secs_f32()).min(1.0);
            self.speed += (speed - self.speed) * WEIGHT;
        }
        match self.level {
            Extras::All | Extras::One if self.speed < SLOW => self.step_down(now, work),
            Extras::One => {
                let stable = self
                    .well_since
                    .is_some_and(|since| now.saturating_duration_since(since) >= STABLE_ONE);
                if self.speed >= WELL && stable && !self.dear {
                    self.level = Extras::All;
                    self.cost_strikes = 0;
                    self.well_since = Some(now);
                } else if self.speed < WELL {
                    self.well_since = None;
                } else if self.well_since.is_none() {
                    self.well_since = Some(now);
                }
            }
            Extras::Off => {
                let lighter = self.heavy_work.is_some_and(|heavy| {
                    work > 0 && work.saturating_mul(5) < heavy.saturating_mul(4)
                });
                self.light_frames = if lighter { self.light_frames + 1 } else { 0 };
                let scene_cleared = self.light_frames >= LIGHT_FRAMES;
                let retry_due = self.speed >= WELL && self.retry_at.is_none_or(|at| now >= at);
                if scene_cleared {
                    self.level = Extras::One;
                    self.retry_at = None;
                    self.retry_wait = RETRY_WAIT;
                    self.heavy_work = None;
                    self.dear = false;
                    self.cost_strikes = 0;
                    self.light_frames = 0;
                    self.well_since = Some(now);
                } else if retry_due {
                    self.level = Extras::One;
                    self.retry_at = None;
                    self.cost_strikes = 0;
                    self.light_frames = 0;
                    self.well_since = Some(now);
                }
            }
            Extras::All => {}
        }
        self.level
    }

    /// Reports the display cost of extra work for the current frame.
    pub fn note_cost(&mut self, now: Instant, work: usize, extra: Duration, finish: Duration) {
        self.dear = extra > ONE_COST;
        let too_high = match self.level {
            Extras::All => self.dear,
            Extras::One => extra + finish > OFF_COST,
            Extras::Off => return,
        };
        if too_high {
            self.cost_strikes += 1;
            if self.cost_strikes >= COST_STRIKES {
                self.step_down(now, work);
            }
        } else {
            self.cost_strikes = 0;
        }
    }

    fn step_down(&mut self, now: Instant, work: usize) {
        self.cost_strikes = 0;
        self.light_frames = 0;
        match self.level {
            Extras::All => {
                self.level = Extras::One;
            }
            Extras::One => {
                self.level = Extras::Off;
                let quick_relapse = self
                    .well_since
                    .is_some_and(|since| now.saturating_duration_since(since) < STABLE);
                self.retry_wait = if quick_relapse {
                    (self.retry_wait * 2).min(MAX_RETRY_WAIT)
                } else {
                    RETRY_WAIT
                };
                self.retry_at = Some(now + self.retry_wait);
                self.heavy_work = (work > 0).then_some(work);
                self.well_since = None;
            }
            Extras::Off => {}
        }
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
            pace.extras(*now, REFRESH, 0);
        }
        pace.level == Extras::Off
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
            assert_eq!(pace.extras(now, REFRESH, 0), Extras::All);
        }
    }

    fn after_secs(pace: &mut Pace, now: &mut Instant, rate: u32, secs: u32) -> bool {
        for _ in 0..rate * secs {
            *now += Duration::from_secs(1) / rate;
            pace.extras(*now, REFRESH, 0);
        }
        pace.level == Extras::Off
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

    #[test]
    fn steps_down_to_one_before_turning_off_on_high_cost() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        for _ in 0..3 {
            now += REFRESH;
            assert_eq!(pace.extras(now, REFRESH, 1200), Extras::All);
            pace.note_cost(
                now,
                1200,
                Duration::from_millis(6),
                Duration::from_millis(3),
            );
        }
        now += REFRESH;
        assert_eq!(pace.extras(now, REFRESH, 1200), Extras::One);
        for _ in 0..3 {
            now += REFRESH;
            pace.note_cost(
                now,
                1200,
                Duration::from_millis(6),
                Duration::from_millis(3),
            );
        }
        now += REFRESH;
        assert_eq!(pace.extras(now, REFRESH, 1200), Extras::Off);
    }

    #[test]
    fn recovers_quickly_when_scene_gets_lighter() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        for _ in 0..6 {
            now += REFRESH;
            pace.extras(now, REFRESH, 1200);
            pace.note_cost(
                now,
                1200,
                Duration::from_millis(6),
                Duration::from_millis(3),
            );
        }
        assert_eq!(pace.extras(now + REFRESH, REFRESH, 1200), Extras::Off);
        for _ in 0..LIGHT_FRAMES {
            now += REFRESH;
            pace.extras(now, REFRESH, 600);
        }
        assert_eq!(pace.extras(now + REFRESH, REFRESH, 600), Extras::One);
        for _ in 0..70 {
            now += REFRESH;
            pace.extras(now, REFRESH, 600);
        }
        assert_eq!(pace.extras(now + REFRESH, REFRESH, 600), Extras::All);
    }

    #[test]
    fn pictures_that_stay_dear_come_one_at_a_time() {
        let (mut pace, mut now) = (Pace::new(), Instant::now());
        let finish = Duration::from_millis(1);
        for _ in 0..200 {
            now += REFRESH;
            pace.extras(now, REFRESH, 800);
            pace.note_cost(now, 800, Duration::from_millis(5), finish);
        }
        assert_eq!(pace.extras(now + REFRESH, REFRESH, 800), Extras::One);
        for _ in 0..70 {
            now += REFRESH;
            pace.extras(now, REFRESH, 800);
            pace.note_cost(now, 800, Duration::from_millis(2), finish);
        }
        assert_eq!(pace.extras(now + REFRESH, REFRESH, 800), Extras::All);
    }
}
