//! A map from addresses of the title that is quick to ask: every call of an
//! import does.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub type AddressMap<T> = HashMap<u32, T, BuildHasherDefault<AddressHasher>>;

/// Addresses are multiples of four that lie close together, so one
/// multiplication spreads them well enough.
#[derive(Default)]
pub struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(byte.into());
        }
    }

    fn write_u32(&mut self, address: u32) {
        let mixed = (self.0 ^ u64::from(address)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = mixed ^ mixed >> 32;
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_told_apart() {
        let addresses = (0xC000_0000..0xC000_4000).step_by(4);
        let map: AddressMap<u32> = addresses.clone().map(|at| (at, at / 4)).collect();
        assert!(addresses.clone().all(|at| map[&at] == at / 4));
        assert!(!map.contains_key(&0xC000_4000));
    }

    #[test]
    fn hashes_differ_where_the_table_looks() {
        let hash = |address| {
            let mut hasher = AddressHasher::default();
            hasher.write_u32(address);
            hasher.finish()
        };
        let mut low: Vec<_> = (0..256).map(|index| hash(index * 8) % 1024).collect();
        low.sort_unstable();
        low.dedup();
        assert!(low.len() > 200, "{}", low.len());
    }
}
