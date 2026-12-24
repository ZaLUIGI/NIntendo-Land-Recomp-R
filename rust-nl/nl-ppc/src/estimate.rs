//! The estimates of reciprocals and square roots that the console's processor
//! gives: a straight line between the points of a table.

const FRACTION_BITS: u32 = 52;
const FRACTION: u64 = (1 << FRACTION_BITS) - 1;
const EXPONENT_MAX: i64 = 0x7FF;
const QUIET: u64 = 1 << 51;

/// The start and slope of each part of the curve.
type Table = [(i32, i32); 32];

static SQUARE_ROOT: Table = [
    (0x1a7e800, -0x568),
    (0x17cb800, -0x4f3),
    (0x1552800, -0x48d),
    (0x130c000, -0x435),
    (0x10f2000, -0x3e7),
    (0x0eff000, -0x3a2),
    (0x0d2e000, -0x365),
    (0x0b7c000, -0x32e),
    (0x09e5000, -0x2fc),
    (0x0867000, -0x2d0),
    (0x06ff000, -0x2a8),
    (0x05ab800, -0x283),
    (0x046a000, -0x261),
    (0x0339800, -0x243),
    (0x0218800, -0x226),
    (0x0105800, -0x20b),
    (0x3ffa000, -0x7a4),
    (0x3c29000, -0x700),
    (0x38aa000, -0x670),
    (0x3572000, -0x5f2),
    (0x3279000, -0x584),
    (0x2fb7000, -0x524),
    (0x2d26000, -0x4cc),
    (0x2ac0000, -0x47e),
    (0x2881000, -0x43a),
    (0x2665000, -0x3fa),
    (0x2468000, -0x3c2),
    (0x2287000, -0x38e),
    (0x20c1000, -0x35e),
    (0x1f12000, -0x332),
    (0x1d79000, -0x30a),
    (0x1bf4000, -0x2e6),
];

static RECIPROCAL: Table = [
    (0x7ff800, 0x3e1),
    (0x783800, 0x3a7),
    (0x70ea00, 0x371),
    (0x6a0800, 0x340),
    (0x638800, 0x313),
    (0x5d6200, 0x2ea),
    (0x579000, 0x2c4),
    (0x520800, 0x2a0),
    (0x4cc800, 0x27f),
    (0x47ca00, 0x261),
    (0x430800, 0x245),
    (0x3e8000, 0x22a),
    (0x3a2c00, 0x212),
    (0x360800, 0x1fb),
    (0x321400, 0x1e5),
    (0x2e4a00, 0x1d1),
    (0x2aa800, 0x1be),
    (0x272c00, 0x1ac),
    (0x23d600, 0x19b),
    (0x209e00, 0x18b),
    (0x1d8800, 0x17c),
    (0x1a9000, 0x16e),
    (0x17ae00, 0x15b),
    (0x14f800, 0x15b),
    (0x124400, 0x143),
    (0x0fbe00, 0x143),
    (0x0d3800, 0x12d),
    (0x0ade00, 0x12d),
    (0x088400, 0x11a),
    (0x065000, 0x11a),
    (0x041c00, 0x108),
    (0x020c00, 0x106),
];

#[inline]
fn split(value: f64) -> (i64, u64) {
    let bits = value.to_bits();
    let exponent = (bits >> FRACTION_BITS) as i64 & EXPONENT_MAX;
    (exponent, bits & FRACTION)
}

/// About one over the square root of `value`.
#[inline]
pub fn inverse_square_root(value: f64) -> f64 {
    let (mut exponent, mut fraction) = split(value);
    if value == 0.0 {
        return f64::INFINITY.copysign(value);
    }
    if exponent == EXPONENT_MAX && fraction != 0 {
        return f64::from_bits(value.to_bits() | QUIET);
    }
    if value < 0.0 {
        return f64::NAN;
    }
    if exponent == EXPONENT_MAX {
        return 0.0;
    }
    if exponent == 0 {
        let shift = fraction.leading_zeros() - (63 - FRACTION_BITS);
        fraction = fraction << shift & FRACTION;
        exponent = 1 - i64::from(shift);
    }
    let odd = exponent as u64 & 1;
    let index = (odd << FRACTION_BITS | fraction) >> 37;
    let (start, slope) = SQUARE_ROOT[index as usize / 2048];
    let estimate = (start + slope * (index as i32 % 2048)) as u64;
    let exponent = (3 * 0x3FF - 1 - exponent) as u64 >> 1;
    f64::from_bits(exponent << FRACTION_BITS | estimate << 26)
}

/// About one over `value`, in single precision.
#[inline]
pub fn reciprocal(value: f64) -> f64 {
    const LARGEST_RESULT_BELOW: i64 = 895;
    const ZERO_RESULT_FROM: i64 = 1149;

    let (exponent, fraction) = split(value);
    if value == 0.0 {
        return f64::INFINITY.copysign(value);
    }
    if value.is_nan() {
        return f64::from_bits(value.to_bits() | QUIET);
    }
    if exponent < LARGEST_RESULT_BELOW {
        return f64::from(f32::MAX).copysign(value);
    }
    if exponent >= ZERO_RESULT_FROM {
        return 0f64.copysign(value);
    }
    let index = fraction >> 37;
    let (start, slope) = RECIPROCAL[index as usize / 1024];
    let estimate = (start - (slope * (index as i32 % 1024) + 1) / 2) as u64;
    let exponent = (0x7FD - exponent) as u64;
    f64::from_bits(exponent << FRACTION_BITS | estimate << 29).copysign(value)
}
