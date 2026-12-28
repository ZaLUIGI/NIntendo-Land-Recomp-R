//! Stores. The update forms (`u`) also leave the address in register `a`, and
//! the indexed forms (`x`) take the offset from register `b`.

use crate::float::narrow;
use crate::load::{check_aligned, check_update};
use crate::{Access, Cpu, Ram};

macro_rules! store {
    ($plain:ident, $update:ident, $indexed:ident, $update_indexed:ident,
     $write:ident, |$cpu:ident, $s:ident| $value:expr) => {
        #[inline]
        pub fn $plain(
            $cpu: &mut Cpu,
            memory: &mut impl Ram,
            $s: usize,
            a: usize,
            displacement: i32,
        ) {
            memory.$write($cpu.address(a, displacement), $value, $cpu.pc);
            $cpu.next();
        }

        #[inline]
        pub fn $update(
            $cpu: &mut Cpu,
            memory: &mut impl Ram,
            $s: usize,
            a: usize,
            displacement: i32,
        ) {
            check_update($cpu, a, None);
            let address = $cpu.address(a, displacement);
            memory.$write(address, $value, $cpu.pc);
            $cpu.gpr[a] = address;
            $cpu.next();
        }

        #[inline]
        pub fn $indexed($cpu: &mut Cpu, memory: &mut impl Ram, $s: usize, a: usize, b: usize) {
            memory.$write($cpu.indexed(a, b), $value, $cpu.pc);
            $cpu.next();
        }

        #[inline]
        pub fn $update_indexed(
            $cpu: &mut Cpu,
            memory: &mut impl Ram,
            $s: usize,
            a: usize,
            b: usize,
        ) {
            check_update($cpu, a, None);
            let address = $cpu.indexed(a, b);
            memory.$write(address, $value, $cpu.pc);
            $cpu.gpr[a] = address;
            $cpu.next();
        }
    };
}

store!(stb, stbu, stbx, stbux, write8, |cpu, s| cpu.gpr[s] as u8);
store!(sth, sthu, sthx, sthux, write16, |cpu, s| cpu.gpr[s] as u16);
store!(stw, stwu, stwx, stwux, write32, |cpu, s| cpu.gpr[s]);
store!(stfs, stfsu, stfsx, stfsux, write32, |cpu, s| narrow(
    cpu.fpr[s][0]
));

#[inline]
pub fn stfd(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, displacement: i32) {
    memory.write64(cpu.address(a, displacement), cpu.fpr[s][0], cpu.pc);
    cpu.next();
}

#[inline]
pub fn stfdu(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, displacement: i32) {
    check_update(cpu, a, None);
    let address = cpu.address(a, displacement);
    stfd(cpu, memory, s, a, displacement);
    cpu.gpr[a] = address;
}

#[inline]
pub fn stfdx(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, b: usize) {
    memory.write64(cpu.indexed(a, b), cpu.fpr[s][0], cpu.pc);
    cpu.next();
}

#[inline]
pub fn stfdux(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, b: usize) {
    check_update(cpu, a, None);
    let address = cpu.indexed(a, b);
    memory.write64(address, cpu.fpr[s][0], cpu.pc);
    cpu.gpr[a] = address;
    cpu.next();
}

#[inline]
pub fn stfiwx(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, b: usize) {
    memory.write32(cpu.indexed(a, b), cpu.fpr[s][0] as u32, cpu.pc);
    cpu.next();
}

/// Stores register `s` and all after it.
#[inline]
pub fn stmw(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, displacement: i32) {
    let mut address = cpu.address(a, displacement);
    for register in s..32 {
        memory.write32(address, cpu.gpr[register], cpu.pc);
        address = address.wrapping_add(4);
    }
    cpu.next();
}

/// Stores bytes of the registers from `s` on, going round after the last one.
/// A count of 0 means 32.
#[inline]
pub fn stswi(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, count: u32) {
    let count = if count == 0 { 32 } else { count };
    let address = cpu.base(a);
    memory.check(address, count, cpu.pc, Access::Write);
    for index in 0..count {
        let bytes = cpu.gpr[(s + index as usize / 4) % 32].to_be_bytes();
        let byte = bytes[index as usize % 4];
        memory.write8(address.wrapping_add(index), byte, cpu.pc);
    }
    cpu.next();
}

#[inline]
pub fn stwbrx(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, b: usize) {
    memory.write32(cpu.indexed(a, b), cpu.gpr[s].swap_bytes(), cpu.pc);
    cpu.next();
}

/// Stores only if nothing changed the word since `lwarx`.
#[inline]
pub fn stwcx(cpu: &mut Cpu, memory: &mut impl Ram, s: usize, a: usize, b: usize) {
    let address = cpu.indexed(a, b);
    check_aligned(cpu, address, Access::Write);
    let stored = cpu.reservation_valid
        && cpu.reservation_address == address
        && memory.read32(address, cpu.pc) == cpu.reservation_value;
    if stored {
        memory.write32(address, cpu.gpr[s], cpu.pc);
    }
    cpu.reservation_valid = false;
    cpu.set_stored(stored);
    cpu.next();
}

const CACHE_LINE: u32 = 32;

#[inline]
pub fn dcbz(cpu: &mut Cpu, memory: &mut impl Ram, a: usize, b: usize) {
    let address = cpu.indexed(a, b) & !(CACHE_LINE - 1);
    memory.check(address, CACHE_LINE, cpu.pc, Access::Write);
    for offset in (0..CACHE_LINE).step_by(4) {
        memory.write32(address + offset, 0, cpu.pc);
    }
    cpu.next();
}
