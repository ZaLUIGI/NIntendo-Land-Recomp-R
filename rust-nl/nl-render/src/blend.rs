//! Values partway between those of two frames.

/// Neither a small integer nor a pattern of bits that is no number.
fn is_number(value: f32) -> bool {
    value.is_normal() || value == 0.0
}

/// A coordinate that scrolls starts over at one.
fn starts_over(from: f32, to: f32) -> bool {
    let range = 0.0..=1.0;
    range.contains(&from) && range.contains(&to) && (to - from).abs() > 0.5
}

fn blend_word(from: u32, to: u32, part: f32) -> u32 {
    let (a, b) = (f32::from_bits(from), f32::from_bits(to));
    if from == to || !is_number(a) || !is_number(b) || starts_over(a, b) {
        return to;
    }
    (a + (b - a) * part).to_bits()
}

/// Writes little-endian floats that are `part` of the way from one to the
/// other. What is no float is taken from `to`. Both have the same length.
pub fn blend(from: &[u8], to: &[u8], part: f32, out: &mut Vec<u8>) {
    out.clear();
    out.reserve(to.len());
    let words = from.as_chunks::<4>().0.iter().zip(to.as_chunks::<4>().0);
    out.extend(words.flat_map(|(a, b)| {
        blend_word(u32::from_le_bytes(*a), u32::from_le_bytes(*b), part).to_le_bytes()
    }));
}

/// Whether these are texture coordinates that went to another part of the
/// texture, as those of a digit do when it counts on.
pub fn picks_another(from: &[u8], to: &[u8]) -> bool {
    const FARTHEST_SCROLL: f32 = 1.0 / 128.0;
    let float = |word: &[u8; 4]| f32::from_le_bytes(*word);
    let from = from.as_chunks::<4>().0.iter().map(float);
    let to = to.as_chunks::<4>().0.iter().map(float);
    let range = 0.0..=1.0;
    let mut farthest = 0.0_f32;
    for (a, b) in from.zip(to).filter(|(a, b)| a != b) {
        if !range.contains(&a) || !range.contains(&b) {
            return false;
        }
        farthest = farthest.max((b - a).abs());
    }
    farthest > FARTHEST_SCROLL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half(from: u32, to: u32) -> u32 {
        let mut out = Vec::new();
        blend(&from.to_le_bytes(), &to.to_le_bytes(), 0.5, &mut out);
        u32::from_le_bytes(out.try_into().unwrap())
    }

    fn half_of(from: f32, to: f32) -> f32 {
        f32::from_bits(half(from.to_bits(), to.to_bits()))
    }

    #[test]
    fn floats_meet_in_the_middle() {
        assert_eq!(half_of(1.0, 3.0), 2.0);
        assert_eq!(half_of(-0.5, 0.5), 0.0);
        assert_eq!(half_of(0.0, 0.25), 0.125);
    }

    #[test]
    fn what_is_no_float_is_the_new_one() {
        assert_eq!(half(3, 9), 9);
        assert_eq!(half(1.0f32.to_bits(), 0xFFFF_FFFF), 0xFFFF_FFFF);
    }

    #[test]
    fn only_far_coordinates_are_another_picture() {
        let bytes = |values: [f32; 2]| values.map(f32::to_le_bytes).concat();
        let picks = |from, to| picks_another(&bytes(from), &bytes(to));
        assert!(picks([0.25, 0.5], [0.375, 0.5]));
        assert!(!picks([0.25, 0.5], [0.255, 0.5]));
        assert!(!picks([20.0, 0.5], [30.0, 0.5]));
        assert!(picks([0.25, -1.0], [0.375, -1.0]));
    }

    #[test]
    fn a_scroll_that_starts_over_does_not_run_back() {
        assert_eq!(half_of(0.98, 0.02), 0.02);
    }
}
