//! Values partway between those of two frames.

/// Neither a small integer nor a pattern of bits that is no number.
fn is_number(bits: u32) -> bool {
    let size = bits & 0x7FFF_FFFF;
    (size == 0) | ((size >= f32::MIN_POSITIVE.to_bits()) & (size < f32::INFINITY.to_bits()))
}

/// A coordinate that scrolls starts over at one.
fn starts_over(from: f32, to: f32) -> bool {
    let inside = |value: f32| (0.0..=1.0).contains(&value);
    inside(from) & inside(to) & ((to - from).abs() > 0.5)
}

fn mask(chosen: bool) -> u32 {
    0u32.wrapping_sub(chosen.into())
}

/// Has no branches, so that the compiler can blend several words at once.
fn blend_word(from: u32, to: u32, part: f32) -> u32 {
    // Small integers would be denormal floats, which are very slow to work with.
    let numbers = mask(is_number(from) & is_number(to));
    let (a, b) = (f32::from_bits(from & numbers), f32::from_bits(to & numbers));
    let blends = numbers & mask((from != to) & !starts_over(a, b));
    let blended = (a + (b - a) * part).to_bits();
    (blended & blends) | (to & !blends)
}

/// Writes little-endian floats that are `part` of the way from one to the
/// other. What is no float is taken from `to`. Both have the same length.
pub fn blend(from: &[u8], to: &[u8], part: f32, out: &mut Vec<u8>) {
    let (from, to) = (from.as_chunks::<4>().0, to.as_chunks::<4>().0);
    out.resize(from.len().min(to.len()) * 4, 0);
    for ((out, a), b) in out.as_chunks_mut::<4>().0.iter_mut().zip(from).zip(to) {
        *out = blend_word(u32::from_le_bytes(*a), u32::from_le_bytes(*b), part).to_le_bytes();
    }
}

/// How far the numbers of two lists are from each other.
pub fn distance(from: &[u8], to: &[u8]) -> f32 {
    let (from, to) = (from.as_chunks::<4>().0, to.as_chunks::<4>().0);
    let apart = |(a, b): (&[u8; 4], &[u8; 4])| {
        let (a, b) = (u32::from_le_bytes(*a), u32::from_le_bytes(*b));
        let numbers = mask(is_number(a) & is_number(b));
        (f32::from_bits(a & numbers) - f32::from_bits(b & numbers)).abs()
    };
    from.iter().zip(to).map(apart).sum()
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
    fn distance_adds_up_numbers_only() {
        let bytes = |words: [u32; 3]| words.map(u32::to_le_bytes).concat();
        let from = bytes([1.0f32.to_bits(), 2.0f32.to_bits(), 3]);
        let to = bytes([4.0f32.to_bits(), 1.0f32.to_bits(), 9]);
        assert_eq!(distance(&from, &to), 4.0);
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
