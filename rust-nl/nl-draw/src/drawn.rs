//! Notices when the game loads something into memory it had drawn into.

use nl_guest::Memory;
use nl_render::FastMap;
use nl_render::api::NlImage;

const SAMPLES: u32 = 128;
const SAMPLE_BYTES: u32 = 8;

/// The game's memory under the pictures it draws. Those live on the GPU and
/// leave memory alone, so memory that changes holds something new.
#[derive(Default)]
pub struct DrawnMemory {
    places: FastMap<u32, Place>,
}

struct Place {
    length: u32,
    /// When it was last looked at.
    frame: u64,
    samples: [u64; SAMPLES as usize],
}

impl DrawnMemory {
    pub fn note(&mut self, frame: u64, memory: &dyn Memory, image: &NlImage) {
        let known = self.places.get(&image.address);
        if known.is_some_and(|place| place.frame == frame) {
            return;
        }
        // No format has less than a byte for a pixel.
        let length = image.width.saturating_mul(image.height);
        let place = Place {
            length,
            frame,
            samples: sample(memory, image.address, length),
        };
        self.places.insert(image.address, place);
    }

    /// Whether the game has filled this place since it drew there.
    pub fn is_replaced(&mut self, frame: u64, memory: &dyn Memory, address: u32) -> bool {
        let Some(place) = self.places.get_mut(&address) else {
            return false;
        };
        if place.frame == frame {
            return false;
        }
        place.frame = frame;
        let replaced = sample(memory, address, place.length) != place.samples;
        if replaced {
            self.places.remove(&address);
        }
        replaced
    }
}

/// Words spread evenly over the place; those out of reach count as zero.
fn sample(memory: &dyn Memory, address: u32, length: u32) -> [u64; SAMPLES as usize] {
    let step = (length / SAMPLES).max(SAMPLE_BYTES) & !(SAMPLE_BYTES - 1);
    let mut samples = [0; SAMPLES as usize];
    for (at, sample) in (0..length).step_by(step as usize).zip(&mut samples) {
        let mut bytes = [0; SAMPLE_BYTES as usize];
        if memory.read(address.wrapping_add(at), &mut bytes).is_ok() {
            *sample = u64::from_ne_bytes(bytes);
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    fn picture() -> NlImage {
        NlImage {
            address: BASE,
            mip: 0,
            slice: 0,
            format: 0x1A,
            width: 32,
            height: 32,
            bound: true,
            depth: false,
        }
    }

    #[test]
    fn a_picture_is_replaced_once_its_memory_changes() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut drawn = DrawnMemory::default();
        drawn.note(1, &ram, &picture());
        assert!(!drawn.is_replaced(2, &ram, BASE));
        ram.write(BASE + 0x200, &[1; 0x100]).unwrap();
        assert!(drawn.is_replaced(3, &ram, BASE));
        assert!(!drawn.is_replaced(4, &ram, BASE));
    }

    #[test]
    fn drawing_again_makes_a_new_picture() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut drawn = DrawnMemory::default();
        drawn.note(1, &ram, &picture());
        ram.write(BASE, &[1; 0x400]).unwrap();
        drawn.note(2, &ram, &picture());
        assert!(!drawn.is_replaced(2, &ram, BASE));
        assert!(!drawn.is_replaced(3, &ram, BASE));
    }

    #[test]
    fn memory_next_to_a_picture_does_not_matter() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut drawn = DrawnMemory::default();
        drawn.note(1, &ram, &picture());
        ram.write(BASE + 0x400, &[1; 0x100]).unwrap();
        assert!(!drawn.is_replaced(2, &ram, BASE));
        assert!(!drawn.is_replaced(2, &ram, BASE + 0x400));
    }
}
