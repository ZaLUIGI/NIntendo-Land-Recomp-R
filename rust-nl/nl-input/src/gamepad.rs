//! One reading of the GamePad, kept in the console's own layout so it can go
//! back to the game unchanged.

use crate::motion::MotionReading;

/// Bytes in one sample, as the game's read call fills it.
pub const SAMPLE_SIZE: usize = 0xAC;

const HELD: usize = 0x00;
const LEFT_STICK: usize = 0x0C;
const RIGHT_STICK: usize = 0x14;
/// The first of the three touch readings: raw, then two filtered.
const TOUCH: usize = 0x52;
const TOUCH_X: usize = TOUCH;
const TOUCH_Y: usize = TOUCH + 2;
const TOUCH_DOWN: usize = TOUCH + 4;
const TOUCH_READINGS: usize = 3;
const TOUCH_SIZE: usize = 8;
/// Says which coordinates of a reading cannot be used, one bit each.
const TOUCH_INVALID: u16 = 3;
const ACCELERATION: usize = 0x1C;
const ACCELERATION_SIZE: usize = 0x28;
const ACCELERATION_CHANGE: usize = 0x2C;
/// Gravity along the screen's height and out of it.
const ACCELERATION_UPRIGHT: usize = 0x30;
const TURNING: usize = 0x38;
const TURNED: usize = 0x44;
const DIRECTION: usize = 0x6C;
const DIRECTION_ROW: usize = 0x0C;
const BATTERY: usize = 0xA1;
const BATTERY_FULL: u8 = 0xC0;

/// What a sample is made of. Sticks are right and up positive, up to one, and
/// the touch is in the panel's own units.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub held: u32,
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    pub touch: Option<(u16, u16)>,
    pub motion: MotionReading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GamepadSample(pub [u8; SAMPLE_SIZE]);

impl GamepadSample {
    /// A GamePad with these controls. The pressed and released words
    /// stay empty for the read call to fill.
    pub fn new(controls: &Controls) -> Self {
        let mut sample = Self::default();
        sample.put(HELD, &controls.held.to_be_bytes());
        for (at, (x, y)) in [
            (LEFT_STICK, controls.left_stick),
            (RIGHT_STICK, controls.right_stick),
        ] {
            sample.put_floats(at, &[x, y]);
        }
        for reading in 0..TOUCH_READINGS {
            let at = TOUCH + reading * TOUCH_SIZE;
            let (words, invalid) = match controls.touch {
                Some((x, y)) => ([x, y, 1], 0),
                None => ([0; 3], TOUCH_INVALID),
            };
            for (index, word) in words.into_iter().chain([invalid]).enumerate() {
                sample.put(at + index * 2, &word.to_be_bytes());
            }
        }
        sample.put_motion(&controls.motion);
        sample.0[BATTERY] = BATTERY_FULL;
        sample
    }

    fn put_motion(&mut self, motion: &MotionReading) {
        let [x, y, z] = motion.acceleration;
        self.put_floats(ACCELERATION, &motion.acceleration);
        self.put_floats(ACCELERATION_SIZE, &[x.hypot(y).hypot(z)]);
        self.put_floats(ACCELERATION_CHANGE, &[motion.acceleration_change]);
        self.put_floats(ACCELERATION_UPRIGHT, &[x.hypot(y), -z]);
        self.put_floats(TURNING, &motion.turning);
        self.put_floats(TURNED, &motion.turned);
        for (row, axis) in motion.direction.iter().enumerate() {
            self.put_floats(DIRECTION + row * DIRECTION_ROW, axis);
        }
    }

    fn put_floats(&mut self, at: usize, values: &[f32]) {
        for (index, value) in values.iter().enumerate() {
            self.put(at + index * 4, &value.to_be_bytes());
        }
    }

    pub fn left_stick(&self) -> (f32, f32) {
        self.stick(LEFT_STICK)
    }

    pub fn right_stick(&self) -> (f32, f32) {
        self.stick(RIGHT_STICK)
    }

    fn stick(&self, at: usize) -> (f32, f32) {
        let axis = |at: usize| f32::from_be_bytes(self.0[at..at + 4].try_into().unwrap());
        (axis(at), axis(at + 4))
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// The buttons held down, one bit each.
    pub fn held(&self) -> u32 {
        u32::from_be_bytes(self.0[HELD..HELD + 4].try_into().unwrap())
    }

    /// Where the screen is touched, in the touch panel's own units.
    pub fn touch(&self) -> Option<(u16, u16)> {
        (self.word(TOUCH_DOWN) != 0).then(|| (self.word(TOUCH_X), self.word(TOUCH_Y)))
    }

    fn word(&self, offset: usize) -> u16 {
        u16::from_be_bytes([self.0[offset], self.0[offset + 1]])
    }
}

impl Default for GamepadSample {
    fn default() -> Self {
        Self([0; SAMPLE_SIZE])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_sticks_and_touch_where_the_console_does() {
        let sample = GamepadSample::new(&Controls {
            held: 0x8000,
            left_stick: (1.0, -0.5),
            right_stick: (0.25, 0.0),
            touch: Some((100, 200)),
            ..Controls::default()
        });
        assert_eq!(sample.0[0x0C..0x10], 1.0f32.to_be_bytes());
        assert_eq!(sample.0[0x10..0x14], (-0.5f32).to_be_bytes());
        assert_eq!(sample.0[0x14..0x18], 0.25f32.to_be_bytes());
        for reading in [0x52, 0x5A, 0x62] {
            assert_eq!(sample.0[reading..reading + 8], [0, 100, 0, 200, 0, 1, 0, 0]);
        }
        let untouched = GamepadSample::new(&Controls::default());
        assert_eq!(untouched.touch(), None);
        assert_eq!(untouched.0[0x58..0x5A], [0, 3]);
    }

    #[test]
    fn places_motion_where_the_console_does() {
        let sample = GamepadSample::new(&Controls {
            motion: MotionReading {
                acceleration: [0.0, 0.0, -1.0],
                acceleration_change: 0.5,
                turning: [1.0, 2.0, 3.0],
                turned: [4.0, 5.0, 6.0],
                direction: [[7.0, 8.0, 9.0], [10.0, 11.0, 12.0], [13.0, 14.0, 15.0]],
            },
            ..Controls::default()
        });
        let float = |at: usize| f32::from_be_bytes(sample.0[at..at + 4].try_into().unwrap());
        let motion: Vec<f32> = (0x1C..0x50).step_by(4).map(float).collect();
        assert_eq!(
            motion,
            [
                0.0, 0.0, -1.0, 1.0, 0.5, 0.0, 1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0
            ]
        );
        let direction: Vec<f32> = (0x6C..0x90).step_by(4).map(float).collect();
        assert_eq!(
            direction,
            [7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0]
        );
    }

    #[test]
    fn reads_buttons_and_touch_big_endian() {
        let mut sample = GamepadSample::default();
        sample.0[..4].copy_from_slice(&[0x00, 0x00, 0x80, 0x00]);
        assert_eq!(sample.held(), 0x8000);
        assert_eq!(sample.touch(), None);

        sample.0[0x52..0x58].copy_from_slice(&[0x07, 0xD0, 0x05, 0xDC, 0x00, 0x01]);
        assert_eq!(sample.touch(), Some((2000, 1500)));
    }
}
