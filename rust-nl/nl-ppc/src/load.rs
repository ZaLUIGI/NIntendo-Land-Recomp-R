//! Loads. The update forms (`u`) also leave the address in register `a`, and
//! the indexed forms (`x`) take the offset from register `b`.

use crate::float::widen;
use crate::{Access, Cpu, Ram, host};

/// Unwinds for update forms that have no register to update.
#[inline]
pub(crate) fn check_update(cpu: &Cpu, a: usize, loaded: Option<usize>) {
    if a == 0 || loaded == Some(a) {
        host::refuse(cpu, c"reserved update form");
    }
}

#[inline]
pub(crate) fn check_aligned(cpu: &Cpu, address: u32, access: Access) {
    if !address.is_multiple_of(4) {
        host::fault(c"unaligned guest access", address, 4, cpu.pc, access);
    }
}

macro_rules! load {
    ($plain:ident, $update:ident, $indexed:ident, $update_indexed:ident,
     $read:ident, |$value:ident| $convert:expr) => {
        #[inline]
        pub fn $plain(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
            let $value = memory.$read(cpu.address(a, displacement), cpu.pc);
            cpu.finish(t, $convert, false);
        }

        #[inline]
        pub fn $update(
            cpu: &mut Cpu,
            memory: &mut impl Ram,
            t: usize,
            a: usize,
            displacement: i32,
        ) {
            check_update(cpu, a, Some(t));
            let address = cpu.address(a, displacement);
            let $value = memory.$read(address, cpu.pc);
            cpu.gpr[a] = address;
            cpu.finish(t, $convert, false);
        }

        #[inline]
        pub fn $indexed(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
            let $value = memory.$read(cpu.indexed(a, b), cpu.pc);
            cpu.finish(t, $convert, false);
        }

        #[inline]
        pub fn $update_indexed(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
            check_update(cpu, a, Some(t));
            let address = cpu.indexed(a, b);
            let $value = memory.$read(address, cpu.pc);
            cpu.gpr[a] = address;
            cpu.finish(t, $convert, false);
        }
    };
}

load!(lbz, lbzu, lbzx, lbzux, read8, |value| value.into());
load!(lhz, lhzu, lhzx, lhzux, read16, |value| value.into());
load!(lha, lhau, lhax, lhaux, read16, |value| value as i16 as u32);
load!(lwz, lwzu, lwzx, lwzux, read32, |value| value);

#[inline]
pub fn lfs(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
    let bits = widen(memory.read32(cpu.address(a, displacement), cpu.pc));
    cpu.fpr[t] = [bits, bits];
    cpu.next();
}

#[inline]
pub fn lfsu(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
    check_update(cpu, a, None);
    let address = cpu.address(a, displacement);
    lfs(cpu, memory, t, a, displacement);
    cpu.gpr[a] = address;
}

#[inline]
pub fn lfsx(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    let bits = widen(memory.read32(cpu.indexed(a, b), cpu.pc));
    cpu.fpr[t] = [bits, bits];
    cpu.next();
}

#[inline]
pub fn lfsux(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    check_update(cpu, a, None);
    let address = cpu.indexed(a, b);
    lfsx(cpu, memory, t, a, b);
    cpu.gpr[a] = address;
}

#[inline]
pub fn lfd(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
    cpu.fpr[t][0] = memory.read64(cpu.address(a, displacement), cpu.pc);
    cpu.next();
}

#[inline]
pub fn lfdu(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
    check_update(cpu, a, None);
    let address = cpu.address(a, displacement);
    cpu.fpr[t][0] = memory.read64(address, cpu.pc);
    cpu.gpr[a] = address;
    cpu.next();
}

#[inline]
pub fn lfdx(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    cpu.fpr[t][0] = memory.read64(cpu.indexed(a, b), cpu.pc);
    cpu.next();
}

#[inline]
pub fn lfdux(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    check_update(cpu, a, None);
    let address = cpu.indexed(a, b);
    cpu.fpr[t][0] = memory.read64(address, cpu.pc);
    cpu.gpr[a] = address;
    cpu.next();
}

/// Loads register `t` and all after it.
#[inline]
pub fn lmw(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, displacement: i32) {
    let mut address = cpu.address(a, displacement);
    for register in t..32 {
        cpu.gpr[register] = memory.read32(address, cpu.pc);
        address = address.wrapping_add(4);
    }
    cpu.next();
}

/// Loads bytes into registers from `t` on, going round after the last one. A
/// count of 0 means 32.
#[inline]
pub fn lswi(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, count: u32) {
    let count = if count == 0 { 32 } else { count };
    let address = cpu.base(a);
    memory.check(address, count, cpu.pc, Access::Read);
    for index in 0..count {
        let register = (t + index as usize / 4) % 32;
        let byte = memory.read8(address.wrapping_add(index), cpu.pc);
        let kept = if index % 4 == 0 { 0 } else { cpu.gpr[register] };
        cpu.gpr[register] = kept | u32::from(byte) << (24 - index % 4 * 8);
    }
    cpu.next();
}

#[inline]
pub fn lwbrx(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    let value = memory.read32(cpu.indexed(a, b), cpu.pc);
    cpu.finish(t, value.swap_bytes(), false);
}

/// Also remembers the address and the value for `stwcx`.
#[inline]
pub fn lwarx(cpu: &mut Cpu, memory: &mut impl Ram, t: usize, a: usize, b: usize) {
    let address = cpu.indexed(a, b);
    check_aligned(cpu, address, Access::Read);
    let value = memory.read32(address, cpu.pc);
    cpu.reservation_address = address;
    cpu.reservation_value = value;
    cpu.reservation_valid = true;
    cpu.finish(t, value, false);
}
