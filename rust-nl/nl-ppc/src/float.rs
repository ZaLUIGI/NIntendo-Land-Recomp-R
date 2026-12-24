//! Floating-point arithmetic. Parameters come in the order of the assembler:
//! the target register first.

use crate::Cpu;
use crate::estimate::{inverse_square_root, reciprocal};

const SIGN: u64 = 1 << 63;

/// The double with the value of a single, which keeps the bits of a value that
/// is not a number.
#[inline]
pub(crate) fn widen(word: u32) -> u64 {
    let sign = u64::from(word >> 31) << 63;
    let exponent = u64::from(word >> 23) & 0xFF;
    let fraction = u64::from(word & 0x007F_FFFF);
    let (exponent, fraction) = match (exponent, fraction) {
        (0, 0) => (0, 0),
        (0, _) => {
            let shift = fraction.leading_zeros() - 40;
            (
                1023 - 126 - u64::from(shift),
                fraction << shift & 0x007F_FFFF,
            )
        }
        (0xFF, _) => (0x7FF, fraction),
        _ => (exponent + (1023 - 127), fraction),
    };
    sign | exponent << 52 | fraction << 29
}

/// The single that a store writes, which cuts off what does not fit.
#[inline]
pub(crate) fn narrow(bits: u64) -> u32 {
    const SMALLEST_NORMAL: u32 = 897;
    const SMALLEST_DENORMAL: u32 = 874;

    let exponent = (bits >> 52) as u32 & 0x7FF;
    let high = (bits >> 32) as u32;
    if (SMALLEST_DENORMAL..SMALLEST_NORMAL).contains(&exponent) {
        let fraction = 0x8000_0000 | ((bits & 0x000F_FFFF_FFFF_FFFF) >> 21) as u32;
        return (high & 0x8000_0000) | (fraction >> (SMALLEST_NORMAL + 8 - exponent));
    }
    (high & 0xC000_0000) | ((bits >> 29) as u32 & 0x3FFF_FFFF)
}

/// The second factor of a single-precision product, which the console's
/// processor rounds to 25 bits first.
#[inline]
pub(crate) fn factor(bits: u64) -> f64 {
    const KEPT: u64 = 0xFFFF_FFFF_F800_0000;
    const ROUNDING_BIT: u64 = 0x0800_0000;

    f64::from_bits((bits & KEPT).wrapping_add(bits & ROUNDING_BIT))
}

macro_rules! double {
    ($name:ident, $operator:tt) => {
        #[inline]
        pub fn $name(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
            cpu.set_double(t, cpu.double(a) $operator cpu.double(b));
            cpu.next();
        }
    };
}

macro_rules! single {
    ($name:ident, $operator:tt) => {
        #[inline]
        pub fn $name(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
            cpu.set_single(t, cpu.double(a) $operator cpu.double(b));
            cpu.next();
        }
    };
}

double!(fadd, +);
double!(fsub, -);
double!(fmul, *);
double!(fdiv, /);
single!(fadds, +);
single!(fsubs, -);
single!(fdivs, /);

#[inline]
pub fn fmuls(cpu: &mut Cpu, t: usize, a: usize, c: usize) {
    cpu.set_single(t, cpu.double(a) * factor(cpu.fpr[c][0]));
    cpu.next();
}

#[inline]
pub fn fmadd(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    cpu.set_double(t, cpu.double(a).mul_add(cpu.double(c), cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fmsub(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    cpu.set_double(t, cpu.double(a).mul_add(cpu.double(c), -cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fnmsub(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    cpu.set_double(t, -cpu.double(a).mul_add(cpu.double(c), -cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fmadds(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    let factor = factor(cpu.fpr[c][0]);
    cpu.set_single(t, cpu.double(a).mul_add(factor, cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fmsubs(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    let factor = factor(cpu.fpr[c][0]);
    cpu.set_single(t, cpu.double(a).mul_add(factor, -cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fnmsubs(cpu: &mut Cpu, t: usize, a: usize, b: usize, c: usize) {
    let factor = factor(cpu.fpr[c][0]);
    cpu.set_single(t, -cpu.double(a).mul_add(factor, -cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn frsp(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.set_single(t, cpu.double(b));
    cpu.next();
}

#[inline]
pub fn fres(cpu: &mut Cpu, t: usize, b: usize) {
    let bits = reciprocal(cpu.double(b)).to_bits();
    cpu.fpr[t] = [bits, bits];
    cpu.next();
}

#[inline]
pub fn frsqrte(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.set_double(t, inverse_square_root(cpu.double(b)));
    cpu.next();
}

#[inline]
pub fn fmr(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.fpr[t][0] = cpu.fpr[b][0];
    cpu.next();
}

#[inline]
pub fn fneg(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.fpr[t][0] = cpu.fpr[b][0] ^ SIGN;
    cpu.next();
}

#[inline]
pub fn fabs(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.fpr[t][0] = cpu.fpr[b][0] & !SIGN;
    cpu.next();
}

#[inline]
pub fn fnabs(cpu: &mut Cpu, t: usize, b: usize) {
    cpu.fpr[t][0] = cpu.fpr[b][0] | SIGN;
    cpu.next();
}

#[inline]
pub fn fcmpu(cpu: &mut Cpu, field: usize, a: usize, b: usize) {
    cpu.compare_floats(field, cpu.double(a), cpu.double(b));
    cpu.next();
}

#[inline]
pub fn fsel(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let chosen = if cpu.double(a) >= 0.0 { c } else { b };
    cpu.fpr[t][0] = cpu.fpr[chosen][0];
    cpu.next();
}

/// Leaves a whole number in the low half of a register, as the console does.
#[inline]
fn set_integer(cpu: &mut Cpu, t: usize, source: f64, rounded: f64) {
    const HIGH_HALF: u64 = 0xFFF8_0000_0000_0000;
    const FROM_NEGATIVE_ZERO: u64 = 1 << 32;

    let integer = if rounded.is_nan() {
        i32::MIN
    } else {
        rounded as i32
    };
    let sign = if integer == 0 && source.is_sign_negative() {
        FROM_NEGATIVE_ZERO
    } else {
        0
    };
    cpu.fpr[t][0] = HIGH_HALF | sign | u64::from(integer as u32);
}

/// Rounds the way the status register asks for.
#[inline]
pub fn fctiw(cpu: &mut Cpu, t: usize, b: usize) {
    let value = cpu.double(b);
    let rounded = match cpu.fpscr & 3 {
        0 => value.round_ties_even(),
        1 => value.trunc(),
        2 => value.ceil(),
        _ => value.floor(),
    };
    set_integer(cpu, t, value, rounded);
    cpu.next();
}

#[inline]
pub fn fctiwz(cpu: &mut Cpu, t: usize, b: usize) {
    let value = cpu.double(b);
    set_integer(cpu, t, value, value.trunc());
    cpu.next();
}
