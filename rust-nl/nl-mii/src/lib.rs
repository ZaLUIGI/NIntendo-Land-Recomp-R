//! Mii data for the port: the 96-byte store record, a generator for new
//! Miis, Mii Studio code import, a folder of Mii files, and the database
//! file the game reads its Miis from.

mod crc;
mod database;
pub mod library;
mod random;
mod store_data;
mod studio;

pub use crc::crc16;
pub use database::{DATABASE_SIZE, DATABASE_SLOTS, build_database};
pub use random::random_mii;
pub use store_data::{
    AUTHOR_ID_SIZE, CREATE_ID_NORMAL, CREATE_ID_SIZE, Error, Field, NAME_LENGTH, STORE_DATA_SIZE,
    StoreData, field,
};
pub use studio::from_studio_code;
