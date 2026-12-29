//! One reading of a Wii Remote as the game's read call fills it, and what a
//! remote held sideways would report for a GamePad.

use crate::buttons::{gamepad, remote};
use crate::gamepad::GamepadSample;
use crate::motion::MotionReading;

/// Bytes in one sample, as the game's read call fills it.
pub const REMOTE_SAMPLE_SIZE: usize = 0xF0;

const HELD: usize = 0x00;
const PRESSED: usize = 0x04;
const RELEASED: usize = 0x08;
const ACCELERATION: usize = 0x0C;
const ACCELERATION_LENGTH: usize = 0x18;
const ACCELERATION_CHANGE: usize = 0x1C;
const POINTER: usize = 0x20;
/// How level the remote is held, as a direction.
const POINTER_LEVEL: usize = 0x34;
const POINTER_DISTANCE: usize = 0x48;
const DEVICE_TYPE: usize = 0x5C;
const ERROR: usize = 0x5D;
const POINTER_VALID: usize = 0x5E;
const DATA_FORMAT: usize = 0x5F;
const NUNCHUK_STICK: usize = 0x60;
const NUNCHUK_ACCELERATION: usize = 0x68;
const NUNCHUK_ACCELERATION_LENGTH: usize = 0x74;
const TURNING: usize = 0xB0;
const TURNED: usize = 0xBC;
const DIRECTION: usize = 0xC8;

/// A plain remote with no extension.
const DEVICE_CORE: u8 = 0;
const NO_ERROR: u8 = 0;
const POINTER_NOT_VISIBLE: u8 = 0;
const POINTER_SEES_BOTH_LIGHTS: u8 = 2;
/// Buttons, acceleration and pointer.
const FORMAT_CORE_ACC_DPD: u8 = 2;
/// The same with a Nunchuk's.
const FORMAT_NUNCHUK_ACC_DPD: u8 = 5;

/// A remote that lies still, face up, feels one g downwards.
const AT_REST: [f32; 3] = [0.0, -1.0, 0.0];

/// The remote button that stands for each GamePad one. The remote is turned
/// a quarter, so the GamePad's up is the remote's right.
const MAPPING: [(u32, u32); 11] = [
    (gamepad::UP | gamepad::STICK_UP, remote::RIGHT),
    (gamepad::DOWN | gamepad::STICK_DOWN, remote::LEFT),
    (gamepad::LEFT | gamepad::STICK_LEFT, remote::UP),
    (gamepad::RIGHT | gamepad::STICK_RIGHT, remote::DOWN),
    (gamepad::A, remote::A),
    (gamepad::B, remote::TWO),
    (gamepad::X, remote::B),
    (gamepad::Y, remote::ONE),
    (gamepad::PLUS, remote::PLUS),
    (gamepad::MINUS, remote::MINUS),
    (gamepad::HOME, remote::HOME),
];

/// How the game wants the player to hold a remote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Upright,
    Sideways,
    /// Upright, with a Nunchuk in the other hand.
    WithNunchuk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteSample(pub [u8; REMOTE_SAMPLE_SIZE]);

impl RemoteSample {
    /// The buttons held down, one bit each.
    pub fn held(&self) -> u32 {
        self.word(HELD)
    }

    /// The buttons that went down since the read before.
    pub fn pressed(&self) -> u32 {
        self.word(PRESSED)
    }

    /// The buttons that came up since the read before.
    pub fn released(&self) -> u32 {
        self.word(RELEASED)
    }

    /// The same reading with a Nunchuk held still, its stick pushed right and
    /// up.
    pub fn with_nunchuk(mut self, (right, up): (f32, f32)) -> Self {
        put_floats(&mut self, NUNCHUK_STICK, &[right, up]);
        put_floats(&mut self, NUNCHUK_ACCELERATION, &AT_REST);
        put_floats(&mut self, NUNCHUK_ACCELERATION_LENGTH, &[1.0]);
        self.0[DATA_FORMAT] = FORMAT_NUNCHUK_ACC_DPD;
        self
    }

    /// The same reading from a remote that is moved about.
    pub fn moved(mut self, motion: &MotionReading) -> Self {
        put_floats(&mut self, ACCELERATION, &motion.acceleration);
        let pull = motion.acceleration.map(|part| part * part);
        put_floats(
            &mut self,
            ACCELERATION_LENGTH,
            &[pull.iter().sum::<f32>().sqrt()],
        );
        put_floats(
            &mut self,
            ACCELERATION_CHANGE,
            &[motion.acceleration_change],
        );
        put_floats(&mut self, TURNING, &motion.turning);
        put_floats(&mut self, TURNED, &motion.turned);
        put_floats(&mut self, DIRECTION, motion.direction.as_flattened());
        self
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from_be_bytes(self.0[offset..offset + 4].try_into().unwrap())
    }
}

impl Default for RemoteSample {
    fn default() -> Self {
        Self([0; REMOTE_SAMPLE_SIZE])
    }
}

/// What a remote held sideways reports for the same intent as `gamepad`.
/// `held_before` is the `held` word of the remote's previous sample.
pub fn remote_from_gamepad(gamepad: &GamepadSample, held_before: u32) -> RemoteSample {
    let pad = gamepad.held();
    let held = MAPPING
        .iter()
        .filter(|(pad_bits, _)| pad & pad_bits != 0)
        .fold(0, |held, (_, remote_bit)| held | remote_bit);
    remote_holding(held, held_before, None)
}

/// The remote's buttons when a player who holds it sideways pushes `held`,
/// whose directions are the player's.
pub fn turned_sideways(held: u32) -> u32 {
    let turned = [
        (remote::UP, remote::RIGHT),
        (remote::DOWN, remote::LEFT),
        (remote::LEFT, remote::UP),
        (remote::RIGHT, remote::DOWN),
    ];
    let directions = turned.iter().fold(0, |all, (bit, _)| all | bit);
    let pushed = turned.iter().filter(|(bit, _)| held & bit != 0);
    pushed.fold(held & !directions, |all, (_, bit)| all | bit)
}

/// `pointer` is where it points, from -1 to 1 across the TV and down it.
pub fn remote_holding(held: u32, held_before: u32, pointer: Option<(f32, f32)>) -> RemoteSample {
    let mut sample = RemoteSample::default();
    put_word(&mut sample, HELD, held);
    put_word(&mut sample, PRESSED, held & !held_before);
    put_word(&mut sample, RELEASED, held_before & !held);
    put_floats(&mut sample, ACCELERATION, &AT_REST);
    put_word(&mut sample, ACCELERATION_LENGTH, 1.0_f32.to_bits());
    sample.0[DEVICE_TYPE] = DEVICE_CORE;
    sample.0[ERROR] = NO_ERROR;
    sample.0[POINTER_VALID] = POINTER_NOT_VISIBLE;
    if let Some((x, y)) = pointer {
        put_word(&mut sample, POINTER, x.to_bits());
        put_word(&mut sample, POINTER + 4, y.to_bits());
        put_word(&mut sample, POINTER_LEVEL, 1.0_f32.to_bits());
        put_word(&mut sample, POINTER_DISTANCE, 1.0_f32.to_bits());
        sample.0[POINTER_VALID] = POINTER_SEES_BOTH_LIGHTS;
    }
    sample.0[DATA_FORMAT] = FORMAT_CORE_ACC_DPD;
    sample
}

fn put_floats(sample: &mut RemoteSample, offset: usize, values: &[f32]) {
    for (index, value) in values.iter().enumerate() {
        put_word(sample, offset + 4 * index, value.to_bits());
    }
}

fn put_word(sample: &mut RemoteSample, offset: usize, value: u32) {
    sample.0[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_remote_tells_how_hard_it_is_pulled() {
        let motion = MotionReading {
            acceleration: [3.0, 0.0, -4.0],
            ..MotionReading::default()
        };
        let sample = remote_holding(0, 0, None).moved(&motion);
        assert_eq!(f32::from_bits(sample.word(ACCELERATION_LENGTH)), 5.0);
    }

    fn pad(held: u32) -> GamepadSample {
        let mut sample = GamepadSample::default();
        sample.0[..4].copy_from_slice(&held.to_be_bytes());
        sample
    }

    fn held_for(pad_held: u32) -> u32 {
        remote_from_gamepad(&pad(pad_held), 0).held()
    }

    #[test]
    fn the_pad_turned_a_quarter_gives_the_remote_directions() {
        assert_eq!(held_for(gamepad::UP), remote::RIGHT);
        assert_eq!(held_for(gamepad::DOWN), remote::LEFT);
        assert_eq!(held_for(gamepad::LEFT), remote::UP);
        assert_eq!(held_for(gamepad::RIGHT), remote::DOWN);
    }

    #[test]
    fn the_left_stick_counts_as_the_d_pad() {
        assert_eq!(held_for(gamepad::STICK_UP), remote::RIGHT);
        assert_eq!(held_for(gamepad::STICK_DOWN), remote::LEFT);
        assert_eq!(held_for(gamepad::STICK_LEFT), remote::UP);
        assert_eq!(held_for(gamepad::STICK_RIGHT), remote::DOWN);
        assert_eq!(held_for(gamepad::UP | gamepad::STICK_UP), remote::RIGHT);
    }

    #[test]
    fn face_and_system_buttons_map_one_to_one() {
        assert_eq!(held_for(gamepad::A), remote::A);
        assert_eq!(held_for(gamepad::B), remote::TWO);
        assert_eq!(held_for(gamepad::X), remote::B);
        assert_eq!(held_for(gamepad::Y), remote::ONE);
        assert_eq!(held_for(gamepad::PLUS), remote::PLUS);
        assert_eq!(held_for(gamepad::MINUS), remote::MINUS);
        assert_eq!(held_for(gamepad::HOME), remote::HOME);
    }

    #[test]
    fn buttons_the_remote_lacks_are_dropped() {
        assert_eq!(held_for(0x0020 | 0x0010 | 0x0080 | 0x0040), 0);
    }

    #[test]
    fn pressed_and_released_follow_the_held_before() {
        let both = remote::A | remote::RIGHT;
        let sample = remote_from_gamepad(&pad(gamepad::A | gamepad::UP), 0);
        assert_eq!(
            (sample.held(), sample.pressed(), sample.released()),
            (both, both, 0)
        );

        let sample = remote_from_gamepad(&pad(gamepad::A | gamepad::UP), both);
        assert_eq!((sample.pressed(), sample.released()), (0, 0));

        let sample = remote_from_gamepad(&pad(gamepad::X | gamepad::UP), both);
        assert_eq!(sample.held(), remote::B | remote::RIGHT);
        assert_eq!(sample.pressed(), remote::B);
        assert_eq!(sample.released(), remote::A);
    }

    #[test]
    fn the_rest_of_the_sample_holds_the_resting_bytes() {
        let sample = remote_from_gamepad(&pad(gamepad::A), 0);
        let mut expected = RemoteSample::default();
        expected.0[..4].copy_from_slice(&remote::A.to_be_bytes());
        expected.0[4..8].copy_from_slice(&remote::A.to_be_bytes());
        expected.0[0x10..0x14].copy_from_slice(&(-1.0_f32).to_be_bytes());
        expected.0[0x18..0x1C].copy_from_slice(&1.0_f32.to_be_bytes());
        expected.0[DATA_FORMAT] = FORMAT_CORE_ACC_DPD;
        assert_eq!(sample, expected);
        assert_eq!(sample.0[DEVICE_TYPE], 0);
    }
}
