//! A keyboard, a mouse and a gamepad on the PC, read as one GamePad or one Wii
//! Remote.

use crate::bindings::{Action, Bindings};
use crate::buttons::gamepad::*;
use crate::gamepad::{Controls, GamepadSample};
use crate::motion::Motion;
use crate::names::{Device, Input};
use crate::remote::{Hold, RemoteSample, remote_holding, turned_sideways};

/// How far a trigger or a stick is pushed before it counts as a button.
const PRESSED: f32 = 0.5;
const REMOTE_READS_PER_SECOND: f32 = 200.0;
/// How far a stick moves the pointer in one read, across a TV 2 wide.
const POINTER_STEP: f32 = 1.8 / REMOTE_READS_PER_SECOND;
const DEAD_ZONE: f32 = 0.15;
/// The touch panel's range in both directions.
const PANEL: f32 = 4096.0;

/// Things held down, and those pressed that no read has seen yet: a press and
/// its release can both arrive between two reads.
#[derive(Default)]
struct Held {
    down: Vec<Input>,
    unread: Vec<Input>,
}

impl Held {
    /// Returns whether this is a new press, since a key held down repeats.
    fn set(&mut self, input: Input, down: bool) -> bool {
        let is_new = down && !self.down.contains(&input);
        if is_new {
            self.down.push(input);
            self.unread.push(input);
        } else if !down {
            self.down.retain(|other| *other != input);
        }
        is_new
    }

    fn read(&mut self) -> Vec<Input> {
        let mut inputs = std::mem::take(&mut self.unread);
        inputs.extend(&self.down);
        inputs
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
    pub stick_deadzone_percent: u32,
    pub trigger_threshold_percent: u32,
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
            stick_deadzone_percent: 15,
            trigger_threshold_percent: 50,
        }
    }
}

/// What the game has the GamePad's player do with the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Still,
    /// Looks around through the GamePad, whose ZR button shoots.
    Around,
    /// The same with a bow in hand, which the right stick draws.
    AlongBow,
}

/// What a player holds of the controls their inputs are assigned to.
#[derive(Default)]
struct Pushed {
    buttons: u32,
    left: (f32, f32),
    left_keys: (f32, f32),
    /// A controller's push of the right stick and that of keys.
    right: (f32, f32),
    right_keys: (f32, f32),
    point: (f32, f32),
    point_keys: (f32, f32),
    /// How far the trigger is pulled, from 0 to 1.
    shoot: f32,
    shoot_key: bool,
    climb: f32,
}

pub struct HostInput {
    keys: Held,
    pad: Held,
    axes: [i16; 6],
    /// Where the mouse holds the screen, as fractions of the picture from its
    /// top left corner.
    touch: Option<(f32, f32)>,
    unread_touch: Option<(f32, f32)>,
    settings: InputSettings,
    bindings: Bindings,
    /// Where a remote points, from -1 to 1 across the TV and down it.
    pointer: (f32, f32),
    pub motion: Motion,
}

impl Default for HostInput {
    fn default() -> Self {
        Self::new(Bindings::gamepad(), Motion::default())
    }
}

impl HostInput {
    pub fn remote() -> Self {
        Self::new(Bindings::remote(), Motion::read_at(REMOTE_READS_PER_SECOND))
    }

    fn new(bindings: Bindings, motion: Motion) -> Self {
        Self {
            keys: Held::default(),
            pad: Held::default(),
            axes: Default::default(),
            touch: None,
            unread_touch: None,
            settings: InputSettings::default(),
            bindings,
            pointer: (0.0, 0.0),
            motion,
        }
    }

    pub fn apply_settings(&mut self, settings: InputSettings, bindings: Bindings) {
        self.settings = settings;
        self.bindings = bindings;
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

    /// A key or a mouse button.
    pub fn key(&mut self, input: Input, down: bool) {
        let is_new = self.keys.set(input, down);
        self.act(input, down, is_new);
    }

    pub fn pad_button(&mut self, button: u8, down: bool) {
        let input = Input::Pad(button);
        let is_new = self.pad.set(input, down);
        self.act(input, down, is_new);
    }

    fn act(&mut self, input: Input, down: bool, is_new: bool) {
        if is_new && self.does(input, Action::TurnSideways) {
            self.motion.turn_sideways();
        }
        if self.does(input, Action::Tilt) {
            if is_new {
                self.motion.drag_start();
            } else if !down {
                self.motion.drag_end();
            }
        }
    }

    pub fn does(&self, input: Input, action: Action) -> bool {
        self.bindings.does(input, action)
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

    /// What the next read finds held, through the player's own bindings.
    fn read_pushed(&mut self) -> Pushed {
        let mut down = self.keys.read();
        down.extend(self.pad.read());
        let mut pushed = Pushed::default();
        for (action, input) in self.bindings.pairs() {
            let is_axis = matches!(input, Input::Axis(..));
            let strength = match input {
                Input::Axis(axis, positive) => self.axis(axis, positive),
                _ => f32::from(u8::from(down.contains(&input))),
            };
            let pressed = if is_axis {
                passes_threshold(strength, self.settings.trigger_threshold_percent)
            } else {
                strength > PRESSED
            };
            match action {
                Action::Button(bit) if pressed => pushed.buttons |= bit,
                Action::Left(x, y) if input.device() == Device::Controller => {
                    push(&mut pushed.left, x, y, strength);
                }
                Action::Left(x, y) => push(&mut pushed.left_keys, x, y, strength),
                Action::Right(x, y) if input.device() == Device::Controller => {
                    push(&mut pushed.right, x, y, strength);
                }
                Action::Right(x, y) => push(&mut pushed.right_keys, x, y, strength),
                Action::Point(x, y) if input.device() == Device::Controller => {
                    push(&mut pushed.point, x, y, strength);
                }
                Action::Point(x, y) => push(&mut pushed.point_keys, x, y, strength),
                Action::Climb(up) if !is_axis || strength > DEAD_ZONE => {
                    pushed.climb += f32::from(up) * strength;
                }
                Action::Shoot if is_axis => pushed.shoot = pushed.shoot.max(strength),
                Action::Shoot if pressed => pushed.shoot_key = true,
                _ => {}
            }
        }
        pushed
    }

    fn axis(&self, axis: u8, positive: bool) -> f32 {
        let value = self.axes.get(usize::from(axis)).copied().unwrap_or(0);
        let value = f32::from(value) / f32::from(i16::MAX);
        (if positive { value } else { -value }).clamp(0.0, 1.0)
    }

    /// The Wii Remote as the next read finds it. Held sideways it points at
    /// the player's hand, not at the TV.
    pub fn remote_sample(&mut self, hold: Hold) -> RemoteSample {
        let pushed = self.read_pushed();
        if hold == Hold::Sideways {
            return remote_holding(turned_sideways(pushed.buttons), 0, None);
        }
        let deadzone = self.settings.stick_deadzone_percent;
        let (x, y) = combine_stick(pushed.point, pushed.point_keys, deadzone);
        self.point_at(
            self.pointer.0 + x * POINTER_STEP,
            self.pointer.1 - y * POINTER_STEP,
        );
        self.motion.aim(self.pointer, (x, y));
        let sample =
            remote_holding(pushed.buttons, 0, Some(self.pointer)).moved(&self.motion.read());
        match hold {
            Hold::WithNunchuk => {
                sample.with_nunchuk(combine_stick(pushed.left, pushed.left_keys, deadzone))
            }
            _ => sample,
        }
    }

    pub fn point_at(&mut self, x: f32, y: f32) {
        self.pointer = (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0));
    }

    /// The GamePad as the next read finds it.
    pub fn sample(&mut self, view: View) -> GamepadSample {
        let pushed = self.read_pushed();
        let deadzone = self.settings.stick_deadzone_percent;
        self.motion.look_through(view != View::Still);
        let left = combine_stick(pushed.left, pushed.left_keys, deadzone);
        let right = match view {
            View::Still => combine_stick(pushed.right, pushed.right_keys, deadzone),
            View::Around => self.fly(&pushed),
            View::AlongBow => self.aim_bow(&pushed),
        };
        let mut held = pushed.buttons;
        if view == View::Around
            && (pushed.shoot_key
                || passes_threshold(pushed.shoot, self.settings.trigger_threshold_percent))
        {
            held |= ZR;
        }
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

    /// The right stick as a game feels it that steers with it. Without sensors
    /// in the controller the stick looks around instead.
    fn fly(&mut self, pushed: &Pushed) -> (f32, f32) {
        let deadzone = self.settings.stick_deadzone_percent;
        let steering = sum(pushed.right_keys, (0.0, pushed.climb));
        if self.motion.has_sensors() {
            return combine_stick(pushed.right, steering, deadzone);
        }
        self.motion
            .look_with_stick(apply_deadzone(pushed.right, deadzone));
        clamp_unit(steering)
    }

    /// The right stick as a game feels it that draws a bow with it. Without
    /// sensors in the controller it aims, and the bow has its own control.
    fn aim_bow(&mut self, pushed: &Pushed) -> (f32, f32) {
        let right = combine_stick(
            pushed.right,
            pushed.right_keys,
            self.settings.stick_deadzone_percent,
        );
        let aims = !self.motion.has_sensors();
        if aims {
            self.motion.look_with_stick(right);
        }
        let pull = if pushed.shoot_key { 1.0 } else { pushed.shoot };
        if aims || pushed.shoot_key || pushed.shoot > DEAD_ZONE {
            (0.0, 0.0 - pull)
        } else {
            right
        }
    }
}

fn sum(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 + b.0, a.1 + b.1)
}

fn push(stick: &mut (f32, f32), x: i8, y: i8, strength: f32) {
    stick.0 += f32::from(x) * strength;
    stick.1 += f32::from(y) * strength;
}

/// Applies a round deadzone in percent and stretches the rest to full tilt.
pub fn apply_deadzone((x, y): (f32, f32), deadzone_percent: u32) -> (f32, f32) {
    let length = x.hypot(y);
    let deadzone = deadzone_percent.min(100) as f32 / 100.0;
    if length <= deadzone || deadzone >= 1.0 {
        return (0.0, 0.0);
    }
    let scaled = ((length - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
    (x / length * scaled, y / length * scaled)
}

/// Compares a normalized trigger pull against a percentage threshold.
pub fn passes_threshold(strength: f32, threshold_percent: u32) -> bool {
    let threshold = threshold_percent.min(100) as f32 / 100.0;
    if threshold >= 1.0 {
        strength >= 1.0
    } else {
        strength > threshold
    }
}

fn clamp_unit((x, y): (f32, f32)) -> (f32, f32) {
    let length = x.hypot(y);
    if length == 0.0 {
        (0.0, 0.0)
    } else {
        (x / length.max(1.0), y / length.max(1.0))
    }
}

fn combine_stick(pad: (f32, f32), keys: (f32, f32), deadzone_percent: u32) -> (f32, f32) {
    clamp_unit(sum(apply_deadzone(pad, deadzone_percent), keys))
}

fn directions((x, y): (f32, f32), [left, right, up, down]: [u32; 4]) -> u32 {
    let mut held = 0;
    for (pushed, bit) in [(-x, left), (x, right), (y, up), (-y, down)] {
        if pushed >= PRESSED {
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

    const W: Input = Input::Key(26);
    const D: Input = Input::Key(7);
    const SPACE: Input = Input::Key(44);
    const TURN: Input = Input::Key(21);

    #[test]
    fn keys_hold_buttons_until_they_come_up() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.key(SPACE, true);
        assert_eq!(input.sample(View::Still).held(), A);
        assert_eq!(input.sample(View::Still).held(), A);
        input.key(SPACE, false);
        assert_eq!(input.sample(View::Still).held(), 0);
    }

    #[test]
    fn a_tap_between_two_reads_is_seen_once() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.key(SPACE, false);
        input.touch_down(0.5, 0.5);
        input.touch_up();
        let sample = input.sample(View::Still);
        assert_eq!((sample.held(), sample.touch()), (A, Some((2048, 2048))));
        let sample = input.sample(View::Still);
        assert_eq!((sample.held(), sample.touch()), (0, None));
    }

    #[test]
    fn keys_push_the_sticks_no_further_than_a_full_push() {
        let mut input = HostInput::default();
        input.key(W, true);
        input.key(D, true);
        let sample = input.sample(View::Still);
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
            assert_eq!(input.sample(View::Still).held(), bit, "button {button}");
        }
    }

    #[test]
    fn pad_sticks_and_triggers() {
        let mut input = HostInput::default();
        input.pad_axis(1, i16::MIN);
        input.pad_axis(2, 2000);
        input.pad_axis(5, i16::MAX);
        let sample = input.sample(View::Still);
        assert_eq!(sample.left_stick(), (0.0, 1.0));
        assert_eq!(sample.right_stick(), (0.0, 0.0));
        assert_eq!(sample.held(), STICK_UP | ZR);
        input.pad_removed();
        assert_eq!(input.sample(View::Still).held(), 0);
    }

    #[test]
    fn a_touch_is_pressed_dragged_and_released() {
        let mut input = HostInput::default();
        input.touch_down(1.5, 0.5);
        assert_eq!(input.sample(View::Still).touch(), None);
        input.touch_move(0.5, 0.5);
        assert_eq!(input.sample(View::Still).touch(), None);
        input.touch_down(0.0, 0.0);
        assert_eq!(input.sample(View::Still).touch(), Some((0, 4095)));
        input.touch_move(2.0, 1.0);
        assert_eq!(input.sample(View::Still).touch(), Some((4095, 0)));
        input.touch_up();
        assert_eq!(input.sample(View::Still).touch(), None);
    }

    #[test]
    fn a_touch_off_centre_keeps_its_place() {
        let mut input = HostInput::default();
        input.touch_down(0.25, 0.25);
        assert_eq!(input.sample(View::Still).touch(), Some((1024, 3072)));
    }

    #[test]
    fn a_key_held_down_turns_the_gamepad_once() {
        let mut input = HostInput::default();
        let flat = input.sample(View::Still);
        input.key(TURN, true);
        input.key(TURN, true);
        for _ in 0..60 {
            input.sample(View::Still);
        }
        assert!(input.sample(View::Still) != flat);
        input.key(TURN, false);
        input.key(TURN, true);
        for _ in 0..200 {
            input.sample(View::Still);
        }
        assert!(input.motion.read().acceleration[1] < -0.99);
    }

    #[test]
    fn losing_the_keyboard_releases_everything() {
        let mut input = HostInput::default();
        input.key(SPACE, true);
        input.touch_down(0.5, 0.5);
        input.sample(View::Still);
        input.release_all();
        let sample = input.sample(View::Still);
        assert_eq!((sample.held(), sample.touch()), (0, None));
    }

    #[test]
    fn control_settings_swap_buttons_and_gate_touch_and_motion() {
        let mut input = HostInput::default();
        let settings = InputSettings {
            swap_a_b: true,
            pointer_speed: 200,
            pointer_invert_y: true,
            turn_to_point: true,
            touchpad_pointer: false,
            shake: false,
            tilt_to_steer: false,
            stick_deadzone_percent: 15,
            trigger_threshold_percent: 50,
        };
        input.apply_settings(settings, Bindings::gamepad());
        input.key(SPACE, true);
        input.touch_down(0.5, 0.5);
        input.motion.drag_start();
        input.motion.drag(10.0, 10.0);
        let sample = input.sample(View::Still);
        assert_eq!(sample.held(), B);
        assert_eq!(sample.touch(), None);
    }

    #[test]
    fn a_trigger_draws_the_bow_and_the_right_stick_aims() {
        let mut input = HostInput::default();
        input.pad_axis(3, i16::MIN);
        assert_eq!(input.sample(View::AlongBow).right_stick(), (0.0, 0.0));
        input.pad_axis(5, i16::MAX);
        assert_eq!(input.sample(View::AlongBow).right_stick(), (0.0, -1.0));
        input.pad_axis(5, 0);
        assert_eq!(input.sample(View::AlongBow).right_stick(), (0.0, 0.0));
    }

    #[test]
    fn a_stick_looks_around_while_shoulders_and_keys_climb() {
        const RIGHT_SHOULDER: u8 = 10;
        const UP_ARROW: Input = Input::Key(82);
        let mut input = HostInput::default();
        for _ in 0..60 {
            input.sample(View::Around);
        }
        let level = input.sample(View::Around);
        input.pad_axis(2, i16::MAX);
        let turned = input.sample(View::Around);
        assert_eq!(turned.right_stick(), (0.0, 0.0));
        assert!(turned != level);
        input.pad_button(RIGHT_SHOULDER, true);
        assert_eq!(input.sample(View::Around).right_stick(), (0.0, 1.0));
        input.pad_button(RIGHT_SHOULDER, false);
        input.key(UP_ARROW, true);
        assert_eq!(input.sample(View::Around).right_stick(), (0.0, 1.0));
    }

    #[test]
    fn a_resting_trigger_does_not_climb() {
        let mut bindings = Bindings::gamepad();
        bindings.assign(Device::Controller, "climb", "right trigger");
        let mut input = HostInput::default();
        input.apply_settings(InputSettings::default(), bindings);
        input.pad_axis(5, (0.1 * f32::from(i16::MAX)) as i16);
        assert_eq!(input.sample(View::Around).right_stick(), (0.0, 0.0));
        input.pad_axis(5, i16::MAX);
        assert_eq!(input.sample(View::Around).right_stick(), (0.0, 1.0));
    }

    #[test]
    fn the_mouse_fires_while_looking_around() {
        let mut input = HostInput::default();
        input.key(Input::Mouse(1), true);
        assert_eq!(input.sample(View::Still).held(), 0);
        assert_eq!(input.sample(View::Around).held(), ZR);
    }

    #[test]
    fn a_controller_with_sensors_draws_the_bow_with_either() {
        let mut input = HostInput::default();
        input.motion.pad_acceleration([0.0, 0.0, -9.8]);
        input.pad_axis(3, i16::MAX);
        assert_eq!(input.sample(View::AlongBow).right_stick(), (0.0, -1.0));
        input.pad_axis(3, 0);
        input.pad_axis(5, i16::MAX);
        assert_eq!(input.sample(View::AlongBow).right_stick(), (0.0, -1.0));
    }

    #[test]
    fn a_player_can_assign_any_input() {
        let mut bindings = Bindings::gamepad();
        bindings.assign(Device::KeyboardAndMouse, "zr", "mouse back");
        bindings.assign(Device::KeyboardAndMouse, "left_stick_up", "t");
        bindings.assign(Device::Controller, "a", "left stick up");
        let mut input = HostInput::new(bindings, Motion::default());
        input.key(Input::Mouse(4), true);
        input.key(Input::Key(23), true);
        let sample = input.sample(View::Still);
        assert_eq!(sample.held(), ZR | STICK_UP);
        assert_eq!(sample.left_stick(), (0.0, 1.0));
        input.release_all();
        input.key(W, true);
        assert_eq!(input.sample(View::Still).held(), 0);
        input.pad_axis(1, i16::MIN);
        assert_eq!(input.sample(View::Still).held() & A, A);
    }

    #[test]
    fn deadzone_is_round_and_stretches_to_full_tilt() {
        assert_eq!(apply_deadzone((0.0, 0.0), 0), (0.0, 0.0));
        assert_eq!(apply_deadzone((0.05, 0.0), 0), (0.05, 0.0));
        assert_eq!(apply_deadzone((1.0, 0.0), 0), (1.0, 0.0));

        assert_eq!(apply_deadzone((0.15, 0.0), 15), (0.0, 0.0));
        let mid = apply_deadzone((0.575, 0.0), 15);
        assert!((mid.0 - 0.5).abs() < 1e-6 && mid.1 == 0.0, "{mid:?}");
        assert_eq!(apply_deadzone((1.0, 0.0), 15), (1.0, 0.0));

        // Round deadzone: (0.14, 0.14) has length ~0.198 <= 0.20, while
        // (0.15, 0.15) has length ~0.212 > 0.20.
        assert_eq!(apply_deadzone((0.14, 0.14), 20), (0.0, 0.0));
        let diag = apply_deadzone((0.15, 0.15), 20);
        assert!(diag.0 > 0.0 && diag.1 > 0.0);

        let full_diag = apply_deadzone((1.0, 1.0), 50);
        assert!((full_diag.0.hypot(full_diag.1) - 1.0).abs() < 1e-6);
        assert_eq!(apply_deadzone((1.0, 0.0), 100), (0.0, 0.0));
    }

    #[test]
    fn trigger_threshold_edges_behave_cleanly() {
        assert!(!passes_threshold(0.0, 0));
        assert!(passes_threshold(0.01, 0));
        assert!(!passes_threshold(0.5, 50));
        assert!(passes_threshold(0.51, 50));
        assert!(!passes_threshold(0.99, 100));
        assert!(passes_threshold(1.0, 100));
    }

    #[test]
    fn deadzone_and_threshold_apply_only_to_controllers() {
        let mut input = HostInput::default();
        let settings = InputSettings {
            stick_deadzone_percent: 90,
            trigger_threshold_percent: 80,
            ..InputSettings::default()
        };
        input.apply_settings(settings, Bindings::gamepad());

        // Real controller stick below 90% and trigger below 80% stay quiet.
        input.pad_axis(0, (0.5 * f32::from(i16::MAX)) as i16);
        input.pad_axis(5, (0.7 * f32::from(i16::MAX)) as i16);
        let sample = input.sample(View::Still);
        assert_eq!(sample.left_stick(), (0.0, 0.0));
        assert_eq!(sample.held() & ZR, 0);
        assert_eq!(input.sample(View::Around).held() & ZR, 0);

        // Full controller trigger exceeds 80%.
        input.pad_axis(5, (0.85 * f32::from(i16::MAX)) as i16);
        assert_eq!(input.sample(View::Still).held() & ZR, ZR);
        assert_eq!(input.sample(View::Around).held() & ZR, ZR);
        input.pad_axis(5, 0);

        // Keyboard and mouse ignore both settings.
        input.key(W, true);
        input.key(Input::Mouse(1), true);
        assert_eq!(input.sample(View::Still).left_stick(), (0.0, 1.0));
        assert_eq!(input.sample(View::Around).held() & ZR, ZR);
    }
}
