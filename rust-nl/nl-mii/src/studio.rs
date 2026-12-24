//! Mii Studio codes: the hex string the Mii Studio web editor puts in its
//! links. A code carries the 46 appearance values and nothing else, so the
//! name comes from the caller and the ids are left empty.

use crate::store_data::{Error, Field, StoreData, field};

/// The order the values appear in a code.
const CODE_FIELDS: [&Field; 46] = [
    &field::BEARD_COLOR,
    &field::BEARD_TYPE,
    &field::BUILD,
    &field::EYE_ASPECT,
    &field::EYE_COLOR,
    &field::EYE_ROTATE,
    &field::EYE_SCALE,
    &field::EYE_TYPE,
    &field::EYE_X,
    &field::EYE_Y,
    &field::EYEBROW_ASPECT,
    &field::EYEBROW_COLOR,
    &field::EYEBROW_ROTATE,
    &field::EYEBROW_SCALE,
    &field::EYEBROW_TYPE,
    &field::EYEBROW_X,
    &field::EYEBROW_Y,
    &field::FACE_COLOR,
    &field::FACE_MAKEUP,
    &field::FACE_TYPE,
    &field::FACE_LINE,
    &field::FAVORITE_COLOR,
    &field::GENDER,
    &field::GLASS_COLOR,
    &field::GLASS_SCALE,
    &field::GLASS_TYPE,
    &field::GLASS_Y,
    &field::HAIR_COLOR,
    &field::HAIR_FLIP,
    &field::HAIR_TYPE,
    &field::HEIGHT,
    &field::MOLE_SCALE,
    &field::MOLE_TYPE,
    &field::MOLE_X,
    &field::MOLE_Y,
    &field::MOUTH_ASPECT,
    &field::MOUTH_COLOR,
    &field::MOUTH_SCALE,
    &field::MOUTH_TYPE,
    &field::MOUTH_Y,
    &field::MUSTACHE_SCALE,
    &field::MUSTACHE_TYPE,
    &field::MUSTACHE_Y,
    &field::NOSE_SCALE,
    &field::NOSE_TYPE,
    &field::NOSE_Y,
];

/// Builds a Mii from a code, either as the editor writes it (94 hex digits)
/// or with the scrambling already removed (92).
pub fn from_studio_code(code: &str, name: &str) -> Result<StoreData, Error> {
    let bytes = parse_hex(code.trim()).ok_or(Error::Code)?;
    let values: Vec<u8> = match bytes.len() {
        46 => bytes,
        // Each byte is scrambled with the one before it; the first is a seed.
        47 => bytes
            .windows(2)
            .map(|pair| pair[1].wrapping_sub(7) ^ pair[0])
            .collect(),
        _ => return Err(Error::Code),
    };
    let mut mii = StoreData::new(name)?;
    for (field, &value) in CODE_FIELDS.iter().zip(&values) {
        let converted = console_value(field, value).ok_or(Error::OutOfRange {
            field: field.name,
            value,
        })?;
        mii.set(field, converted)?;
    }
    Ok(mii)
}

fn parse_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|start| u8::from_str_radix(&text[start..start + 2], 16).ok())
        .collect()
}

/// The editor numbers every colour in one shared palette; the console numbers
/// each feature's colours from zero. A colour the console lacks gives `None`.
fn console_value(field: &Field, value: u8) -> Option<u8> {
    if *field == field::EYE_COLOR {
        value.checked_sub(8)
    } else if *field == field::GLASS_COLOR {
        match value {
            8 => Some(0),
            14..=18 => Some(value - 13),
            _ => None,
        }
    } else if *field == field::MOUTH_COLOR {
        match value {
            19..=22 => Some(value - 19),
            0 => Some(4),
            _ => None,
        }
    } else if [field::HAIR_COLOR, field::EYEBROW_COLOR, field::BEARD_COLOR].contains(field) {
        Some(if value == 8 { 0 } else { value })
    } else {
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random_mii;

    fn editor_value(field: &Field, value: u8) -> u8 {
        if *field == field::EYE_COLOR {
            value + 8
        } else if *field == field::GLASS_COLOR {
            if value == 0 { 8 } else { value + 13 }
        } else if *field == field::MOUTH_COLOR {
            if value < 4 { value + 19 } else { 0 }
        } else if [field::HAIR_COLOR, field::EYEBROW_COLOR, field::BEARD_COLOR].contains(field)
            && value == 0
        {
            8
        } else {
            value
        }
    }

    fn plain_values(mii: &StoreData) -> Vec<u8> {
        CODE_FIELDS
            .iter()
            .map(|field| editor_value(field, mii.get(field)))
            .collect()
    }

    fn scrambled(values: &[u8], seed: u8) -> Vec<u8> {
        let mut bytes = vec![seed];
        for &value in values {
            let previous = *bytes.last().unwrap();
            bytes.push((value ^ previous).wrapping_add(7));
        }
        bytes
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn reads_values_in_code_order() {
        let mut values = plain_values(&StoreData::new("Test").unwrap());
        values[2] = 100;
        values[4] = 11;
        values[23] = 16;
        values[29] = 77;
        values[36] = 21;
        values[45] = 5;
        let mii = from_studio_code(&hex(&values), "Test").unwrap();
        assert_eq!(mii.name(), "Test");
        assert_eq!(mii.get(&field::BUILD), 100);
        assert_eq!(mii.get(&field::EYE_COLOR), 3);
        assert_eq!(mii.get(&field::GLASS_COLOR), 3);
        assert_eq!(mii.get(&field::HAIR_TYPE), 77);
        assert_eq!(mii.get(&field::MOUTH_COLOR), 2);
        assert_eq!(mii.get(&field::NOSE_Y), 5);
        assert_eq!(mii.validate(), Ok(()));
    }

    #[test]
    fn scrambled_and_plain_codes_give_the_same_mii() {
        for seed in 0..50u64 {
            let original = random_mii(seed, "Test").unwrap();
            let values = plain_values(&original);
            let plain = from_studio_code(&hex(&values), "Test").unwrap();
            let code = hex(&scrambled(&values, seed as u8 * 5));
            assert_eq!(code.len(), 94);
            assert_eq!(
                from_studio_code(&code, "Test").unwrap(),
                plain,
                "seed {seed}"
            );
            for field in CODE_FIELDS {
                assert_eq!(plain.get(field), original.get(field), "{}", field.name);
            }
        }
    }

    #[test]
    fn accepts_upper_case_and_surrounding_space() {
        let values = plain_values(&StoreData::new("Test").unwrap());
        let code = format!("  {}\n", hex(&values).to_uppercase());
        assert!(from_studio_code(&code, "Test").is_ok());
    }

    #[test]
    fn rejects_a_colour_the_console_lacks() {
        let mut values = plain_values(&StoreData::new("Test").unwrap());
        values[27] = 50;
        assert_eq!(
            from_studio_code(&hex(&values), "Test"),
            Err(Error::OutOfRange {
                field: "hair_color",
                value: 50
            })
        );
        values[27] = 1;
        values[4] = 3;
        assert_eq!(
            from_studio_code(&hex(&values), "Test"),
            Err(Error::OutOfRange {
                field: "eye_color",
                value: 3
            })
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_code() {
        for text in [
            "",
            "zz",
            "abc",
            "00112233",
            &"+f".repeat(46),
            &"00".repeat(48),
        ] {
            assert_eq!(from_studio_code(text, "Test"), Err(Error::Code), "{text:?}");
        }
    }
}
