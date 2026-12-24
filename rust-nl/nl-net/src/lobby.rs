//! The host's seat table: who sits where, and whether play has begun.

use nl_mii::StoreData;

use crate::protocol::{Player, Refusal, SEAT_COUNT};

#[derive(Debug, Default)]
pub struct Lobby {
    seats: [Option<Player>; SEAT_COUNT],
    playing: bool,
}

impl Lobby {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seats the player in the lowest free seat.
    pub fn join(&mut self, name: String, mii: StoreData) -> Result<u8, Refusal> {
        if self.playing {
            return Err(Refusal::AlreadyPlaying);
        }
        let seat = self
            .seats
            .iter()
            .position(Option::is_none)
            .ok_or(Refusal::Full)?;
        let seat = seat as u8;
        self.seats[usize::from(seat)] = Some(Player { seat, name, mii });
        Ok(seat)
    }

    /// Moves the player in `current` to `wanted`, which must be free.
    pub fn take_seat(&mut self, current: u8, wanted: u8) -> bool {
        let (current_index, wanted_index) = (usize::from(current), usize::from(wanted));
        if self.playing
            || current_index >= SEAT_COUNT
            || wanted_index >= SEAT_COUNT
            || self.seats[current_index].is_none()
            || self.seats[wanted_index].is_some()
        {
            return false;
        }
        let mut player = self.seats[current_index].take();
        if let Some(player) = player.as_mut() {
            player.seat = wanted;
        }
        self.seats[wanted_index] = player;
        true
    }

    pub fn leave(&mut self, seat: u8) {
        if let Some(slot) = self.seats.get_mut(usize::from(seat)) {
            *slot = None;
        }
    }

    pub fn start(&mut self) {
        self.playing = true;
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Sorted by seat.
    pub fn roster(&self) -> Vec<Player> {
        self.seats.iter().flatten().cloned().collect()
    }

    pub fn occupied(&self) -> Vec<u8> {
        self.seats.iter().flatten().map(|p| p.seat).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_mii::random_mii;

    fn join(lobby: &mut Lobby, name: &str) -> Result<u8, Refusal> {
        lobby.join(name.to_string(), random_mii(1, "Mii").unwrap())
    }

    #[test]
    fn seats_are_given_lowest_first() {
        let mut lobby = Lobby::new();
        assert_eq!(join(&mut lobby, "a"), Ok(0));
        assert_eq!(join(&mut lobby, "b"), Ok(1));
        assert_eq!(join(&mut lobby, "c"), Ok(2));
    }

    #[test]
    fn a_full_lobby_refuses() {
        let mut lobby = Lobby::new();
        for _ in 0..SEAT_COUNT {
            join(&mut lobby, "x").unwrap();
        }
        assert_eq!(join(&mut lobby, "late"), Err(Refusal::Full));
    }

    #[test]
    fn a_seat_is_reused_after_a_leave() {
        let mut lobby = Lobby::new();
        for _ in 0..3 {
            join(&mut lobby, "x").unwrap();
        }
        lobby.leave(1);
        assert_eq!(lobby.occupied(), [0, 2]);
        assert_eq!(join(&mut lobby, "again"), Ok(1));
    }

    #[test]
    fn leaving_an_empty_or_unknown_seat_does_nothing() {
        let mut lobby = Lobby::new();
        lobby.leave(3);
        lobby.leave(200);
        assert!(lobby.roster().is_empty());
    }

    #[test]
    fn a_player_moves_to_a_free_seat() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        join(&mut lobby, "b").unwrap();
        assert!(lobby.take_seat(1, 4));
        let roster = lobby.roster();
        assert_eq!(roster.len(), 2);
        assert_eq!((roster[1].seat, roster[1].name.as_str()), (4, "b"));
        assert_eq!(join(&mut lobby, "c"), Ok(1));
    }

    #[test]
    fn a_taken_seat_cannot_be_taken() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        join(&mut lobby, "b").unwrap();
        assert!(!lobby.take_seat(1, 0));
        assert!(!lobby.take_seat(1, 1));
        assert_eq!(lobby.occupied(), [0, 1]);
    }

    #[test]
    fn bad_moves_are_refused() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        assert!(!lobby.take_seat(3, 4));
        assert!(!lobby.take_seat(0, 5));
        assert!(!lobby.take_seat(9, 1));
    }

    #[test]
    fn nobody_moves_or_joins_after_start() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        lobby.start();
        assert!(lobby.is_playing());
        assert!(!lobby.take_seat(0, 1));
        assert_eq!(join(&mut lobby, "late"), Err(Refusal::AlreadyPlaying));
    }

    #[test]
    fn a_seat_frees_during_play_but_stays_closed_to_joiners() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        join(&mut lobby, "b").unwrap();
        lobby.start();
        lobby.leave(1);
        assert_eq!(lobby.occupied(), [0]);
        assert_eq!(join(&mut lobby, "late"), Err(Refusal::AlreadyPlaying));
    }

    #[test]
    fn the_roster_is_sorted_by_seat() {
        let mut lobby = Lobby::new();
        join(&mut lobby, "a").unwrap();
        join(&mut lobby, "b").unwrap();
        join(&mut lobby, "c").unwrap();
        assert!(lobby.take_seat(0, 4));
        let seats: Vec<u8> = lobby.roster().iter().map(|p| p.seat).collect();
        assert_eq!(seats, [1, 2, 4]);
    }
}
