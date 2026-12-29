use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::ptr;

use crate::*;

const CODE: u32 = 0x0200_0000;
const DATA: u32 = 0x1000_0000;

thread_local! {
    static RAM: RefCell<HashMap<u32, u8>> = RefCell::default();
}

fn load<const N: usize>(address: u32) -> [u8; N] {
    RAM.with_borrow(|ram| {
        std::array::from_fn(|index| *ram.get(&(address + index as u32)).unwrap_or(&0))
    })
}

fn save(address: u32, bytes: &[u8]) {
    RAM.with_borrow_mut(|ram| ram.extend((address..).zip(bytes.iter().copied())));
}

macro_rules! host_access {
    ($read:ident, $write:ident, $value:ty) => {
        #[unsafe(no_mangle)]
        extern "C-unwind" fn $read(_: &Memory, address: u32, _: u32) -> $value {
            <$value>::from_be_bytes(load(address))
        }

        #[unsafe(no_mangle)]
        extern "C-unwind" fn $write(_: &mut Memory, address: u32, value: $value, _: u32) {
            save(address, &value.to_be_bytes());
        }
    };
}

host_access!(nl_ppc_read8, nl_ppc_write8, u8);
host_access!(nl_ppc_read16, nl_ppc_write16, u16);
host_access!(nl_ppc_read32, nl_ppc_write32, u32);
host_access!(nl_ppc_read64, nl_ppc_write64, u64);

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_check(_: &Memory, _: u32, _: u32, _: u32, _: Access) {}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_has_patch(_: &Executor, _: u32, _: u32) -> bool {
    false
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_call(_: &Executor, _: &mut Cpu, _: &mut Memory, _: u32) -> bool {
    false
}

#[unsafe(no_mangle)]
extern "C-unwind" fn nl_ppc_register(_: &mut Executor, _: u32, _: u64, _: Thunk) {}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn nl_ppc_fault(
    reason: *const c_char,
    address: u32,
    _: u32,
    _: u32,
    _: Access,
) -> ! {
    // SAFETY: reasons are zero-terminated.
    let reason = unsafe { CStr::from_ptr(reason) };
    resume_unwind(Box::new((reason.to_str().unwrap().to_owned(), address)));
}

fn machine() -> (Cpu, Memory) {
    (Cpu::new(CODE), Memory::with_flat(ptr::null_mut()))
}

fn refusal(run: impl FnOnce()) -> (String, u32) {
    let payload = catch_unwind(AssertUnwindSafe(run)).unwrap_err();
    *payload.downcast().unwrap()
}

/// Runs one instruction on registers 4 and 5 and returns register 3.
fn result(a: u32, b: u32, run: fn(&mut Cpu)) -> (u32, Cpu) {
    let mut cpu = Cpu::new(CODE);
    (cpu.gpr[4], cpu.gpr[5]) = (a, b);
    run(&mut cpu);
    assert_eq!(cpu.pc, CODE + 4);
    (cpu.gpr[3], cpu)
}

const LESS: u8 = 8;
const GREATER: u8 = 4;
const EQUAL: u8 = 2;
const CARRY: u32 = 1 << 29;
const OVERFLOWS: u32 = 3 << 30;

#[test]
fn additions_carry_and_overflow() {
    let (sum, cpu) = result(u32::MAX, 1, |cpu| addc(cpu, 3, 4, 5, true));
    assert_eq!((sum, cpu.xer, cpu.cr[0]), (0, CARRY, EQUAL));
    let (difference, cpu) = result(1, 0, |cpu| subfc(cpu, 3, 4, 5, true));
    assert_eq!((difference, cpu.xer, cpu.cr[0]), (u32::MAX, 0, LESS));
    let (sum, cpu) = result(0x7FFF_FFFF, 0, |cpu| {
        cpu.xer = CARRY;
        addze(cpu, 3, 4, true, true);
    });
    assert_eq!(
        (sum, cpu.xer, cpu.cr[0]),
        (0x8000_0000, OVERFLOWS, LESS | 1)
    );
    let (difference, cpu) = result(0x8000_0000, 0, |cpu| {
        cpu.xer = CARRY;
        subfze(cpu, 3, 4, true, false);
    });
    assert_eq!((difference, cpu.xer), (0x8000_0000, OVERFLOWS));
}

#[test]
fn register_zero_addresses_from_nothing() {
    let mut cpu = Cpu::new(CODE);
    cpu.gpr[0] = 100;
    addi(&mut cpu, 3, 0, -5);
    addis(&mut cpu, 4, 3, -1);
    assert_eq!((cpu.gpr[3], cpu.gpr[4]), (-5_i32 as u32, 0xFFFE_FFFB));
}

#[test]
fn divisions_that_do_not_fit_give_a_fixed_answer() {
    for (a, b, quotient, xer) in [
        (7, 0, 0, OVERFLOWS),
        (0x8000_0000, u32::MAX, 0x8000_0000, OVERFLOWS),
        (-7_i32 as u32, 2, -3_i32 as u32, 0),
    ] {
        let (answer, cpu) = result(a, b, |cpu| divw(cpu, 3, 4, 5, true, false));
        assert_eq!((answer, cpu.xer), (quotient, xer));
    }
    assert_eq!(result(7, 0, |cpu| divwu(cpu, 3, 4, 5, false)).0, 0);
}

#[test]
fn shifts_by_more_than_a_word_leave_nothing() {
    assert_eq!(result(0xF000_000F, 32, |cpu| slw(cpu, 3, 4, 5, false)).0, 0);
    assert_eq!(
        result(0xF000_000F, 64, |cpu| srw(cpu, 3, 4, 5, false)).0,
        0xF000_000F
    );
    let (value, cpu) = result(0x8000_0000, 40, |cpu| sraw(cpu, 3, 4, 5, false));
    assert_eq!((value, cpu.xer), (u32::MAX, CARRY));
    let (value, cpu) = result(-8_i32 as u32, 0, |cpu| srawi(cpu, 3, 4, 3, false));
    assert_eq!((value, cpu.xer), (u32::MAX, 0));
}

#[test]
fn masks_go_round_the_end() {
    let (value, _) = result(0x1234_5678, 0, |cpu| rlwinm(cpu, 3, 4, 8, 24, 7, false));
    assert_eq!(value, 0x3400_0012);
    let (value, _) = result(0xFF, 0, |cpu| {
        cpu.gpr[3] = 0x1111_1111;
        rlwimi(cpu, 3, 4, 8, 16, 23, false);
    });
    assert_eq!(value, 0x1111_FF11);
}

#[test]
fn comparisons_know_signs() {
    let (_, cpu) = result(u32::MAX, 1, |cpu| cmp(cpu, 2, 4, 5));
    assert_eq!(cpu.cr[2], LESS);
    let (_, cpu) = result(u32::MAX, 1, |cpu| cmpl(cpu, 2, 4, 5));
    assert_eq!(cpu.cr[2], GREATER);
}

#[test]
fn branches_count_down_and_link() {
    let mut cpu = Cpu::new(CODE);
    cpu.ctr = 2;
    bc(&mut cpu, CODE + 0x40, 0x10, 0, true);
    assert_eq!((cpu.pc, cpu.lr, cpu.ctr), (CODE + 0x40, CODE + 4, 1));
    bc(&mut cpu, CODE, 0x10, 0, false);
    assert_eq!((cpu.pc, cpu.ctr), (CODE + 0x44, 0));
    cpu.cr[1] = EQUAL;
    bclr(&mut cpu, 0x0C, 6, false);
    assert_eq!(cpu.pc, CODE + 4);
    assert_eq!(
        refusal(|| b(&mut cpu, 0x0300_0002, false)),
        ("unaligned branch target".to_owned(), 0x0300_0002)
    );
}

#[test]
fn a_loader_may_move_a_branch() {
    let (_, memory) = machine();
    let target = |current: u32| {
        save(CODE, &current.to_be_bytes());
        relocated_target(&memory, CODE, 0x4800_0001, 0x0300_0000)
    };
    assert_eq!(target(0x4800_0001), 0x0300_0000);
    assert_eq!(target(0x4BFF_FFF1), CODE - 0x10);
    assert_eq!(target(0x4800_0103), 0x0300_0000);
    assert_eq!(target(0x3800_0000), 0x0300_0000);
}

#[test]
fn updates_need_a_register_of_their_own() {
    let (mut cpu, mut memory) = machine();
    cpu.gpr[4] = DATA;
    save(DATA + 8, &0x8001_u16.to_be_bytes());
    lhau(&mut cpu, &mut memory, 3, 4, 8);
    assert_eq!((cpu.gpr[3], cpu.gpr[4]), (0xFFFF_8001, DATA + 8));
    let reason = "reserved update form".to_owned();
    let at = cpu.pc;
    assert_eq!(
        refusal(|| lwzu(&mut cpu, &mut memory, 4, 4, 0)),
        (reason.clone(), at)
    );
    assert_eq!(
        refusal(|| stwu(&mut cpu, &mut memory, 4, 0, 0)),
        (reason, at)
    );
    stwu(&mut cpu, &mut memory, 4, 4, -8);
    assert_eq!(load(DATA), (DATA + 8).to_be_bytes());
    assert_eq!(cpu.gpr[4], DATA);
}

#[test]
fn a_flat_space_is_reached_directly() {
    let mut space = [1_u8, 2, 3, 4, 5, 6, 7, 8];
    let mut memory = Memory::with_flat(space.as_mut_ptr());
    let mut cpu = Cpu::new(CODE);
    lwz(&mut cpu, &mut memory, 3, 0, 1);
    sth(&mut cpu, &mut memory, 3, 0, 6);
    assert_eq!(cpu.gpr[3], 0x0203_0405);
    assert_eq!(space, [1, 2, 3, 4, 5, 6, 4, 5]);
}

#[test]
fn a_reservation_holds_until_the_word_changes() {
    let (mut cpu, mut memory) = machine();
    cpu.gpr[4] = DATA;
    cpu.gpr[5] = 7;
    lwarx(&mut cpu, &mut memory, 3, 0, 4);
    stwcx(&mut cpu, &mut memory, 5, 0, 4);
    assert_eq!((cpu.cr[0], load(DATA)), (EQUAL, [0, 0, 0, 7]));
    stwcx(&mut cpu, &mut memory, 5, 0, 4);
    assert_eq!(cpu.cr[0], 0);
    lwarx(&mut cpu, &mut memory, 3, 0, 4);
    save(DATA, &[1]);
    stwcx(&mut cpu, &mut memory, 5, 0, 4);
    assert_eq!((cpu.cr[0], load(DATA)), (0, [1, 0, 0, 7]));
}

#[test]
fn strings_go_round_the_registers() {
    let (mut cpu, mut memory) = machine();
    cpu.gpr[4] = DATA;
    save(DATA, &[1, 2, 3, 4, 5, 6]);
    lswi(&mut cpu, &mut memory, 31, 4, 6);
    assert_eq!((cpu.gpr[31], cpu.gpr[0]), (0x0102_0304, 0x0506_0000));
    cpu.gpr[4] = DATA + 0x10;
    stswi(&mut cpu, &mut memory, 31, 4, 5);
    assert_eq!(load(DATA + 0x10), [1, 2, 3, 4, 5, 0]);
}

#[test]
fn singles_keep_their_bits_through_memory() {
    let (mut cpu, mut memory) = machine();
    cpu.gpr[4] = DATA;
    for word in [
        0_u32,
        0x8000_0000,
        1,
        0x807F_FFFF,
        0x0080_0000,
        0x3F80_0001,
        0xFF80_0000,
        0x7F80_0001,
    ] {
        save(DATA, &word.to_be_bytes());
        lfs(&mut cpu, &mut memory, 1, 4, 0);
        stfs(&mut cpu, &mut memory, 1, 4, 4);
        assert_eq!(load(DATA + 4), word.to_be_bytes(), "{word:08X}");
    }
}

#[test]
fn products_round_their_second_factor() {
    let mut cpu = Cpu::new(CODE);
    cpu.fpr[1][0] = 1f64.to_bits();
    cpu.fpr[2][0] = 0x3FF0_0000_0800_0000;
    fmuls(&mut cpu, 3, 1, 2);
    assert_eq!(cpu.fpr[3], [0x3FF0_0000_0000_0000; 2]);
    cpu.fpr[2][0] = 0x3FF0_0000_1800_0000;
    fmuls(&mut cpu, 3, 1, 2);
    assert_eq!(cpu.fpr[3], [0x3FF0_0000_2000_0000; 2]);
}

#[test]
fn whole_numbers_round_and_saturate() {
    let convert = |value: f64, mode, run: fn(&mut Cpu, usize, usize)| {
        let mut cpu = Cpu::new(CODE);
        cpu.fpscr = mode;
        cpu.fpr[1][0] = value.to_bits();
        run(&mut cpu, 2, 1);
        cpu.fpr[2][0]
    };
    const HIGH: u64 = 0xFFF8_0000_0000_0000;
    assert_eq!(convert(2.5, 0, fctiw), HIGH | 2);
    assert_eq!(convert(3.5, 0, fctiw), HIGH | 4);
    assert_eq!(convert(2.1, 2, fctiw), HIGH | 3);
    assert_eq!(convert(-0.5, 0, fctiwz), HIGH | 1 << 32);
    assert_eq!(convert(1e10, 0, fctiwz), HIGH | 0x7FFF_FFFF);
    assert_eq!(convert(f64::NAN, 0, fctiwz), HIGH | 0x8000_0000);
}

#[test]
fn estimates_have_their_special_cases() {
    let estimate = |value: f64, run: fn(&mut Cpu, usize, usize)| {
        let mut cpu = Cpu::new(CODE);
        cpu.fpr[1][0] = value.to_bits();
        run(&mut cpu, 2, 1);
        f64::from_bits(cpu.fpr[2][0])
    };
    assert_eq!(estimate(-0.0, frsqrte), f64::NEG_INFINITY);
    assert_eq!(estimate(f64::INFINITY, frsqrte), 0.0);
    assert!(estimate(-1.0, frsqrte).is_nan());
    assert!((estimate(4.0, frsqrte) - 0.5).abs() < 0.001);
    assert!((estimate(2e-310, frsqrte) * 2e-310_f64.sqrt() - 1.0).abs() < 0.001);
    assert_eq!(estimate(1e-40, fres), f64::from(f32::MAX));
    assert_eq!(estimate(-f64::INFINITY, fres), 0.0);
    assert!((estimate(-3.0, fres) * -3.0 - 1.0).abs() < 0.001);
}

#[test]
fn packed_values_saturate() {
    let (mut cpu, mut memory) = machine();
    cpu.gpr[4] = DATA;
    cpu.fpr[1] = [300f64.to_bits(), (-1.9f64).to_bits()];
    for (packing, expected) in [
        (2, [0xFF, 0x00, 0, 0]),
        (3, [0x01, 0x2C, 0, 0]),
        (4, [0x7F, 0xFF, 0, 0]),
        (5, [0x01, 0x2C, 0xFF, 0xFF]),
    ] {
        save(DATA, &[0; 4]);
        psq_st(&mut cpu, &mut memory, 1, 4, false, packing, 0);
        assert_eq!(load(DATA), expected);
    }
    psq_lu(&mut cpu, &mut memory, 2, 4, true, 5, 2);
    assert_eq!(cpu.fpr[2], [(-1f64).to_bits(), 1f64.to_bits()]);
    assert_eq!(cpu.gpr[4], DATA + 2);
}

#[test]
fn a_block_with_a_changed_instruction_is_found() {
    let set = |patches: &[u32]| {
        // SAFETY: the pointer and the length belong together.
        unsafe { nl_ppc_set_patches(patches.as_ptr(), patches.len() as u32) };
    };
    assert!(!range_has_patch(0x0200_0000, 64));
    set(&[0x0200_0100, 0x0200_0010, 0x0200_0100, 0x02FF_FFFC]);
    for (start, count, patched) in [
        (0x0200_0010, 1, true),
        (0x0200_0008, 4, true),
        (0x0200_000C, 2, true),
        (0x0200_0000, 4, false),
        (0x0200_0014, 4, false),
        (0x0200_0020, 8, false),
        (0x02FF_FFF8, 2, true),
        (0x0300_0000, 16, false),
    ] {
        assert_eq!(
            range_has_patch(start, count),
            patched,
            "{start:08X} {count}"
        );
    }
    set(&[0x0200_0200]);
    assert!(!range_has_patch(0x0200_0010, 1));
    assert!(range_has_patch(0x0200_0200, 1));
    set(&[]);
    assert!(!range_has_patch(0x0200_0200, 1));
}

#[test]
fn condition_logic_divwo_and_ps_sum1_match_semantics() {
    let mut cpu = Cpu::new(CODE);
    cpu.cr[0] = EQUAL;
    crxor(&mut cpu, 2, 2, 2);
    assert_eq!(cpu.cr[0], 0);

    cpu.gpr[4] = 0x8000_0000;
    cpu.gpr[5] = u32::MAX;
    divw(&mut cpu, 3, 4, 5, true, true);
    assert_eq!(
        (cpu.gpr[3], cpu.xer, cpu.cr[0]),
        (0x8000_0000, OVERFLOWS, LESS | 1)
    );

    let mut ps = Cpu::new(CODE);
    ps.fpr[2][0] = (1.0f64 + f64::from_bits(0x3E70_0000_0000_0000)).to_bits(); // 1 + 2^-24
    ps.fpr[3][0] = (1.0f64 + f64::from_bits(0x3E10_0000_0000_0000)).to_bits(); // 1 + 2^-30
    ps.fpr[4][1] = f64::from_bits(0x3E70_0000_0000_0000).to_bits(); // 2^-24
    ps_sum1(&mut ps, 1, 2, 3, 4);
    assert_eq!(f64::from_bits(ps.fpr[1][0]), 1.0);
    assert_eq!(
        f64::from_bits(ps.fpr[1][1]),
        1.0 + f64::from_bits(0x3E80_0000_0000_0000)
    );
}
