//! Integer arithmetic, logic, shifts and comparisons. Parameters come in the
//! order of the assembler: the target register first.

use crate::{Cpu, host};

#[inline]
fn set_with_carry(cpu: &mut Cpu, t: usize, wide: u64, record: bool) {
    cpu.set_carry(wide >> 32 != 0);
    cpu.finish(t, wide as u32, record);
}

#[inline]
pub fn addi(cpu: &mut Cpu, t: usize, a: usize, immediate: i32) {
    cpu.finish(t, cpu.address(a, immediate), false);
}

#[inline]
pub fn addis(cpu: &mut Cpu, t: usize, a: usize, immediate: i32) {
    cpu.finish(t, cpu.address(a, immediate << 16), false);
}

#[inline]
pub fn addic(cpu: &mut Cpu, t: usize, a: usize, immediate: i32, record: bool) {
    let wide = u64::from(cpu.gpr[a]) + u64::from(immediate as u32);
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn subfic(cpu: &mut Cpu, t: usize, a: usize, immediate: i32) {
    let wide = u64::from(!cpu.gpr[a]) + u64::from(immediate as u32) + 1;
    set_with_carry(cpu, t, wide, false);
}

#[inline]
pub fn mulli(cpu: &mut Cpu, t: usize, a: usize, immediate: i32) {
    cpu.finish(t, cpu.gpr[a].wrapping_mul(immediate as u32), false);
}

#[inline]
pub fn add(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    cpu.finish(t, cpu.gpr[a].wrapping_add(cpu.gpr[b]), record);
}

#[inline]
pub fn addc(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let wide = u64::from(cpu.gpr[a]) + u64::from(cpu.gpr[b]);
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn adde(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let wide = u64::from(cpu.gpr[a]) + u64::from(cpu.gpr[b]) + u64::from(cpu.carry());
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn addze(cpu: &mut Cpu, t: usize, a: usize, overflow: bool, record: bool) {
    let (value, carry) = (cpu.gpr[a], cpu.carry());
    if overflow {
        cpu.set_overflow(carry && value == i32::MAX as u32);
    }
    set_with_carry(cpu, t, u64::from(value) + u64::from(carry), record);
}

#[inline]
pub fn subf(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    cpu.finish(t, cpu.gpr[b].wrapping_sub(cpu.gpr[a]), record);
}

#[inline]
pub fn subfc(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let wide = u64::from(cpu.gpr[b]) + u64::from(!cpu.gpr[a]) + 1;
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn subfe(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let wide = u64::from(cpu.gpr[b]) + u64::from(!cpu.gpr[a]) + u64::from(cpu.carry());
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn subfze(cpu: &mut Cpu, t: usize, a: usize, overflow: bool, record: bool) {
    let (value, carry) = (cpu.gpr[a], cpu.carry());
    if overflow {
        cpu.set_overflow(carry && value == i32::MIN as u32);
    }
    set_with_carry(cpu, t, u64::from(!value) + u64::from(carry), record);
}

#[inline]
pub fn subfme(cpu: &mut Cpu, t: usize, a: usize, overflow: bool, record: bool) {
    let (value, carry) = (cpu.gpr[a], cpu.carry());
    if overflow {
        cpu.set_overflow(!carry && value == i32::MAX as u32);
    }
    let wide = u64::from(!value) + u64::from(carry) + u64::from(u32::MAX);
    set_with_carry(cpu, t, wide, record);
}

#[inline]
pub fn neg(cpu: &mut Cpu, t: usize, a: usize, record: bool) {
    cpu.finish(t, cpu.gpr[a].wrapping_neg(), record);
}

#[inline]
pub fn mullw(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    cpu.finish(t, cpu.gpr[a].wrapping_mul(cpu.gpr[b]), record);
}

#[inline]
pub fn mulhw(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let product = i64::from(cpu.gpr[a] as i32) * i64::from(cpu.gpr[b] as i32);
    cpu.finish(t, (product >> 32) as u32, record);
}

#[inline]
pub fn mulhwu(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let product = u64::from(cpu.gpr[a]) * u64::from(cpu.gpr[b]);
    cpu.finish(t, (product >> 32) as u32, record);
}

/// Dividing by zero gives zero.
#[inline]
pub fn divw(cpu: &mut Cpu, t: usize, a: usize, b: usize, overflow: bool, record: bool) {
    let (dividend, divisor) = (cpu.gpr[a] as i32, cpu.gpr[b] as i32);
    if overflow {
        cpu.set_overflow(dividend.checked_div(divisor).is_none());
    }
    let quotient = match divisor {
        0 => 0,
        _ => dividend.wrapping_div(divisor),
    };
    cpu.finish(t, quotient as u32, record);
}

/// Dividing by zero gives zero.
#[inline]
pub fn divwu(cpu: &mut Cpu, t: usize, a: usize, b: usize, record: bool) {
    let quotient = cpu.gpr[a].checked_div(cpu.gpr[b]).unwrap_or(0);
    cpu.finish(t, quotient, record);
}

#[inline]
pub fn cmp(cpu: &mut Cpu, field: usize, a: usize, b: usize) {
    cpu.compare(field, cpu.gpr[a] as i32, cpu.gpr[b] as i32);
    cpu.next();
}

#[inline]
pub fn cmpl(cpu: &mut Cpu, field: usize, a: usize, b: usize) {
    cpu.compare(field, cpu.gpr[a], cpu.gpr[b]);
    cpu.next();
}

#[inline]
pub fn cmpi(cpu: &mut Cpu, field: usize, a: usize, immediate: i32) {
    cpu.compare(field, cpu.gpr[a] as i32, immediate);
    cpu.next();
}

#[inline]
pub fn cmpli(cpu: &mut Cpu, field: usize, a: usize, immediate: u32) {
    cpu.compare(field, cpu.gpr[a], immediate);
    cpu.next();
}

#[inline]
pub fn and_(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] & cpu.gpr[b], record);
}

#[inline]
pub fn andc(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] & !cpu.gpr[b], record);
}

#[inline]
pub fn or_(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] | cpu.gpr[b], record);
}

#[inline]
pub fn orc(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] | !cpu.gpr[b], record);
}

#[inline]
pub fn xor_(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] ^ cpu.gpr[b], record);
}

#[inline]
pub fn nor_(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    cpu.finish(a, !(cpu.gpr[s] | cpu.gpr[b]), record);
}

/// The upper half forms pass their immediate already shifted.
#[inline]
pub fn ori(cpu: &mut Cpu, a: usize, s: usize, immediate: u32) {
    cpu.finish(a, cpu.gpr[s] | immediate, false);
}

#[inline]
pub fn xori(cpu: &mut Cpu, a: usize, s: usize, immediate: u32) {
    cpu.finish(a, cpu.gpr[s] ^ immediate, false);
}

#[inline]
pub fn andi_dot(cpu: &mut Cpu, a: usize, s: usize, immediate: u32) {
    cpu.finish(a, cpu.gpr[s] & immediate, true);
}

#[inline]
pub fn extsb(cpu: &mut Cpu, a: usize, s: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] as i8 as u32, record);
}

#[inline]
pub fn extsh(cpu: &mut Cpu, a: usize, s: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s] as i16 as u32, record);
}

#[inline]
pub fn cntlzw(cpu: &mut Cpu, a: usize, s: usize, record: bool) {
    cpu.finish(a, cpu.gpr[s].leading_zeros(), record);
}

/// The bits from `first` to `last`, counted from the most significant, going
/// round the end when `first` comes after `last`.
#[inline]
fn mask(first: u32, last: u32) -> u32 {
    let (left, right) = (u32::MAX >> first, u32::MAX << (31 - last));
    if first <= last {
        left & right
    } else {
        left | right
    }
}

#[inline]
pub fn rlwinm(cpu: &mut Cpu, a: usize, s: usize, by: u32, first: u32, last: u32, record: bool) {
    cpu.finish(a, cpu.gpr[s].rotate_left(by) & mask(first, last), record);
}

#[inline]
pub fn rlwnm(cpu: &mut Cpu, a: usize, s: usize, b: usize, first: u32, last: u32, record: bool) {
    let by = cpu.gpr[b] & 31;
    rlwinm(cpu, a, s, by, first, last, record);
}

#[inline]
pub fn rlwimi(cpu: &mut Cpu, a: usize, s: usize, by: u32, first: u32, last: u32, record: bool) {
    let mask = mask(first, last);
    let value = (cpu.gpr[s].rotate_left(by) & mask) | (cpu.gpr[a] & !mask);
    cpu.finish(a, value, record);
}

#[inline]
pub fn slw(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    let value = cpu.gpr[s].checked_shl(cpu.gpr[b] & 63).unwrap_or(0);
    cpu.finish(a, value, record);
}

#[inline]
pub fn srw(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    let value = cpu.gpr[s].checked_shr(cpu.gpr[b] & 63).unwrap_or(0);
    cpu.finish(a, value, record);
}

/// Carries when a negative number loses set bits.
#[inline]
pub fn srawi(cpu: &mut Cpu, a: usize, s: usize, by: u32, record: bool) {
    let wide = i64::from(cpu.gpr[s] as i32);
    let shifted = wide >> by;
    cpu.set_carry(wide < 0 && shifted << by != wide);
    cpu.finish(a, shifted as u32, record);
}

#[inline]
pub fn sraw(cpu: &mut Cpu, a: usize, s: usize, b: usize, record: bool) {
    let by = (cpu.gpr[b] & 63).min(32);
    srawi(cpu, a, s, by, record);
}

#[inline]
pub fn mfcr(cpu: &mut Cpu, t: usize) {
    let value = cpu
        .cr
        .iter()
        .fold(0, |value, &field| value << 4 | u32::from(field));
    cpu.finish(t, value, false);
}

const LINK_REGISTER: u32 = 8;
const COUNT_REGISTER: u32 = 9;

#[inline]
pub fn mfspr(cpu: &mut Cpu, t: usize, register: u32) {
    let value = match register {
        LINK_REGISTER => cpu.lr,
        COUNT_REGISTER => cpu.ctr,
        _ => host::refuse(cpu, c"unsupported SPR"),
    };
    cpu.finish(t, value, false);
}

/// The registers from 898 to 901 set how paired singles are packed, which the
/// load and store functions already know.
#[inline]
pub fn mtspr(cpu: &mut Cpu, s: usize, register: u32) {
    match register {
        LINK_REGISTER => cpu.lr = cpu.gpr[s],
        COUNT_REGISTER => cpu.ctr = cpu.gpr[s],
        898..=901 => {}
        _ => host::refuse(cpu, c"unsupported SPR"),
    }
    cpu.next();
}
