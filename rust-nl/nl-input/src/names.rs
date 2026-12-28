//! Every key, mouse button and controller button that can be assigned, and
//! what the settings file calls it.

/// Something a player can push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// An SDL scancode: the key's place on the keyboard, whatever its layout.
    Key(u32),
    Mouse(u8),
    /// An SDL gamepad button.
    Pad(u8),
    /// One half of an SDL gamepad axis, and whether it is the positive one.
    Axis(u8, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    KeyboardAndMouse,
    Controller,
}

impl Input {
    pub fn device(self) -> Device {
        match self {
            Self::Key(_) | Self::Mouse(_) => Device::KeyboardAndMouse,
            Self::Pad(_) | Self::Axis(..) => Device::Controller,
        }
    }

    pub fn from_name(device: Device, name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase();
        let mut all = names().filter(|(_, input)| input.device() == device);
        let named = all.find(|(known, _)| *known == name);
        named
            .map(|(_, input)| input)
            .or_else(|| key_printing(device, &name))
    }

    pub fn name(self) -> Option<&'static str> {
        names().find(|(_, input)| *input == self).map(|name| name.0)
    }
}

/// The key that prints a character on a US keyboard, alone or with shift.
fn key_printing(device: Device, name: &str) -> Option<Input> {
    let found = PRINTED.iter().find(|(_, printed)| printed.contains(name));
    let is_character = device == Device::KeyboardAndMouse && name.chars().count() == 1;
    found
        .filter(|_| is_character)
        .map(|&(code, _)| Input::Key(code))
}

fn names() -> impl Iterator<Item = (&'static str, Input)> {
    let keys = KEYS.iter().map(|&(code, name)| (name, Input::Key(code)));
    let row = |first: u32, names: &'static [&'static str]| {
        (first..)
            .zip(names)
            .map(|(code, name)| (*name, Input::Key(code)))
    };
    keys.chain(row(4, &LETTERS))
        .chain(row(30, &DIGITS))
        .chain(row(58, &FUNCTION_KEYS))
        .chain(row(89, &KEYPAD_DIGITS))
        .chain(OTHERS)
}

const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];
const DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
const FUNCTION_KEYS: [&str; 12] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
];
const KEYPAD_DIGITS: [&str; 10] = [
    "keypad 1", "keypad 2", "keypad 3", "keypad 4", "keypad 5", "keypad 6", "keypad 7", "keypad 8",
    "keypad 9", "keypad 0",
];

/// Commas separate the inputs of a line, so that key goes by its name.
const KEYS: [(u32, &str); 48] = [
    (40, "enter"),
    (41, "escape"),
    (42, "backspace"),
    (43, "tab"),
    (44, "space"),
    (45, "minus"),
    (46, "equals"),
    (47, "left bracket"),
    (48, "right bracket"),
    (49, "backslash"),
    (50, "extra hash"),
    (51, "semicolon"),
    (52, "apostrophe"),
    (53, "grave"),
    (54, "comma"),
    (55, "period"),
    (56, "slash"),
    (57, "caps lock"),
    (70, "print screen"),
    (71, "scroll lock"),
    (72, "pause"),
    (73, "insert"),
    (74, "home"),
    (75, "page up"),
    (76, "delete"),
    (77, "end"),
    (78, "page down"),
    (79, "right arrow"),
    (80, "left arrow"),
    (81, "down arrow"),
    (82, "up arrow"),
    (83, "num lock"),
    (84, "keypad divide"),
    (85, "keypad multiply"),
    (86, "keypad minus"),
    (87, "keypad plus"),
    (88, "keypad enter"),
    (99, "keypad period"),
    (100, "extra backslash"),
    (101, "menu"),
    (224, "left ctrl"),
    (225, "left shift"),
    (226, "left alt"),
    (227, "left system"),
    (228, "right ctrl"),
    (229, "right shift"),
    (230, "right alt"),
    (231, "right system"),
];

const PRINTED: [(u32, &str); 21] = [
    (30, "!"),
    (31, "@"),
    (32, "#"),
    (33, "$"),
    (34, "%"),
    (35, "^"),
    (36, "&"),
    (37, "*"),
    (38, "("),
    (39, ")"),
    (45, "-_"),
    (46, "=+"),
    (47, "[{"),
    (48, "]}"),
    (49, "\\|"),
    (51, ";:"),
    (52, "'\""),
    (53, "`~"),
    (54, ",<"),
    (55, ".>"),
    (56, "/?"),
];

const OTHERS: [(&str, Input); 36] = [
    ("mouse left", Input::Mouse(1)),
    ("mouse middle", Input::Mouse(2)),
    ("mouse right", Input::Mouse(3)),
    ("mouse back", Input::Mouse(4)),
    ("mouse forward", Input::Mouse(5)),
    ("south", Input::Pad(0)),
    ("east", Input::Pad(1)),
    ("west", Input::Pad(2)),
    ("north", Input::Pad(3)),
    ("back", Input::Pad(4)),
    ("guide", Input::Pad(5)),
    ("start", Input::Pad(6)),
    ("left stick press", Input::Pad(7)),
    ("right stick press", Input::Pad(8)),
    ("left shoulder", Input::Pad(9)),
    ("right shoulder", Input::Pad(10)),
    ("d-pad up", Input::Pad(11)),
    ("d-pad down", Input::Pad(12)),
    ("d-pad left", Input::Pad(13)),
    ("d-pad right", Input::Pad(14)),
    ("share", Input::Pad(15)),
    ("right paddle 1", Input::Pad(16)),
    ("left paddle 1", Input::Pad(17)),
    ("right paddle 2", Input::Pad(18)),
    ("left paddle 2", Input::Pad(19)),
    ("touchpad press", Input::Pad(20)),
    ("left stick left", Input::Axis(0, false)),
    ("left stick right", Input::Axis(0, true)),
    ("left stick up", Input::Axis(1, false)),
    ("left stick down", Input::Axis(1, true)),
    ("right stick left", Input::Axis(2, false)),
    ("right stick right", Input::Axis(2, true)),
    ("right stick up", Input::Axis(3, false)),
    ("right stick down", Input::Axis(3, true)),
    ("left trigger", Input::Axis(4, true)),
    ("right trigger", Input::Axis(5, true)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_finds_its_own_input() {
        for (name, input) in names() {
            assert_eq!(Input::from_name(input.device(), name), Some(input));
            assert_eq!(input.name(), Some(name));
        }
    }

    #[test]
    fn every_printable_character_finds_its_key() {
        for character in '!'..='~' {
            let key = Input::from_name(Device::KeyboardAndMouse, &character.to_string());
            assert!(matches!(key, Some(Input::Key(_))), "{character}");
            assert_eq!(
                Input::from_name(Device::Controller, &character.to_string()),
                None
            );
        }
    }

    #[test]
    fn names_belong_to_one_kind_of_device() {
        let keys = Device::KeyboardAndMouse;
        assert_eq!(Input::from_name(keys, " E "), Some(Input::Key(8)));
        assert_eq!(Input::from_name(Device::Controller, "e"), None);
        assert_eq!(Input::from_name(keys, "south"), None);
    }
}
