//! The console's Mii database, `FFL_ODB.dat`, as the game's face library
//! reads it: a table of 3000 fixed slots between a short header and a
//! checksum.

use std::ops::Range;

use crate::crc::crc16;
use crate::store_data::{CREATE_ID_TEMPORARY, Error, StoreData};

pub const DATABASE_SIZE: usize = 0x43840;
pub const DATABASE_SLOTS: usize = 3000;

const MAGIC: &[u8; 4] = b"FFOC";
const SLOTS_OFFSET: usize = 0x08;
const SLOT_SIZE: usize = 0x5C;
const CHECKSUM_OFFSET: usize = DATABASE_SIZE - 2;

/// The file keeps a Mii in the console's byte order, the reverse of store
/// data. The ids, height and build are single bytes and stay as they are.
const FLAGS_WORD: Range<usize> = 0x00..0x04;
const SHORT_WORDS: [Range<usize>; 2] = [0x18..0x2E, 0x30..0x5C];

/// Lays the Miis out in the first slots of an otherwise empty database.
pub fn build_database(miis: &[StoreData]) -> Result<Vec<u8>, Error> {
    if miis.len() > DATABASE_SLOTS {
        return Err(Error::DatabaseFull);
    }
    let mut file = vec![0; DATABASE_SIZE];
    file[..MAGIC.len()].copy_from_slice(MAGIC);
    for (index, mii) in miis.iter().enumerate() {
        mii.validate()?;
        // The library treats a slot without a permanent id as empty.
        let id = mii.create_id();
        if id.iter().all(|&byte| byte == 0) || id[0] & CREATE_ID_TEMPORARY != 0 {
            return Err(Error::NoCreateId);
        }
        let start = SLOTS_OFFSET + index * SLOT_SIZE;
        file[start..start + SLOT_SIZE].copy_from_slice(&slot(mii));
    }
    let checksum = crc16(&file[..CHECKSUM_OFFSET]);
    file[CHECKSUM_OFFSET..].copy_from_slice(&checksum.to_be_bytes());
    Ok(file)
}

fn slot(mii: &StoreData) -> [u8; SLOT_SIZE] {
    let mut slot = [0; SLOT_SIZE];
    slot.copy_from_slice(&mii.as_bytes()[..SLOT_SIZE]);
    slot[FLAGS_WORD].reverse();
    for range in SHORT_WORDS {
        for pair in slot[range].as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
    }
    slot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random_mii;
    use crate::store_data::field;

    // The console's own check: run over the whole file, checksum included,
    // it must come out as zero.
    fn console_checksum(data: &[u8]) -> u16 {
        let mut crc = 0u16;
        for &byte in data {
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x1021
                } else {
                    crc << 1
                };
            }
            crc ^= u16::from(byte);
        }
        crc
    }

    #[test]
    fn an_empty_database_is_a_header_and_a_checksum() {
        let file = build_database(&[]).unwrap();
        assert_eq!(file.len(), DATABASE_SIZE);
        assert_eq!(&file[..4], b"FFOC");
        assert!(file[4..CHECKSUM_OFFSET].iter().all(|&byte| byte == 0));
        assert_eq!(console_checksum(&file), 0);
    }

    #[test]
    fn miis_fill_the_first_slots_in_console_byte_order() {
        let first = random_mii(1, "Ab").unwrap();
        let second = random_mii(2, "Second").unwrap();
        let file = build_database(&[first.clone(), second.clone()]).unwrap();
        assert_eq!(console_checksum(&file), 0);

        let slot = &file[SLOTS_OFFSET..SLOTS_OFFSET + SLOT_SIZE];
        let source = first.as_bytes();
        assert_eq!(slot[3], 3);
        assert_eq!(slot[..4], [source[3], source[2], source[1], source[0]]);
        assert_eq!(slot[0x04..0x16], source[0x04..0x16]);
        assert_eq!(slot[0x18..0x1A], [source[0x19], source[0x18]]);
        assert_eq!(slot[0x1A..0x1E], [0, b'A', 0, b'b']);
        assert_eq!(slot[0x2E], first.get(&field::HEIGHT));
        assert_eq!(slot[0x2F], first.get(&field::BUILD));
        assert_eq!(slot[0x30..0x32], [source[0x31], source[0x30]]);
        assert_eq!(slot[0x5A..0x5C], [source[0x5B], source[0x5A]]);

        let next = SLOTS_OFFSET + SLOT_SIZE;
        assert_eq!(file[next + 0x0C..next + 0x16], second.create_id());
        assert_eq!(file[next + 0x1A..next + 0x1E], [0, b'S', 0, b'e']);
        let rest = next + SLOT_SIZE;
        assert!(file[rest..CHECKSUM_OFFSET].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn a_mii_without_a_permanent_id_cannot_be_stored() {
        let mut mii = StoreData::new("Test").unwrap();
        assert_eq!(build_database(&[mii.clone()]), Err(Error::NoCreateId));
        mii.set_create_id([CREATE_ID_TEMPORARY, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(build_database(&[mii]), Err(Error::NoCreateId));
    }

    #[test]
    fn the_database_holds_3000_miis_and_no_more() {
        let mii = random_mii(7, "Test").unwrap();
        let full = vec![mii; DATABASE_SLOTS];
        assert!(build_database(&full).is_ok());
        let over = [full, vec![random_mii(8, "Extra").unwrap()]].concat();
        assert_eq!(build_database(&over), Err(Error::DatabaseFull));
    }
}
