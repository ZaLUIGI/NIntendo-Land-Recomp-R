//! Sound follows the host's clock, so the frame rate does not change its pace.

use std::time::{Duration, Instant};

const SOUND_FRAME: Duration = Duration::from_millis(3);
// A longer stall than this is dropped, not caught up with.
const MOST_FRAMES: u32 = 16;

pub struct SoundClock {
    taken: Instant,
}

impl SoundClock {
    pub fn start() -> Self {
        Self {
            taken: Instant::now(),
        }
    }

    /// The sound frames to make for the time since the last call.
    pub fn frames_due(&mut self) -> u32 {
        let (frames, used) = frames_in(self.taken.elapsed());
        self.taken += used;
        frames
    }
}

/// The frames to make and the time they use up, which is all the whole frames
/// even when fewer are made.
fn frames_in(elapsed: Duration) -> (u32, Duration) {
    let whole = elapsed.as_nanos() / SOUND_FRAME.as_nanos();
    let whole = u32::try_from(whole).unwrap_or(u32::MAX);
    (whole.min(MOST_FRAMES), SOUND_FRAME * whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(micros: u64) -> (u32, u128) {
        let (frames, used) = frames_in(Duration::from_micros(micros));
        (frames, used.as_micros())
    }

    #[test]
    fn only_whole_frames_are_due() {
        assert_eq!(after(0), (0, 0));
        assert_eq!(after(2_999), (0, 0));
        assert_eq!(after(3_000), (1, 3_000));
        assert_eq!(after(10_000), (3, 9_000));
    }

    #[test]
    fn a_long_stall_is_dropped() {
        assert_eq!(after(48_000), (16, 48_000));
        assert_eq!(after(1_000_000), (16, 999_000));
    }
}
