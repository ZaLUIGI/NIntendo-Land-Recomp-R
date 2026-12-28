//! A keyboard, a mouse and a gamepad on the PC, read as one GamePad.

use crate::buttons::gamepad::*;
use crate::gamepad::{Controls, GamepadSample};
use crate::motion::Motion;

/// What a key or a pad button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Button(u32),
    /// A push of the left stick, right and up positive.
    Left(i8, i8),
    Right(i8, i8),
}

/// SDL scancodes: the key's place on the keyboard, whatever its layout.
const KEYS: [(u32, Control); 27] = [
    (26, Control::Left(0, 1)),  // W
    (4, Control::Left(-1, 0)),  // A
    (22, Control::Left(0, -1)), // S
    (7, Control::Left(1, 0)),   // D
    (82, Control::Right(0, 1)), // arrows
    (80, Control::Right(-1, 0)),
    (81, Control::Right(0, -1)),
    (79, Control::Right(1, 0)),
    (23, Control::Button(UP)),      // T
    (9, Control::Button(LEFT)),     // F
    (10, Control::Button(DOWN)),    // G
    (11, Control::Button(RIGHT)),   // H
    (44, Control::Button(A)),       // space
    (225, Control::Button(B)),      // left shift
    (8, Control::Button(X)),        // E
    (20, Control::Button(Y)),       // Q
    (30, Control::Button(L)),       // 1
    (31, Control::Button(ZL)),      // 2
    (32, Control::Button(ZR)),      // 3
    (33, Control::Button(R)),       // 4
    (25, Control::Button(STICK_L)), // V
    (16, Control::Button(STICK_R)), // M
    (40, Control::Button(PLUS)),    // return
    (42, Control::Button(MINUS)),   // backspace
    (41, Control::Button(HOME)),    // escape
    (88, Control::Button(PLUS)),    // keypad enter
    (43, Control::Button(MINUS)),   // tab
];

/// R turns the GamePad onto its side and back.
const TURN_SIDEWAYS: u32 = 21;

/// SDL gamepad buttons, placed as the GamePad places its own.
const PAD_BUTTONS: [(u8, u32); 15] = [
    (0, B), // south
    (1, A), // east
    (2, Y), // west
    (3, X), // north
    (4, MINUS),
    (5, HOME),
    (6, PLUS),
    (7, STICK_L),
    (8, STICK_R),
    (9, L),
    (10, R),
    (11, UP),
    (12, DOWN),
    (13, LEFT),
    (14, RIGHT),
];

const LEFT_TRIGGER: usize = 4;
const RIGHT_TRIGGER: usize = 5;
const TRIGGER_PRESSED: i16 = 0x4000;
const DEAD_ZONE: f32 = 0.15;
/// How far a stick is pushed before it also counts as a direction.
const DIRECTION: f32 = 0.5;
/// The touch panel's range in both directions.
const PANEL: f32 = 4096.0;

/// Things held down, and those pressed that no read has seen yet: a press and
/// its release can both arrive between two reads.
#[derive(Default)]
struct Held {
    down: Vec<u32>,
    unread: Vec<u32>,
}

impl Held {
    fn set(&mut self, code: u32, down: bool) {
        let held = self.down.contains(&code);
        if down && !held {
            self.down.push(code);
            self.unread.push(code);
        } else if !down {
            self.down.retain(|other| *other != code);
        }
    }

    fn read(&mut self) -> Vec<u32> {
        let mut codes = std::mem::take(&mut self.unread);
        codes.extend(&self.down);
        codes
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputSettings {
    pub swap_a_b: bool,
    pub pointer_speed: u32,
    pub pointer_invert_y: bool,
    pub turn_to_point: bool,
    pub touchpad_pointer: bool,
    pub shake: bool,
    pub tilt_to_steer: bool,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            swap_a_b: false,
            pointer_speed: 100,
            pointer_invert_y: false,
            turn_to_point: true,
            touchpad_pointer: true,
            shake: true,
            tilt_to_steer: true,
        }
    }
}

#[derive(Default)]
pub struct HostInput {
    keys: Held,
    pad: Held,
    axes: [i16; 6],
    /// Where the mouse holds the screen, as fractions of the picture from its
    /// top left corner.
    touch: Option<(f32, f32)>,
    unread_touch: Option<(f32, f32)>,
    settings: InputSettings,
    pub motion: Motion,
}

impl HostInput {
    pub fn apply_settings(&mut self, settings: InputSettings) {
        self.settings = settings;
        self.motion.configure(
            settings.turn_to_point,
            settings.pointer_speed,
            settings.pointer_invert_y,
            settings.shake,
            settings.tilt_to_steer,
        );
        if !settings.touchpad_pointer {
            self.touch = None;
            self.unread_touch = None;
        }
    }
    pub fn key(&mut self, scancode: u32, down: bool) {
        // A key held down repeats.
        if scancode == TURN_SIDEWAYS && down && !self.keys.down.contains(&scancode) {
            self.motion.turn_sideways();
        }
        self.keys.set(scancode, down);
    }

    pub fn pad_button(&mut self, button: u8, down: bool) {
        self.pad.set(button.into(), down);
    }

    pub fn pad_axis(&mut self, axis: u8, value: i16) {
        if let Some(slot) = self.axes.get_mut(usize::from(axis)) {
            *slot = value;
        }
    }

    pub fn pad_removed(&mut self) {
        self.pad = Held::default();
        self.axes = Default::default();
        self.motion.pad_removed();
    }

    /// A press outside the picture touches nothing.
    pub fn touch_down(&mut self, x: f32, y: f32) {
        if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
            self.touch = Some((x, y));
            self.unread_touch = self.touch;
        }
    }

    /// A drag that leaves the picture stays on its edge.
    pub fn touch_move(&mut self, x: f32, y: f32) {
        if self.touch.is_some() {
            self.touch = Some((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        }
    }

    pub fn touch_up(&mut self) {
        self.touch = None;
    }

    /// Nothing stays held when the keyboard goes elsewhere.
    pub fn release_all(&mut self) {
        self.keys.down.clear();
        self.touch = None;
        self.motion.drag_end();
    }

    /// The GamePad as the next read finds it.
    pub fn sample(&mut self) -> GamepadSample {
        let mut held = 0;
        let mut left = (0.0, 0.0);
        let mut right = (0.0, 0.0);
        for code in self.keys.read() {
            match KEYS.iter().find(|(key, _)| *key == code).map(|key| key.1) {
                Some(Control::Button(bit)) => held |= bit,
                Some(Control::Left(x, y)) => push(&mut left, x, y),
                Some(Control::Right(x, y)) => push(&mut right, x, y),
                None => {}
            }
        }
        for code in self.pad.read() {
            let button = PAD_BUTTONS.iter().find(|(b, _)| u32::from(*b) == code);
            held |= button.map_or(0, |b| b.1);
        }
        if self.axes[LEFT_TRIGGER] > TRIGGER_PRESSED {
            held |= ZL;
        }
        if self.axes[RIGHT_TRIGGER] > TRIGGER_PRESSED {
            held |= ZR;
        }
        let left = stick(left, (self.axes[0], self.axes[1]));
        let right = stick(right, (self.axes[2], self.axes[3]));
        held |= directions(left, [STICK_LEFT, STICK_RIGHT, STICK_UP, STICK_DOWN]);
        held |= directions(
            right,
            [R_STICK_LEFT, R_STICK_RIGHT, R_STICK_UP, R_STICK_DOWN],
        );
        if self.settings.swap_a_b {
            let a = held & A != 0;
            let b = held & B != 0;
            held &= !(A | B);
            if a {
                held |= B;
            }
            if b {
                held |= A;
            }
        }
        let touch = if self.settings.touchpad_pointer {
            self.touch.or(self.unread_touch.take())
        } else {
            self.unread_touch = None;
            None
        };
        self.unread_touch = None;
        GamepadSample::new(&Controls {
            held,
            left_stick: left,
            right_stick: right,
            touch: touch.map(panel_point),
            motion: self.motion.read(),
        })
    }
}

fn push(stick: &mut (f32, f32), x: i8, y: i8) {
    stick.0 += f32::from(x);
    stick.1 += f32::from(y);
}

/// The keys' push if there is one, otherwise the pad's stick, never longer
/// than a full push.
fn stick(keys: (f32, f32), pad: (i16, i16)) -> (f32, f32) {
    let (mut x, mut y) = keys;
    if keys == (0.0, 0.0) {
        x = f32::from(pad.0) / f32::from(i16::MAX);
        // SDL counts down as positive.
        y = -f32::from(pad.1) / f32::from(i16::MAX);
        if x.hypot(y) < DEAD_ZONE {
            return (0.0, 0.0);
        }
    }
    let length = x.hypot(y).max(1.0);
    (x / length, y / length)
}

fn directions((x, y): (f32, f32), [left, right, up, down]: [u32; 4]) -> u32 {
    let mut held = 0;
    for (pushed, bit) in [(-x, left), (x, right), (y, up), (-y, down)] {
        if pushed >= DIRECTION {
            held |= bit;
        }
    }
    held
}

/// The touch panel counts upwards from its bottom edge.
fn panel_point((x, y): (f32, f32)) -> (u16, u16) {
    let raw = |fraction: f32| (fraction * PANEL).min(PANEL - 1.0) as u16;
    (raw(x), raw(1.0 - y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 26;
    const D: u32 = 7;
    const SPACE: u32 = 44;

    #[test]
    fn keys_hold_buttons_until_they_come_up() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.key(SPACE, true);
        assert_eq!(input.sample().held(), A);
        assert_eq!(input.sample().held(), A);
        input.key(SPACE, false);
        assert_eq!(input.sample().held(), 0);
    }

    #[test]
    fn a_tap_between_two_reads_is_seen_once() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.key(SPACE, false);
        input.touch_down(0.5, 0.5);
        input.touch_up();
        let sample = input.sample();
        assert_eq!((sample.held(), sample.touch()), (A, Some((2048, 2048))));
        let sample = input.sample();
        assert_eq!((sample.held(), sample.touch()), (0, None));
    }

    #[test]
    fn keys_push_the_sticks_no_further_than_a_full_push() {
        let mut input = HostInput::default();
        input.key(W, true);
        input.key(D, true);
        let sample = input.sample();
        let (x, y) = sample.left_stick();
        assert!((x.hypot(y) - 1.0).abs() < 1e-6 && x > 0.0 && y > 0.0);
        assert_eq!(sample.held(), STICK_UP | STICK_RIGHT);
        assert_eq!(sample.right_stick(), (0.0, 0.0));
    }

    #[test]
    fn pad_buttons_follow_their_places() {
        for (button, bit) in [(0, B), (1, A), (2, Y), (3, X), (6, PLUS), (11, UP)] {
            let mut input = HostInput::default();
            input.pad_button(button, true);
            assert_eq!(input.sample().held(), bit, "button {button}");
        }
    }

    #[test]
    fn pad_sticks_and_triggers() {
        let mut input = HostInput::default();
        input.pad_axis(1, i16::MIN);
        input.pad_axis(2, 2000);
        input.pad_axis(5, i16::MAX);
        let sample = input.sample();
        assert_eq!(sample.left_stick(), (0.0, 1.0));
        assert_eq!(sample.right_stick(), (0.0, 0.0));
        assert_eq!(sample.held(), STICK_UP | ZR);
        input.pad_removed();
        assert_eq!(input.sample().held(), 0);
    }

    #[test]
    fn a_touch_is_pressed_dragged_and_released() {
        let mut input = HostInput::default();
        input.touch_down(1.5, 0.5);
        assert_eq!(input.sample().touch(), None);
        input.touch_move(0.5, 0.5);
        assert_eq!(input.sample().touch(), None);
        input.touch_down(0.0, 0.0);
        assert_eq!(input.sample().touch(), Some((0, 4095)));
        input.touch_move(2.0, 1.0);
        assert_eq!(input.sample().touch(), Some((4095, 0)));
        input.touch_up();
        assert_eq!(input.sample().touch(), None);
    }

    #[test]
    fn a_touch_off_centre_keeps_its_place() {
        let mut input = HostInput::default();
        input.touch_down(0.25, 0.25);
        assert_eq!(input.sample().touch(), Some((1024, 3072)));
    }

    #[test]
    fn a_key_held_down_turns_the_gamepad_once() {
        let mut input = HostInput::default();
        let flat = input.sample();
        input.key(TURN_SIDEWAYS, true);
        input.key(TURN_SIDEWAYS, true);
        for _ in 0..60 {
            input.sample();
        }
        assert!(input.sample() != flat);
        input.key(TURN_SIDEWAYS, false);
        input.key(TURN_SIDEWAYS, true);
        for _ in 0..200 {
            input.sample();
        }
        assert!(input.motion.read().acceleration[1] < -0.99);
    }

    #[test]
    fn losing_the_keyboard_releases_everything() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.touch_down(0.5, 0.5);
        input.sample();
        input.release_all();
        let sample = input.sample();
        assert_eq!((sample.held(), sample.touch()), (0, None));
    }

    #[test]
    fn control_settings_swap_buttons_and_gate_touch_and_motion() {
        let mut input = HostInput::default();
        input.apply_settings(InputSettings {
            swap_a_b: true,
            pointer_speed: 200,
            pointer_invert_y: true,
            turn_to_point: true,
            touchpad_pointer: false,
            shake: false,
            tilt_to_steer: false,
        });
        input.key(SPACE, true);
        input.touch_down(0.5, 0.5);
        input.motion.drag_start();
        input.motion.drag(10.0, 10.0);
        let sample = input.sample();
        assert_eq!(sample.held(), B);
        assert_eq!(sample.touch(), None);
    }
}
