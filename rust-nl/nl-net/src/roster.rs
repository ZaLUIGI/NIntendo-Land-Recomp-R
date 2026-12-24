//! The lobby's Miis as the game's database file.

use nl_mii::StoreData;

use crate::protocol::Player;

/// The players' Miis in seat order, in the file the game reads Miis from.
pub fn mii_database(players: &[Player]) -> Result<Vec<u8>, nl_mii::Error> {
    let mut ordered: Vec<&Player> = players.iter().collect();
    ordered.sort_by_key(|player| player.seat);
    let miis: Vec<StoreData> = ordered.iter().map(|player| player.mii.clone()).collect();
    nl_mii::build_database(&miis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_mii::{DATABASE_SIZE, random_mii};

    #[test]
    fn three_players_make_a_database_file() {
        let players: Vec<Player> = [(0, 10), (2, 11), (1, 12)]
            .iter()
            .map(|&(seat, seed)| Player {
                seat,
                name: format!("p{seat}"),
                mii: random_mii(seed, "Mii").unwrap(),
            })
            .collect();
        let file = mii_database(&players).unwrap();
        assert_eq!(file.len(), DATABASE_SIZE);
    }
}
