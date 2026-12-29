//! Which keys and buttons of the PC work each control of the GamePad and of a
//! Wii Remote. The player can change all of them.

use crate::buttons::{gamepad, remote};
use crate::names::{Device, Input};

/// What an input does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Button(u32),
    /// A push of the left stick or the Nunchuk's, right and up positive.
    Left(i8, i8),
    Right(i8, i8),
    /// Moves the remote's pointer, right and up positive.
    Point(i8, i8),
    /// Touches the GamePad's screen where the mouse is.
    Touch,
    /// Tilts with the mouse while held.
    Tilt,
    TurnSideways,
    /// Fires, or draws a bow that shoots when let go.
    Shoot,
    /// Climbs, or dives when negative, while the right stick looks around.
    Climb(i8),
    /// Lets go of a mouse that looks around, and takes it back.
    FreeMouse,
}

/// A control's name in the settings file, what it does, and the keys and the
/// controller inputs it starts with.
type Control = (&'static str, Action, &'static str, &'static str);

const GAMEPAD: &[Control] = &[
    ("a", Action::Button(gamepad::A), "space", "east"),
    ("b", Action::Button(gamepad::B), "left shift", "south"),
    ("x", Action::Button(gamepad::X), "f", "north"),
    ("y", Action::Button(gamepad::Y), "v", "west"),
    ("l", Action::Button(gamepad::L), "z", "left shoulder"),
    ("r", Action::Button(gamepad::R), "c", "right shoulder"),
    ("zl", Action::Button(gamepad::ZL), "q", "left trigger"),
    ("zr", Action::Button(gamepad::ZR), "e", "right trigger"),
    (
        "plus",
        Action::Button(gamepad::PLUS),
        "enter, keypad enter",
        "start",
    ),
    (
        "minus",
        Action::Button(gamepad::MINUS),
        "tab, backspace",
        "back",
    ),
    ("home", Action::Button(gamepad::HOME), "escape", "guide"),
    ("up", Action::Button(gamepad::UP), "i", "d-pad up"),
    ("down", Action::Button(gamepad::DOWN), "k", "d-pad down"),
    ("left", Action::Button(gamepad::LEFT), "j", "d-pad left"),
    ("right", Action::Button(gamepad::RIGHT), "l", "d-pad right"),
    (
        "left_stick_press",
        Action::Button(gamepad::STICK_L),
        "left ctrl",
        "left stick press",
    ),
    (
        "right_stick_press",
        Action::Button(gamepad::STICK_R),
        "m",
        "right stick press",
    ),
    ("left_stick_up", Action::Left(0, 1), "w", "left stick up"),
    (
        "left_stick_down",
        Action::Left(0, -1),
        "s",
        "left stick down",
    ),
    (
        "left_stick_left",
        Action::Left(-1, 0),
        "a",
        "left stick left",
    ),
    (
        "left_stick_right",
        Action::Left(1, 0),
        "d",
        "left stick right",
    ),
    (
        "right_stick_up",
        Action::Right(0, 1),
        "up arrow",
        "right stick up",
    ),
    (
        "right_stick_down",
        Action::Right(0, -1),
        "down arrow",
        "right stick down",
    ),
    (
        "right_stick_left",
        Action::Right(-1, 0),
        "left arrow",
        "right stick left",
    ),
    (
        "right_stick_right",
        Action::Right(1, 0),
        "right arrow",
        "right stick right",
    ),
    ("touch", Action::Touch, "mouse left", ""),
    ("tilt", Action::Tilt, "mouse right", ""),
    ("turn_sideways", Action::TurnSideways, "r", ""),
    ("shoot", Action::Shoot, "mouse left", "right trigger"),
    ("climb", Action::Climb(1), "", "right shoulder"),
    ("dive", Action::Climb(-1), "", "left shoulder"),
    ("free_mouse", Action::FreeMouse, "left alt", ""),
];

/// The directions are the player's, whichever way the remote is held.
const REMOTE: &[Control] = &[
    ("a", Action::Button(remote::A), "e", "east"),
    ("b", Action::Button(remote::B), "f", "north, right trigger"),
    ("one", Action::Button(remote::ONE), "q", "west"),
    ("two", Action::Button(remote::TWO), "space", "south"),
    (
        "plus",
        Action::Button(remote::PLUS),
        "enter, keypad enter",
        "start",
    ),
    (
        "minus",
        Action::Button(remote::MINUS),
        "tab, backspace",
        "back",
    ),
    ("home", Action::Button(remote::HOME), "escape", "guide"),
    (
        "up",
        Action::Button(remote::UP),
        "w, up arrow",
        "d-pad up, left stick up",
    ),
    (
        "down",
        Action::Button(remote::DOWN),
        "s, down arrow",
        "d-pad down, left stick down",
    ),
    (
        "left",
        Action::Button(remote::LEFT),
        "a, left arrow",
        "d-pad left, left stick left",
    ),
    (
        "right",
        Action::Button(remote::RIGHT),
        "d, right arrow",
        "d-pad right, left stick right",
    ),
    (
        "nunchuk_c",
        Action::Button(remote::NUNCHUK_C),
        "c",
        "left shoulder",
    ),
    (
        "nunchuk_z",
        Action::Button(remote::NUNCHUK_Z),
        "left shift",
        "left trigger",
    ),
    ("nunchuk_up", Action::Left(0, 1), "w", "left stick up"),
    ("nunchuk_down", Action::Left(0, -1), "s", "left stick down"),
    ("nunchuk_left", Action::Left(-1, 0), "a", "left stick left"),
    ("nunchuk_right", Action::Left(1, 0), "d", "left stick right"),
    ("point_up", Action::Point(0, 1), "", "right stick up"),
    ("point_down", Action::Point(0, -1), "", "right stick down"),
    ("point_left", Action::Point(-1, 0), "", "right stick left"),
    ("point_right", Action::Point(1, 0), "", "right stick right"),
    ("touch", Action::Touch, "mouse left", ""),
    ("tilt", Action::Tilt, "mouse right", ""),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    controls: &'static [Control],
    /// The inputs of each control, in the same order.
    inputs: Vec<Vec<Input>>,
}

impl Bindings {
    pub fn gamepad() -> Self {
        Self::of(GAMEPAD)
    }

    pub fn remote() -> Self {
        Self::of(REMOTE)
    }

    fn of(controls: &'static [Control]) -> Self {
        let first_inputs = |&(_, _, keys, buttons): &Control| {
            let mut inputs = inputs_named(Device::KeyboardAndMouse, keys);
            inputs.extend(inputs_named(Device::Controller, buttons));
            inputs
        };
        Self {
            controls,
            inputs: controls.iter().map(first_inputs).collect(),
        }
    }

    /// Gives a control the inputs of `names`, which commas separate, in place
    /// of those it has on this device. No names leave it without any. Names
    /// that mean nothing change nothing.
    pub fn assign(&mut self, device: Device, control: &str, names: &str) {
        let Some(at) = self.controls.iter().position(|known| known.0 == control) else {
            return;
        };
        let new = inputs_named(device, names);
        if new.is_empty() && !names.trim().is_empty() {
            return;
        }
        self.inputs[at].retain(|input| input.device() != device);
        self.inputs[at].extend(new);
        self.inputs[at].sort_by_key(|input| input.device() == Device::Controller);
    }

    /// Every control with the names of its inputs on this device.
    pub fn assigned(&self, device: Device) -> impl Iterator<Item = (&'static str, String)> {
        self.controls
            .iter()
            .zip(&self.inputs)
            .map(move |(control, inputs)| {
                let inputs = inputs.iter().filter(|input| input.device() == device);
                let names: Vec<_> = inputs.filter_map(|input| input.name()).collect();
                (control.0, names.join(", "))
            })
    }

    pub fn does(&self, input: Input, action: Action) -> bool {
        self.pairs().any(|pair| pair == (action, input))
    }

    pub fn pairs(&self) -> impl Iterator<Item = (Action, Input)> {
        self.controls
            .iter()
            .zip(&self.inputs)
            .flat_map(|(control, inputs)| inputs.iter().map(|input| (control.1, *input)))
    }
}

fn inputs_named(device: Device, names: &str) -> Vec<Input> {
    let named = names.split(',');
    named
        .filter_map(|name| Input::from_name(device, name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: Device = Device::KeyboardAndMouse;

    #[test]
    fn every_control_starts_with_the_inputs_its_table_names() {
        for (table, bindings) in [(GAMEPAD, Bindings::gamepad()), (REMOTE, Bindings::remote())] {
            for (device, column) in [(KEYS, 0), (Device::Controller, 1)] {
                for (control, (name, inputs)) in table.iter().zip(bindings.assigned(device)) {
                    assert_eq!(
                        (name, inputs),
                        (control.0, [control.2, control.3][column].into())
                    );
                }
            }
        }
    }

    #[test]
    fn only_the_nunchuk_stick_and_the_view_share_their_inputs_at_first() {
        for bindings in [Bindings::gamepad(), Bindings::remote()] {
            let is_remote = bindings == Bindings::remote();
            let apart = |pair: &(Action, Input)| match pair.0 {
                Action::Left(..) => !is_remote,
                Action::Shoot | Action::Climb(_) => false,
                _ => true,
            };
            let pairs = bindings.pairs().filter(apart);
            let mut inputs: Vec<_> = pairs.map(|pair| pair.1).collect();
            while let Some(input) = inputs.pop() {
                assert!(!inputs.contains(&input), "{input:?}");
            }
        }
    }

    #[test]
    fn a_control_takes_new_inputs_on_one_device() {
        let jump = Action::Button(gamepad::ZR);
        let mut bindings = Bindings::gamepad();
        bindings.assign(KEYS, "zr", "space, mouse back");
        assert!(bindings.does(Input::Key(44), jump) && bindings.does(Input::Mouse(4), jump));
        assert!(!bindings.does(Input::Key(8), jump));
        assert!(bindings.does(Input::Axis(5, true), jump));
        bindings.assign(KEYS, "zr", "no such key");
        assert!(bindings.does(Input::Key(44), jump));
        bindings.assign(KEYS, "zr", "");
        assert!(!bindings.does(Input::Key(44), jump));
        bindings.assign(KEYS, "no such control", "e");
    }
}
