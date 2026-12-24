//! The 96-byte Mii record the Wii U and 3DS exchange, as found in `.ffsd` and
//! `.cfsd` files. Multi-byte values are little-endian, except the checksum in
//! the last two bytes, which is big-endian and covers everything before it.

use std::fmt;

use crate::crc::crc16;

pub const STORE_DATA_SIZE: usize = 96;
pub const NAME_LENGTH: usize = 10;
pub const AUTHOR_ID_SIZE: usize = 8;
pub const CREATE_ID_SIZE: usize = 10;

/// Set in the first byte of the create id of every Mii that is not a special
/// (gold trousers) one.
pub const CREATE_ID_NORMAL: u8 = 0x80;
pub(crate) const CREATE_ID_TEMPORARY: u8 = 0x20;

const FORMAT_VERSION: u8 = 3;
const AUTHOR_ID_OFFSET: usize = 0x04;
const CREATE_ID_OFFSET: usize = 0x0C;
const NAME_OFFSET: usize = 0x1A;
const CREATOR_NAME_OFFSET: usize = 0x48;
const CHECKSUM_OFFSET: usize = 0x5E;

/// One packed value: `bits` wide, `shift` bits up from the low end of the
/// little-endian 16-bit word at `offset`.
#[derive(Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    offset: usize,
    shift: u32,
    bits: u32,
    pub min: u8,
    pub max: u8,
    pub default: u8,
}

impl Field {
    const fn mask(&self) -> u16 {
        ((1u32 << self.bits) - 1) as u16
    }
}

const fn packed(
    name: &'static str,
    offset: usize,
    shift: u32,
    bits: u32,
    max: u8,
    default: u8,
) -> Field {
    Field {
        name,
        offset,
        shift,
        bits,
        min: 0,
        max,
        default,
    }
}

/// Every packed value in the record, in file order.
pub mod field {
    use super::{Field, packed};

    pub const COPYABLE: Field = packed("copyable", 0x00, 8, 1, 1, 1);
    pub const NG_WORD: Field = packed("ng_word", 0x00, 9, 1, 1, 0);
    pub const REGION_MOVE: Field = packed("region_move", 0x00, 10, 2, 3, 0);
    pub const FONT_REGION: Field = packed("font_region", 0x00, 12, 2, 3, 0);
    pub const PAGE_INDEX: Field = packed("page_index", 0x02, 0, 4, 9, 0);
    pub const SLOT_INDEX: Field = packed("slot_index", 0x02, 4, 4, 9, 0);
    /// 3 is a 3DS, 4 a Wii U.
    pub const BIRTH_PLATFORM: Field = Field {
        min: 1,
        ..packed("birth_platform", 0x02, 12, 3, 7, 4)
    };

    pub const GENDER: Field = packed("gender", 0x18, 0, 1, 1, 0);
    pub const BIRTH_MONTH: Field = packed("birth_month", 0x18, 1, 4, 12, 0);
    pub const BIRTH_DAY: Field = packed("birth_day", 0x18, 5, 5, 31, 0);
    pub const FAVORITE_COLOR: Field = packed("favorite_color", 0x18, 10, 4, 11, 0);
    pub const FAVORITE: Field = packed("favorite", 0x18, 14, 1, 1, 0);

    pub const HEIGHT: Field = packed("height", 0x2E, 0, 8, 127, 64);
    pub const BUILD: Field = packed("build", 0x2E, 8, 8, 127, 64);

    pub const LOCAL_ONLY: Field = packed("local_only", 0x30, 0, 1, 1, 0);
    pub const FACE_TYPE: Field = packed("face_type", 0x30, 1, 4, 11, 0);
    pub const FACE_COLOR: Field = packed("face_color", 0x30, 5, 3, 5, 0);
    pub const FACE_LINE: Field = packed("face_line", 0x30, 8, 4, 11, 0);
    pub const FACE_MAKEUP: Field = packed("face_makeup", 0x30, 12, 4, 11, 0);

    pub const HAIR_TYPE: Field = packed("hair_type", 0x32, 0, 8, 131, 33);
    pub const HAIR_COLOR: Field = packed("hair_color", 0x32, 8, 3, 7, 1);
    pub const HAIR_FLIP: Field = packed("hair_flip", 0x32, 11, 1, 1, 0);

    pub const EYE_TYPE: Field = packed("eye_type", 0x34, 0, 6, 59, 2);
    pub const EYE_COLOR: Field = packed("eye_color", 0x34, 6, 3, 5, 0);
    pub const EYE_SCALE: Field = packed("eye_scale", 0x34, 9, 4, 7, 4);
    pub const EYE_ASPECT: Field = packed("eye_aspect", 0x34, 13, 3, 6, 3);
    pub const EYE_ROTATE: Field = packed("eye_rotate", 0x36, 0, 5, 7, 4);
    pub const EYE_X: Field = packed("eye_x", 0x36, 5, 4, 12, 2);
    pub const EYE_Y: Field = packed("eye_y", 0x36, 9, 5, 18, 12);

    pub const EYEBROW_TYPE: Field = packed("eyebrow_type", 0x38, 0, 5, 23, 6);
    pub const EYEBROW_COLOR: Field = packed("eyebrow_color", 0x38, 5, 3, 7, 1);
    pub const EYEBROW_SCALE: Field = packed("eyebrow_scale", 0x38, 8, 4, 8, 4);
    pub const EYEBROW_ASPECT: Field = packed("eyebrow_aspect", 0x38, 12, 3, 6, 3);
    pub const EYEBROW_ROTATE: Field = packed("eyebrow_rotate", 0x3A, 0, 5, 11, 6);
    pub const EYEBROW_X: Field = packed("eyebrow_x", 0x3A, 5, 4, 12, 2);
    pub const EYEBROW_Y: Field = Field {
        min: 3,
        ..packed("eyebrow_y", 0x3A, 9, 5, 18, 10)
    };

    pub const NOSE_TYPE: Field = packed("nose_type", 0x3C, 0, 5, 17, 1);
    pub const NOSE_SCALE: Field = packed("nose_scale", 0x3C, 5, 4, 8, 4);
    pub const NOSE_Y: Field = packed("nose_y", 0x3C, 9, 5, 18, 9);

    pub const MOUTH_TYPE: Field = packed("mouth_type", 0x3E, 0, 6, 35, 23);
    pub const MOUTH_COLOR: Field = packed("mouth_color", 0x3E, 6, 3, 4, 0);
    pub const MOUTH_SCALE: Field = packed("mouth_scale", 0x3E, 9, 4, 8, 4);
    pub const MOUTH_ASPECT: Field = packed("mouth_aspect", 0x3E, 13, 3, 6, 3);
    pub const MOUTH_Y: Field = packed("mouth_y", 0x40, 0, 5, 18, 13);

    pub const MUSTACHE_TYPE: Field = packed("mustache_type", 0x40, 5, 3, 5, 0);
    pub const BEARD_TYPE: Field = packed("beard_type", 0x42, 0, 3, 5, 0);
    pub const BEARD_COLOR: Field = packed("beard_color", 0x42, 3, 3, 7, 0);
    pub const MUSTACHE_SCALE: Field = packed("mustache_scale", 0x42, 6, 4, 8, 4);
    pub const MUSTACHE_Y: Field = packed("mustache_y", 0x42, 10, 5, 16, 10);

    pub const GLASS_TYPE: Field = packed("glass_type", 0x44, 0, 4, 8, 0);
    pub const GLASS_COLOR: Field = packed("glass_color", 0x44, 4, 3, 5, 0);
    pub const GLASS_SCALE: Field = packed("glass_scale", 0x44, 7, 4, 7, 4);
    pub const GLASS_Y: Field = packed("glass_y", 0x44, 11, 5, 20, 10);

    pub const MOLE_TYPE: Field = packed("mole_type", 0x46, 0, 1, 1, 0);
    pub const MOLE_SCALE: Field = packed("mole_scale", 0x46, 1, 4, 8, 4);
    pub const MOLE_X: Field = packed("mole_x", 0x46, 5, 5, 16, 2);
    pub const MOLE_Y: Field = packed("mole_y", 0x46, 10, 5, 30, 20);

    pub const ALL: [&Field; 57] = [
        &COPYABLE,
        &NG_WORD,
        &REGION_MOVE,
        &FONT_REGION,
        &PAGE_INDEX,
        &SLOT_INDEX,
        &BIRTH_PLATFORM,
        &GENDER,
        &BIRTH_MONTH,
        &BIRTH_DAY,
        &FAVORITE_COLOR,
        &FAVORITE,
        &HEIGHT,
        &BUILD,
        &LOCAL_ONLY,
        &FACE_TYPE,
        &FACE_COLOR,
        &FACE_LINE,
        &FACE_MAKEUP,
        &HAIR_TYPE,
        &HAIR_COLOR,
        &HAIR_FLIP,
        &EYE_TYPE,
        &EYE_COLOR,
        &EYE_SCALE,
        &EYE_ASPECT,
        &EYE_ROTATE,
        &EYE_X,
        &EYE_Y,
        &EYEBROW_TYPE,
        &EYEBROW_COLOR,
        &EYEBROW_SCALE,
        &EYEBROW_ASPECT,
        &EYEBROW_ROTATE,
        &EYEBROW_X,
        &EYEBROW_Y,
        &NOSE_TYPE,
        &NOSE_SCALE,
        &NOSE_Y,
        &MOUTH_TYPE,
        &MOUTH_COLOR,
        &MOUTH_SCALE,
        &MOUTH_ASPECT,
        &MOUTH_Y,
        &MUSTACHE_TYPE,
        &BEARD_TYPE,
        &BEARD_COLOR,
        &MUSTACHE_SCALE,
        &MUSTACHE_Y,
        &GLASS_TYPE,
        &GLASS_COLOR,
        &GLASS_SCALE,
        &GLASS_Y,
        &MOLE_TYPE,
        &MOLE_SCALE,
        &MOLE_X,
        &MOLE_Y,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Size(usize),
    Checksum { stored: u16, computed: u16 },
    Version(u8),
    OutOfRange { field: &'static str, value: u8 },
    NameEmpty,
    NameTooLong,
    NameCharacter(char),
    CreateId,
    Code,
    NoCreateId,
    DatabaseFull,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size(size) => {
                write!(f, "Mii data is {size} bytes, expected {STORE_DATA_SIZE}")
            }
            Self::Checksum { stored, computed } => {
                write!(f, "checksum is {stored:04X}, expected {computed:04X}")
            }
            Self::Version(version) => {
                write!(f, "Mii format version {version} is not supported")
            }
            Self::OutOfRange { field, value } => write!(f, "{field} cannot be {value}"),
            Self::NameEmpty => write!(f, "the Mii has no name"),
            Self::NameTooLong => write!(f, "a name holds at most {NAME_LENGTH} characters"),
            Self::NameCharacter(character) => {
                write!(f, "a name cannot contain {character:?}")
            }
            Self::CreateId => write!(f, "a special Mii must be marked local only"),
            Self::Code => write!(f, "this is not a Mii Studio code"),
            Self::NoCreateId => write!(f, "a stored Mii needs a permanent create id"),
            Self::DatabaseFull => write!(f, "the Mii database is full"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, PartialEq, Eq)]
pub struct StoreData {
    // The checksum is rewritten after every change, so equal Miis compare equal.
    bytes: [u8; STORE_DATA_SIZE],
}

impl fmt::Debug for StoreData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("StoreData").field(&self.name()).finish()
    }
}

impl StoreData {
    /// A Mii with every feature at its default and no create id.
    pub fn new(name: &str) -> Result<Self, Error> {
        let mut mii = Self {
            bytes: [0; STORE_DATA_SIZE],
        };
        mii.bytes[0] = FORMAT_VERSION;
        for field in field::ALL {
            mii.set(field, field.default)?;
        }
        mii.set_name(name)?;
        Ok(mii)
    }

    /// Accepts any record whose size and checksum are right. Call `validate`
    /// to learn whether the game would accept its contents.
    pub fn from_bytes(data: &[u8]) -> Result<Self, Error> {
        let bytes: [u8; STORE_DATA_SIZE] = data.try_into().map_err(|_| Error::Size(data.len()))?;
        let stored = u16::from_be_bytes([bytes[CHECKSUM_OFFSET], bytes[CHECKSUM_OFFSET + 1]]);
        let computed = crc16(&bytes[..CHECKSUM_OFFSET]);
        if stored != computed {
            return Err(Error::Checksum { stored, computed });
        }
        Ok(Self { bytes })
    }

    pub fn as_bytes(&self) -> &[u8; STORE_DATA_SIZE] {
        &self.bytes
    }

    pub fn get(&self, field: &Field) -> u8 {
        ((self.word(field.offset) >> field.shift) & field.mask()) as u8
    }

    pub fn set(&mut self, field: &Field, value: u8) -> Result<(), Error> {
        if value < field.min || value > field.max {
            return Err(Error::OutOfRange {
                field: field.name,
                value,
            });
        }
        let cleared = self.word(field.offset) & !(field.mask() << field.shift);
        let word = cleared | (u16::from(value) << field.shift);
        self.bytes[field.offset..field.offset + 2].copy_from_slice(&word.to_le_bytes());
        self.seal();
        Ok(())
    }

    pub fn name(&self) -> String {
        self.read_name(NAME_OFFSET)
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), Error> {
        if name.is_empty() {
            return Err(Error::NameEmpty);
        }
        self.write_name(NAME_OFFSET, name)
    }

    pub fn creator_name(&self) -> String {
        self.read_name(CREATOR_NAME_OFFSET)
    }

    pub fn set_creator_name(&mut self, name: &str) -> Result<(), Error> {
        self.write_name(CREATOR_NAME_OFFSET, name)
    }

    /// Identifies the console the Mii was made on.
    pub fn author_id(&self) -> [u8; AUTHOR_ID_SIZE] {
        let mut id = [0; AUTHOR_ID_SIZE];
        id.copy_from_slice(&self.bytes[AUTHOR_ID_OFFSET..AUTHOR_ID_OFFSET + AUTHOR_ID_SIZE]);
        id
    }

    pub fn set_author_id(&mut self, id: [u8; AUTHOR_ID_SIZE]) {
        self.bytes[AUTHOR_ID_OFFSET..AUTHOR_ID_OFFSET + AUTHOR_ID_SIZE].copy_from_slice(&id);
        self.seal();
    }

    /// Identifies the Mii itself. The top bits of the first byte are flags.
    pub fn create_id(&self) -> [u8; CREATE_ID_SIZE] {
        let mut id = [0; CREATE_ID_SIZE];
        id.copy_from_slice(&self.bytes[CREATE_ID_OFFSET..CREATE_ID_OFFSET + CREATE_ID_SIZE]);
        id
    }

    pub fn set_create_id(&mut self, id: [u8; CREATE_ID_SIZE]) {
        self.bytes[CREATE_ID_OFFSET..CREATE_ID_OFFSET + CREATE_ID_SIZE].copy_from_slice(&id);
        self.seal();
    }

    /// Checks that the record uses the layout this crate reads, then applies
    /// the rules the console's face library enforces before it draws a Mii.
    pub fn validate(&self) -> Result<(), Error> {
        if self.bytes[0] != FORMAT_VERSION {
            return Err(Error::Version(self.bytes[0]));
        }
        for field in field::ALL {
            let value = self.get(field);
            if value < field.min || value > field.max {
                return Err(Error::OutOfRange {
                    field: field.name,
                    value,
                });
            }
        }
        let name = self.name();
        if name.is_empty() {
            return Err(Error::NameEmpty);
        }
        check_name_characters(&name)?;
        check_name_characters(&self.creator_name())?;

        // The games ship their own characters with an empty or temporary id,
        // so only a permanent id is held to the special-Mii rule.
        let id = self.create_id();
        let permanent = id.iter().any(|&byte| byte != 0) && id[0] & CREATE_ID_TEMPORARY == 0;
        let special = id[0] & CREATE_ID_NORMAL == 0;
        if permanent && special && self.get(&field::LOCAL_ONLY) == 0 {
            return Err(Error::CreateId);
        }
        Ok(())
    }

    fn word(&self, offset: usize) -> u16 {
        u16::from_le_bytes([self.bytes[offset], self.bytes[offset + 1]])
    }

    fn seal(&mut self) {
        let checksum = crc16(&self.bytes[..CHECKSUM_OFFSET]);
        self.bytes[CHECKSUM_OFFSET..].copy_from_slice(&checksum.to_be_bytes());
    }

    fn read_name(&self, offset: usize) -> String {
        let units: Vec<u16> = self.bytes[offset..offset + NAME_LENGTH * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .take_while(|&unit| unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    }

    fn write_name(&mut self, offset: usize, name: &str) -> Result<(), Error> {
        check_name_characters(name)?;
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.len() > NAME_LENGTH {
            return Err(Error::NameTooLong);
        }
        let slot = &mut self.bytes[offset..offset + NAME_LENGTH * 2];
        slot.fill(0);
        for (pair, unit) in slot.as_chunks_mut::<2>().0.iter_mut().zip(units) {
            *pair = unit.to_le_bytes();
        }
        self.seal();
        Ok(())
    }
}

fn check_name_characters(name: &str) -> Result<(), Error> {
    match name
        .chars()
        .find(|character| matches!(character, '%' | '\\' | '\0'))
    {
        Some(character) => Err(Error::NameCharacter(character)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The console's own routine folds each byte in after the shifts, so it
    // returns zero over a whole record whose checksum is right.
    fn console_checksum(data: &[u8]) -> u16 {
        let mut crc: u16 = 0;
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

    fn sealed(mut bytes: [u8; STORE_DATA_SIZE]) -> StoreData {
        let checksum = crc16(&bytes[..CHECKSUM_OFFSET]);
        bytes[CHECKSUM_OFFSET..].copy_from_slice(&checksum.to_be_bytes());
        StoreData::from_bytes(&bytes).unwrap()
    }

    fn with_create_id(name: &str) -> StoreData {
        let mut mii = StoreData::new(name).unwrap();
        mii.set_create_id([CREATE_ID_NORMAL, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        mii
    }

    #[test]
    fn fields_cover_exactly_the_documented_bits() {
        let mut used = [0u16; STORE_DATA_SIZE / 2];
        used[0] = 0x00FF;
        for field in field::ALL {
            assert!(
                field.shift + field.bits <= 16,
                "{} leaves its word",
                field.name
            );
            assert!(
                u16::from(field.max) <= field.mask(),
                "{} max too wide",
                field.name
            );
            assert!(field.min <= field.default && field.default <= field.max);
            let mask = field.mask() << field.shift;
            assert_eq!(used[field.offset / 2] & mask, 0, "{} overlaps", field.name);
            used[field.offset / 2] |= mask;
        }
        let expected = [
            (0x00, 0x3FFF),
            (0x02, 0x70FF),
            (0x18, 0x7FFF),
            (0x2E, 0xFFFF),
            (0x30, 0xFFFF),
            (0x32, 0x0FFF),
            (0x34, 0xFFFF),
            (0x36, 0x3FFF),
            (0x38, 0x7FFF),
            (0x3A, 0x3FFF),
            (0x3C, 0x3FFF),
            (0x3E, 0xFFFF),
            (0x40, 0x00FF),
            (0x42, 0x7FFF),
            (0x44, 0xFFFF),
            (0x46, 0x7FFF),
        ];
        for (offset, mask) in expected {
            assert_eq!(used[offset / 2], mask, "word at {offset:#04X}");
            used[offset / 2] = 0;
        }
        assert!(
            used.iter().all(|&mask| mask == 0),
            "a field sits outside the layout"
        );
    }

    #[test]
    fn reads_values_from_hand_packed_bytes() {
        let mut bytes = [0u8; STORE_DATA_SIZE];
        bytes[0x00] = 3;
        bytes[0x01] = 0b0001_0101;
        bytes[0x02] = 0x92;
        bytes[0x03] = 0x40;
        bytes[0x04..0x0C].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        bytes[0x0C..0x16].copy_from_slice(&[0x80, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let profile: u16 = 1 | 7 << 1 | 23 << 5 | 9 << 10 | 1 << 14;
        bytes[0x18..0x1A].copy_from_slice(&profile.to_le_bytes());
        bytes[0x1A..0x1E].copy_from_slice(&[0x41, 0x00, 0x62, 0x00]);
        bytes[0x2E] = 100;
        bytes[0x2F] = 27;
        bytes[0x30] = 0xAD;
        bytes[0x31] = 0x3B;
        bytes[0x32] = 131;
        bytes[0x33] = 0x0F;
        let eye: u32 = 59 | 5 << 6 | 7 << 9 | 6 << 13 | 7 << 16 | 12 << 21 | 18 << 25;
        bytes[0x34..0x38].copy_from_slice(&eye.to_le_bytes());
        let eyebrow: u32 = 23 | 7 << 5 | 8 << 8 | 6 << 12 | 11 << 16 | 12 << 21 | 18 << 25;
        bytes[0x38..0x3C].copy_from_slice(&eyebrow.to_le_bytes());
        let nose: u16 = 17 | 8 << 5 | 18 << 9;
        bytes[0x3C..0x3E].copy_from_slice(&nose.to_le_bytes());
        let mouth: u16 = 35 | 4 << 6 | 8 << 9 | 6 << 13;
        bytes[0x3E..0x40].copy_from_slice(&mouth.to_le_bytes());
        let mouth_and_mustache: u16 = 18 | 5 << 5;
        bytes[0x40..0x42].copy_from_slice(&mouth_and_mustache.to_le_bytes());
        let beard: u16 = 5 | 7 << 3 | 8 << 6 | 16 << 10;
        bytes[0x42..0x44].copy_from_slice(&beard.to_le_bytes());
        let glasses: u16 = 8 | 5 << 4 | 7 << 7 | 20 << 11;
        bytes[0x44..0x46].copy_from_slice(&glasses.to_le_bytes());
        let mole: u16 = 1 | 8 << 1 | 16 << 5 | 30 << 10;
        bytes[0x46..0x48].copy_from_slice(&mole.to_le_bytes());
        bytes[0x48..0x4C].copy_from_slice(&[0x5A, 0x00, 0xE9, 0x00]);

        let mii = sealed(bytes);
        let expected = [
            (&field::COPYABLE, 1),
            (&field::NG_WORD, 0),
            (&field::REGION_MOVE, 1),
            (&field::FONT_REGION, 1),
            (&field::PAGE_INDEX, 2),
            (&field::SLOT_INDEX, 9),
            (&field::BIRTH_PLATFORM, 4),
            (&field::GENDER, 1),
            (&field::BIRTH_MONTH, 7),
            (&field::BIRTH_DAY, 23),
            (&field::FAVORITE_COLOR, 9),
            (&field::FAVORITE, 1),
            (&field::HEIGHT, 100),
            (&field::BUILD, 27),
            (&field::LOCAL_ONLY, 1),
            (&field::FACE_TYPE, 6),
            (&field::FACE_COLOR, 5),
            (&field::FACE_LINE, 11),
            (&field::FACE_MAKEUP, 3),
            (&field::HAIR_TYPE, 131),
            (&field::HAIR_COLOR, 7),
            (&field::HAIR_FLIP, 1),
            (&field::EYE_TYPE, 59),
            (&field::EYE_COLOR, 5),
            (&field::EYE_SCALE, 7),
            (&field::EYE_ASPECT, 6),
            (&field::EYE_ROTATE, 7),
            (&field::EYE_X, 12),
            (&field::EYE_Y, 18),
            (&field::EYEBROW_TYPE, 23),
            (&field::EYEBROW_COLOR, 7),
            (&field::EYEBROW_SCALE, 8),
            (&field::EYEBROW_ASPECT, 6),
            (&field::EYEBROW_ROTATE, 11),
            (&field::EYEBROW_X, 12),
            (&field::EYEBROW_Y, 18),
            (&field::NOSE_TYPE, 17),
            (&field::NOSE_SCALE, 8),
            (&field::NOSE_Y, 18),
            (&field::MOUTH_TYPE, 35),
            (&field::MOUTH_COLOR, 4),
            (&field::MOUTH_SCALE, 8),
            (&field::MOUTH_ASPECT, 6),
            (&field::MOUTH_Y, 18),
            (&field::MUSTACHE_TYPE, 5),
            (&field::BEARD_TYPE, 5),
            (&field::BEARD_COLOR, 7),
            (&field::MUSTACHE_SCALE, 8),
            (&field::MUSTACHE_Y, 16),
            (&field::GLASS_TYPE, 8),
            (&field::GLASS_COLOR, 5),
            (&field::GLASS_SCALE, 7),
            (&field::GLASS_Y, 20),
            (&field::MOLE_TYPE, 1),
            (&field::MOLE_SCALE, 8),
            (&field::MOLE_X, 16),
            (&field::MOLE_Y, 30),
        ];
        assert_eq!(expected.len(), field::ALL.len());
        for (field, value) in expected {
            assert_eq!(mii.get(field), value, "{}", field.name);
        }
        assert_eq!(mii.name(), "Ab");
        assert_eq!(mii.creator_name(), "Z\u{E9}");
        assert_eq!(mii.author_id(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(mii.create_id(), [0x80, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(mii.validate(), Ok(()));
    }

    #[test]
    fn setting_one_field_leaves_the_others_alone() {
        for target in field::ALL {
            let mut mii = with_create_id("Test");
            let before: Vec<u8> = field::ALL.iter().map(|field| mii.get(field)).collect();
            mii.set(target, target.max).unwrap();
            for (field, old) in field::ALL.iter().zip(before) {
                let expected = if field.name == target.name {
                    target.max
                } else {
                    old
                };
                assert_eq!(
                    mii.get(field),
                    expected,
                    "{} after {}",
                    field.name,
                    target.name
                );
            }
            assert_eq!(mii.name(), "Test");
            assert_eq!(mii.create_id()[0], CREATE_ID_NORMAL);
            assert_eq!(mii.validate(), Ok(()));
        }
    }

    #[test]
    fn checksum_follows_every_change() {
        let mut mii = with_create_id("Test");
        assert_eq!(console_checksum(mii.as_bytes()), 0);
        mii.set(&field::EYE_TYPE, 40).unwrap();
        mii.set_name("Other").unwrap();
        mii.set_author_id([9; AUTHOR_ID_SIZE]);
        assert_eq!(console_checksum(mii.as_bytes()), 0);
        assert_eq!(StoreData::from_bytes(mii.as_bytes()), Ok(mii));
    }

    #[test]
    fn rejects_damaged_data() {
        let mii = with_create_id("Test");
        let mut bytes = *mii.as_bytes();
        bytes[0x34] ^= 1;
        assert!(matches!(
            StoreData::from_bytes(&bytes),
            Err(Error::Checksum { .. })
        ));
        assert_eq!(StoreData::from_bytes(&bytes[..95]), Err(Error::Size(95)));
        assert_eq!(StoreData::from_bytes(&[0; 97]), Err(Error::Size(97)));
    }

    #[test]
    fn rejects_values_out_of_range() {
        let mut mii = with_create_id("Test");
        assert_eq!(
            mii.set(&field::EYE_TYPE, 60),
            Err(Error::OutOfRange {
                field: "eye_type",
                value: 60
            })
        );
        assert_eq!(
            mii.set(&field::EYEBROW_Y, 2),
            Err(Error::OutOfRange {
                field: "eyebrow_y",
                value: 2
            })
        );
        assert_eq!(mii.get(&field::EYE_TYPE), field::EYE_TYPE.default);

        let mut bytes = *mii.as_bytes();
        bytes[0x32] = 132;
        assert_eq!(
            sealed(bytes).validate(),
            Err(Error::OutOfRange {
                field: "hair_type",
                value: 132
            })
        );
        bytes = *mii.as_bytes();
        bytes[0] = 2;
        assert_eq!(sealed(bytes).validate(), Err(Error::Version(2)));
    }

    #[test]
    fn names_are_limited_to_ten_utf16_units() {
        let mut mii = with_create_id("Test");
        mii.set_name("0123456789").unwrap();
        assert_eq!(mii.name(), "0123456789");
        assert_eq!(mii.set_name("0123456789A"), Err(Error::NameTooLong));
        assert_eq!(
            mii.set_name("\u{1F600}".repeat(6).as_str()),
            Err(Error::NameTooLong)
        );
        mii.set_name("\u{30DE}\u{30EA}\u{30AA}").unwrap();
        assert_eq!(mii.name(), "\u{30DE}\u{30EA}\u{30AA}");
        assert_eq!(mii.set_name(""), Err(Error::NameEmpty));
        assert_eq!(mii.set_name("50%"), Err(Error::NameCharacter('%')));
        assert_eq!(
            mii.set_creator_name("a\\b"),
            Err(Error::NameCharacter('\\'))
        );
        mii.set_creator_name("").unwrap();
        assert_eq!(mii.creator_name(), "");
        assert_eq!(mii.name(), "\u{30DE}\u{30EA}\u{30AA}");
    }

    #[test]
    fn a_special_mii_must_be_local_only() {
        let mut mii = StoreData::new("Test").unwrap();
        assert_eq!(mii.validate(), Ok(()));
        mii.set_create_id([CREATE_ID_TEMPORARY, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(mii.validate(), Ok(()));
        mii.set_create_id([0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(mii.validate(), Err(Error::CreateId));
        mii.set(&field::LOCAL_ONLY, 1).unwrap();
        assert_eq!(mii.validate(), Ok(()));
    }
}
