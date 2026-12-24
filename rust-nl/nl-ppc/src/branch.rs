//! Branches, traps and the instructions on condition bits.

use crate::{Access, Cpu, Memory, host};

const IGNORE_CONDITION: u32 = 0x10;
const CONDITION_WANTED: u32 = 0x08;
const KEEP_COUNT: u32 = 0x04;
const COUNT_ZERO_WANTED: u32 = 0x02;

#[inline]
fn check_target(cpu: &Cpu, target: u32) {
    if !target.is_multiple_of(4) {
        host::fault(
            c"unaligned branch target",
            target,
            4,
            cpu.pc,
            Access::Execute,
        );
    }
}

#[inline]
pub fn b(cpu: &mut Cpu, target: u32, link: bool) {
    check_target(cpu, target);
    if link {
        cpu.lr = cpu.pc.wrapping_add(4);
    }
    cpu.pc = target;
}

#[inline]
pub fn bc(cpu: &mut Cpu, target: u32, options: u32, bit: usize, link: bool) {
    let mut count = cpu.ctr;
    let mut taken = true;
    if options & KEEP_COUNT == 0 {
        count = count.wrapping_sub(1);
        taken = (count == 0) == (options & COUNT_ZERO_WANTED != 0);
    }
    if options & IGNORE_CONDITION == 0 {
        taken &= cpu.condition(bit) == (options & CONDITION_WANTED != 0);
    }
    if taken {
        check_target(cpu, target);
    }
    cpu.ctr = count;
    let after = cpu.pc.wrapping_add(4);
    if link {
        cpu.lr = after;
    }
    cpu.pc = if taken { target } else { after };
}

#[inline]
pub fn bclr(cpu: &mut Cpu, options: u32, bit: usize, link: bool) {
    let target = cpu.lr & !3;
    bc(cpu, target, options, bit, link);
}

/// The recompiler refuses the form that would also count down.
#[inline]
pub fn bcctr(cpu: &mut Cpu, options: u32, bit: usize, link: bool) {
    let target = cpu.ctr & !3;
    bc(cpu, target, options, bit, link);
}

/// The target of the branch at `address`, which a loader may have changed from
/// the `original` instruction. `fallback` is the target of the original.
#[inline]
pub fn relocated_target(memory: &Memory, address: u32, original: u32, fallback: u32) -> u32 {
    let current = memory.read32(address, address);
    let (mask, sign) = match original >> 26 {
        16 => (0xFFFC, 0x8000),
        18 => (0x03FF_FFFC, 0x0200_0000),
        _ => return fallback,
    };
    if current == original || current & !mask != original & !mask {
        return fallback;
    }
    let field = current & mask;
    let displacement = (field ^ sign).wrapping_sub(sign);
    let absolute = current & 2 != 0;
    if absolute {
        displacement
    } else {
        address.wrapping_add(displacement)
    }
}

#[inline]
pub fn tw(cpu: &mut Cpu, conditions: u32, a: usize, b: usize) {
    let (a, b) = (cpu.gpr[a], cpu.gpr[b]);
    let holds = [
        a > b,
        a < b,
        a == b,
        (a as i32) > (b as i32),
        (a as i32) < (b as i32),
    ];
    let trapped = (0..5).any(|bit| conditions >> bit & 1 != 0 && holds[bit]);
    if trapped {
        host::refuse(cpu, c"tw condition met");
    }
    cpu.next();
}

#[inline]
pub fn crxor(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
    cpu.set_condition_bit(t, cpu.condition(a) != cpu.condition(b));
    cpu.next();
}

#[inline]
pub fn creqv(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
    cpu.set_condition_bit(t, cpu.condition(a) == cpu.condition(b));
    cpu.next();
}

/// Code and data caches need no upkeep here.
#[inline]
pub fn isync(cpu: &mut Cpu) {
    cpu.next();
}

#[inline]
pub fn dcbf(cpu: &mut Cpu) {
    cpu.next();
}

#[inline]
pub fn dcbst(cpu: &mut Cpu) {
    cpu.next();
}
