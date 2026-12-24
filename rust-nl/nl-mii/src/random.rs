//! Makes a new Mii from a seed. Feature types and colours are drawn at random;
//! sizes and positions stay at their defaults so the face keeps its
//! proportions.

use crate::store_data::{
    AUTHOR_ID_SIZE, CREATE_ID_NORMAL, CREATE_ID_SIZE, Error, Field, StoreData, field,
};

const DRAWN_FIELDS: [&Field; 14] = [
    &field::GENDER,
    &field::FAVORITE_COLOR,
    &field::FACE_TYPE,
    &field::FACE_COLOR,
    &field::HAIR_TYPE,
    &field::HAIR_COLOR,
    &field::HAIR_FLIP,
    &field::EYE_TYPE,
    &field::EYE_COLOR,
    &field::EYEBROW_TYPE,
    &field::NOSE_TYPE,
    &field::MOUTH_TYPE,
    &field::MOUTH_COLOR,
    &field::GLASS_COLOR,
];

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn between(&mut self, low: u8, high: u8) -> u8 {
        low + (self.next() % (u64::from(high - low) + 1)) as u8
    }

    fn one_in(&mut self, count: u64) -> bool {
        self.next().is_multiple_of(count)
    }
}

/// The same seed and name always give the same Mii, so a seed is enough to
/// recreate one on another machine.
pub fn random_mii(seed: u64, name: &str) -> Result<StoreData, Error> {
    let mut rng = SplitMix64(seed);
    let mut mii = StoreData::new(name)?;
    for field in DRAWN_FIELDS {
        mii.set(field, rng.between(field.min, field.max))?;
    }
    // Hair, eyebrows and beard in three unrelated colours rarely look right.
    let hair_color = mii.get(&field::HAIR_COLOR);
    mii.set(&field::EYEBROW_COLOR, hair_color)?;
    mii.set(&field::BEARD_COLOR, hair_color)?;

    if rng.one_in(4) {
        mii.set(&field::GLASS_TYPE, rng.between(1, field::GLASS_TYPE.max))?;
    }
    if mii.get(&field::GENDER) == 0 && rng.one_in(4) {
        mii.set(&field::BEARD_TYPE, rng.between(0, field::BEARD_TYPE.max))?;
        mii.set(
            &field::MUSTACHE_TYPE,
            rng.between(0, field::MUSTACHE_TYPE.max),
        )?;
    }
    if rng.one_in(10) {
        mii.set(&field::MOLE_TYPE, 1)?;
    }
    mii.set(&field::HEIGHT, rng.between(32, 96))?;
    mii.set(&field::BUILD, rng.between(32, 96))?;

    let mut author_id = [0; AUTHOR_ID_SIZE];
    author_id.copy_from_slice(&rng.next().to_le_bytes());
    mii.set_author_id(author_id);

    let mut create_id = [0; CREATE_ID_SIZE];
    create_id[..8].copy_from_slice(&rng.next().to_le_bytes());
    create_id[8..].copy_from_slice(&rng.next().to_le_bytes()[..2]);
    // The high four bits are flags; only "normal" may be set on a new Mii.
    create_id[0] = (create_id[0] & 0x0F) | CREATE_ID_NORMAL;
    mii.set_create_id(create_id);
    Ok(mii)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_always_gives_the_same_mii() {
        let first = random_mii(42, "Guest").unwrap();
        assert_eq!(first, random_mii(42, "Guest").unwrap());
        assert_ne!(first, random_mii(43, "Guest").unwrap());
    }

    #[test]
    fn every_generated_mii_is_valid() {
        for seed in 0..2000 {
            let mii = random_mii(seed, "Guest").unwrap();
            assert_eq!(mii.validate(), Ok(()), "seed {seed}");
            assert_eq!(mii.create_id()[0] & 0xF0, CREATE_ID_NORMAL, "seed {seed}");
            assert_eq!(StoreData::from_bytes(mii.as_bytes()), Ok(mii));
        }
    }

    #[test]
    fn seeds_spread_over_the_feature_ranges() {
        let miis: Vec<StoreData> = (0..2000)
            .map(|seed| random_mii(seed, "Guest").unwrap())
            .collect();
        for field in DRAWN_FIELDS {
            let low = miis.iter().map(|mii| mii.get(field)).min();
            let high = miis.iter().map(|mii| mii.get(field)).max();
            assert_eq!(
                (low, high),
                (Some(field.min), Some(field.max)),
                "{}",
                field.name
            );
        }
        assert!(miis.iter().any(|mii| mii.get(&field::GLASS_TYPE) != 0));
        assert!(miis.iter().any(|mii| mii.get(&field::GLASS_TYPE) == 0));
    }
}
