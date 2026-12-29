//! Who holds what: the first player has the GamePad and the others a Wii
//! Remote each. The keyboard and mouse belong to one of them.

use crate::bindings::{Action, Bindings};
use crate::gamepad::GamepadSample;
use crate::host::{HostInput, InputSettings, View};
use crate::names::Input;
use crate::remote::{Hold, RemoteSample};

pub const MOST_PLAYERS: usize = 5;

pub struct Players {
    inputs: [HostInput; MOST_PLAYERS],
    /// Which players have a controller.
    seated: [bool; MOST_PLAYERS],
    /// The player at the keyboard.
    keyboard: usize,
    /// Where the mouse is, as fractions of the GamePad's picture, unless it
    /// is elsewhere.
    mouse: Option<(f32, f32)>,
    /// What the game asked for last.
    view: View,
    /// Whether the mouse only looks around, and whether its player let go of
    /// it.
    mouse_looks: bool,
    mouse_freed: bool,
}

impl Default for Players {
    fn default() -> Self {
        Self {
            inputs: std::array::from_fn(|player| match player {
                0 => HostInput::default(),
                _ => HostInput::remote(),
            }),
            seated: Default::default(),
            keyboard: 0,
            mouse: None,
            view: View::default(),
            mouse_looks: false,
            mouse_freed: false,
        }
    }
}

impl Players {
    /// `keyboard` counts from zero.
    pub fn apply_settings(
        &mut self,
        settings: InputSettings,
        gamepad: &Bindings,
        remote: &Bindings,
        keyboard: usize,
    ) {
        self.keyboard = keyboard.min(MOST_PLAYERS - 1);
        for (player, input) in self.inputs.iter_mut().enumerate() {
            let bindings = if player == 0 { gamepad } else { remote };
            input.apply_settings(settings, bindings.clone());
        }
    }

    /// Finds a player for a controller that was plugged in. The keyboard's
    /// player is passed over, but the first can have both.
    pub fn sit_down(&mut self) -> Option<usize> {
        let free =
            |player: &usize| !self.seated[*player] && (*player == 0 || *player != self.keyboard);
        let player = (0..MOST_PLAYERS).find(free)?;
        self.seated[player] = true;
        Some(player)
    }

    pub fn leave(&mut self, player: usize) {
        self.seated[player] = false;
        self.inputs[player].pad_removed();
    }

    pub fn player(&mut self, player: usize) -> &mut HostInput {
        &mut self.inputs[player]
    }

    /// A key or a mouse button. The mouse can touch the GamePad's screen for
    /// whoever holds it.
    pub fn key(&mut self, input: Input, down: bool) {
        self.inputs[self.keyboard].key(input, down);
        let does = |action| self.inputs[self.keyboard].does(input, action);
        if down && does(Action::FreeMouse) && self.view != View::Still {
            self.mouse_freed = !self.mouse_freed;
        }
        if self.mouse_looks || !does(Action::Touch) {
            return;
        }
        match self.mouse {
            Some((x, y)) if down => self.inputs[0].touch_down(x, y),
            None if down => {}
            _ => self.inputs[0].touch_up(),
        }
    }

    /// Whether the mouse should look around and do nothing else.
    pub fn wants_mouse(&self) -> bool {
        self.keyboard == 0 && self.view != View::Still && !self.mouse_freed
    }

    pub fn let_mouse_look(&mut self, looks: bool) {
        if looks && !self.mouse_looks {
            self.inputs[0].touch_up();
        }
        self.mouse_looks = looks;
    }

    /// `to` and `on_tv` are its places on the two pictures, as fractions.
    pub fn mouse_moved(
        &mut self,
        by: (f32, f32),
        to: Option<(f32, f32)>,
        on_tv: Option<(f32, f32)>,
    ) {
        let player = &mut self.inputs[self.keyboard];
        if self.mouse_looks {
            return player.motion.look_by(by.0, by.1);
        }
        player.motion.drag(by.0, by.1);
        if let Some((x, y)) = on_tv {
            player.point_at(2.0 * x - 1.0, 2.0 * y - 1.0);
        }
        self.mouse = to;
        if let Some((x, y)) = to {
            self.inputs[0].touch_move(x, y);
        }
    }

    pub fn release_all(&mut self) {
        self.inputs.iter_mut().for_each(HostInput::release_all);
    }

    pub fn read_gamepad(&mut self, view: View) -> GamepadSample {
        if self.view != view {
            self.view = view;
            self.mouse_freed = false;
        }
        self.inputs[0].sample(view)
    }

    /// Remotes count from zero, for the second player.
    pub fn has_remote(&self, remote: usize) -> bool {
        let player = remote + 1;
        player < MOST_PLAYERS && (self.seated[player] || self.keyboard == player)
    }

    pub fn read_remote(&mut self, remote: usize, hold: Hold) -> Option<RemoteSample> {
        self.has_remote(remote)
            .then(|| self.inputs[remote + 1].remote_sample(hold))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{gamepad, remote};

    const SPACE: Input = Input::Key(44);
    const MOUSE_LEFT: Input = Input::Mouse(1);
    const EAST: u8 = 1;

    fn with_keyboard(player: usize) -> Players {
        let mut players = Players::default();
        let (gamepad, remote) = (Bindings::gamepad(), Bindings::remote());
        players.apply_settings(InputSettings::default(), &gamepad, &remote, player);
        players
    }

    #[test]
    fn controllers_sit_down_in_order() {
        let mut players = with_keyboard(0);
        assert_eq!(players.sit_down(), Some(0));
        assert_eq!(players.sit_down(), Some(1));
        assert!(players.has_remote(0) && !players.has_remote(1));
        players.leave(0);
        assert_eq!(players.sit_down(), Some(0));
        assert_eq!(players.sit_down(), Some(2));
    }

    #[test]
    fn the_keyboard_can_hold_a_remote() {
        let mut players = with_keyboard(1);
        assert!(players.has_remote(0));
        players.key(SPACE, true);
        assert_eq!(
            players.read_remote(0, Hold::Upright).unwrap().held(),
            remote::TWO
        );
        assert_eq!(players.read_gamepad(View::Still).held(), 0);
        assert_eq!(players.sit_down(), Some(0));
        assert_eq!(players.sit_down(), Some(2));
    }

    #[test]
    fn a_controller_moves_only_its_own_player() {
        let mut players = with_keyboard(0);
        players.sit_down();
        let second = players.sit_down().unwrap();
        players.player(second).pad_button(EAST, true);
        assert_eq!(players.read_gamepad(View::Still).held() & gamepad::A, 0);
        assert_eq!(
            players.read_remote(0, Hold::Upright).unwrap().held(),
            remote::A
        );
        players.leave(second);
        assert!(players.read_remote(0, Hold::Upright).is_none());
    }

    #[test]
    fn the_mouse_touches_the_screen_for_whoever_holds_it() {
        let mut players = with_keyboard(1);
        players.key(MOUSE_LEFT, true);
        assert_eq!(players.read_gamepad(View::Still).touch(), None);
        players.key(MOUSE_LEFT, false);
        players.mouse_moved((0.0, 0.0), Some((0.5, 0.5)), None);
        players.key(MOUSE_LEFT, true);
        assert_eq!(
            players.read_gamepad(View::Still).touch(),
            Some((2048, 2048))
        );
        players.key(MOUSE_LEFT, false);
        assert_eq!(players.read_gamepad(View::Still).touch(), None);
    }

    #[test]
    fn a_mouse_that_looks_around_touches_nothing_until_freed() {
        const LEFT_ALT: Input = Input::Key(226);
        let mut players = with_keyboard(0);
        assert!(!players.wants_mouse());
        players.read_gamepad(View::AlongBow);
        assert!(players.wants_mouse());
        players.let_mouse_look(true);
        players.mouse_moved((0.0, 0.0), Some((0.5, 0.5)), None);
        players.key(MOUSE_LEFT, true);
        let sample = players.read_gamepad(View::AlongBow);
        assert_eq!((sample.touch(), sample.right_stick()), (None, (0.0, -1.0)));
        players.key(MOUSE_LEFT, false);
        players.key(LEFT_ALT, true);
        assert!(!players.wants_mouse());
        players.let_mouse_look(false);
        players.mouse_moved((0.0, 0.0), Some((0.5, 0.5)), None);
        players.key(MOUSE_LEFT, true);
        assert!(players.read_gamepad(View::AlongBow).touch().is_some());
        players.read_gamepad(View::Still);
        players.read_gamepad(View::Around);
        assert!(players.wants_mouse());
    }

    #[test]
    fn a_sideways_remote_turns_the_directions() {
        let mut players = with_keyboard(0);
        players.sit_down();
        let second = players.sit_down().unwrap();
        players.player(second).pad_axis(1, i16::MIN);
        let sideways = players.read_remote(0, Hold::Sideways).unwrap();
        assert_eq!((sideways.held(), sideways.0[0x5E]), (remote::RIGHT, 0));
        assert_eq!(
            players.read_remote(0, Hold::Upright).unwrap().held(),
            remote::UP
        );
    }

    #[test]
    fn the_mouse_and_the_sticks_point_a_remote() {
        let mut players = with_keyboard(1);
        let point = |players: &mut Players| {
            let sample = players.read_remote(0, Hold::Upright).unwrap().0;
            assert_eq!(sample[0x5E], 2);
            [0x20, 0x24].map(|at| f32::from_be_bytes(sample[at..at + 4].try_into().unwrap()))
        };
        players.mouse_moved((0.0, 0.0), None, Some((0.75, 0.25)));
        assert_eq!(point(&mut players), [0.5, -0.5]);
        players.player(1).pad_axis(3, i16::MIN);
        for _ in 0..100 {
            point(&mut players);
        }
        assert_eq!(point(&mut players), [0.5, -1.0]);
    }

    #[test]
    fn the_left_stick_walks_with_the_nunchuk_and_does_not_point() {
        let mut players = with_keyboard(1);
        players.player(1).pad_axis(0, i16::MAX);
        players.player(1).pad_axis(1, i16::MIN);
        let sample = players.read_remote(0, Hold::WithNunchuk).unwrap().0;
        let floats = |at: usize| f32::from_be_bytes(sample[at..at + 4].try_into().unwrap());
        let (right, up) = (floats(0x60), floats(0x64));
        assert!(right > 0.7 && up > 0.7, "{right} {up}");
        assert!(right.hypot(up) < 1.01, "{right} {up}");
        assert_eq!([floats(0x20), floats(0x24)], [0.0, 0.0]);
        assert_eq!([0x68, 0x6C, 0x70, 0x74].map(floats), [0.0, -1.0, 0.0, 1.0]);
        assert_eq!(sample[0x5F], 5);
        let without = players.read_remote(0, Hold::Upright).unwrap().0;
        assert_eq!(without[0x5F], 2);
        assert_eq!(without[0x60..0x78], [0; 0x18]);
    }

    #[test]
    fn there_are_four_remotes_at_most() {
        let mut players = with_keyboard(0);
        while players.sit_down().is_some() {}
        assert!(players.has_remote(3));
        assert!(!players.has_remote(4));
    }
}
