//! What single instructions do to registers, memory and flags, and which forms
//! are refused.

mod float;
mod memory;

use nl_ppc::Access;

use super::harness::{CODE, DATA, IMPORT, Machine, reason};

const SUMMARY: u32 = 0x8000_0000;
const CARRY: u32 = 0x2000_0000;
const NEXT: u32 = CODE + 4;

const fn d_form(opcode: u32, t: u32, a: u32, low: u32) -> u32 {
    opcode << 26 | t << 21 | a << 16 | low & 0xFFFF
}

const fn x_form(opcode: u32, t: u32, a: u32, b: u32, extended: u32) -> u32 {
    opcode << 26 | t << 21 | a << 16 | b << 11 | extended << 1
}

const fn a_form(opcode: u32, t: u32, a: u32, b: u32, c: u32, extended: u32) -> u32 {
    x_form(opcode, t, a, b, extended) | c << 6
}

/// The record bit.
const RECORD: u32 = 1;

fn rlwinm(source: u32, target: u32, by: u32, first: u32, last: u32) -> u32 {
    21 << 26 | source << 21 | target << 16 | by << 11 | first << 6 | last << 1
}

fn double(value: f64) -> u64 {
    value.to_bits()
}

fn lane(machine: &Machine, register: usize) -> f64 {
    f64::from_bits(machine.context.cpu.fpr[register][0])
}

fn lanes(machine: &Machine, register: usize) -> [f64; 2] {
    machine.context.cpu.fpr[register].map(f64::from_bits)
}

fn set_lanes(machine: &mut Machine, register: usize, values: [f64; 2]) {
    machine.context.cpu.fpr[register] = values.map(f64::to_bits);
}

/// The word is refused as it stands, before it reaches memory or registers.
#[track_caller]
fn refused(machine: &mut Machine, word: u32) {
    let registers = (machine.context.cpu.gpr, machine.context.cpu.fpr);
    let xer = machine.context.cpu.xer;
    let fault = machine.execute(word).expect_err("the form is reserved");
    assert_eq!(
        (fault.address, fault.width, fault.access),
        (CODE, 4, Access::Execute as u32),
        "{word:#010x}: {}",
        reason(&fault)
    );
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.gpr, cpu.fpr), registers, "{word:#010x}");
    assert_eq!((cpu.pc, cpu.xer), (CODE, xer), "{word:#010x}");
}

#[test]
fn recorded_or_compares_with_zero_and_copies_the_overflow_summary() {
    let mut machine = Machine::new(&[]);
    for (value, xer, field) in [
        (0x8000_0000, 0, 0x8),
        (1, 0, 0x4),
        (0, 0, 0x2),
        (0, SUMMARY, 0x3),
    ] {
        machine.context.cpu.gpr[4] = value;
        machine.context.cpu.xer = xer;
        machine.run_word(0x7C9F_2379);
        assert_eq!(machine.context.cpu.cr[0], field, "{value:#x}");
    }
}

#[test]
fn special_register_moves_with_the_record_bit_are_refused() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[0] = 0x1122_3344;
    machine.context.cpu.lr = 0xA5A5_A5A5;
    refused(&mut machine, 0x7C08_02A7);
    refused(&mut machine, 0x7C08_03A7);
    assert_eq!(machine.context.cpu.lr, 0xA5A5_A5A5);
}

#[test]
fn branches_link_and_follow_their_condition() {
    let mut machine = Machine::new(&[]);
    machine.run_word(0x4800_0009); // bl +8
    assert_eq!(
        (machine.context.cpu.pc, machine.context.cpu.lr),
        (CODE + 8, NEXT)
    );
    for (field, target) in [(0x2, CODE + 8), (0, NEXT)] {
        machine.context.cpu.cr[0] = field;
        machine.run_word(0x4182_0008); // beq +8
        assert_eq!(machine.context.cpu.pc, target);
    }
    for (count, target) in [(2, CODE + 8), (1, NEXT)] {
        machine.context.cpu.ctr = count;
        machine.run_word(0x4200_0008); // bdnz +8
        assert_eq!(
            (machine.context.cpu.ctr, machine.context.cpu.pc),
            (count - 1, target)
        );
    }
}

#[test]
fn register_branches_drop_the_low_bits() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.lr = CODE + 0x43;
    machine.run_word(0x4E80_0020); // blr
    assert_eq!(machine.context.cpu.pc, CODE + 0x40);
    machine.context.cpu.ctr = CODE + 0x47;
    machine.context.cpu.lr = 0;
    machine.run_word(0x4E80_0420); // bctr
    assert_eq!(
        (machine.context.cpu.pc, machine.context.cpu.lr),
        (CODE + 0x44, 0)
    );
    machine.run_word(0x4E80_0421); // bctrl
    assert_eq!(
        (machine.context.cpu.pc, machine.context.cpu.lr),
        (CODE + 0x44, NEXT)
    );
}

#[test]
fn condition_bits_combine_within_and_across_positions() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.cr[1] = 0xF;
    machine.run_word(0x4CC6_3182); // crxor 6,6,6
    assert_eq!(
        (machine.context.cpu.cr[1], machine.context.cpu.pc),
        (0xD, NEXT)
    );
    for (before, after) in [(0x8, 0xA), (0xC, 0xC)] {
        machine.context.cpu.cr[0] = before;
        machine.run_word(0x4C40_0982); // crxor 2,0,1
        assert_eq!(machine.context.cpu.cr[0], after);
    }
    machine.context.cpu.cr[1] = 0;
    machine.run_word(0x4CC6_3242); // creqv 6,6,6
    assert_eq!(machine.context.cpu.cr[1], 0x2);
    refused(&mut machine, 0x4CC6_3183);
}

#[test]
fn a_loader_moves_direct_and_conditional_branches() {
    let mut machine = Machine::new(&[]);
    machine.move_branch(CODE, IMPORT);
    machine.run_word(0x4800_0009);
    assert_eq!(
        (machine.context.cpu.pc, machine.context.cpu.lr),
        (IMPORT, NEXT)
    );
    machine.context.cpu.cr[0] = 0x2;
    machine.run_word(0x4182_0008);
    assert_eq!(machine.context.cpu.pc, IMPORT);
}

#[test]
fn immediate_forms_give_their_results_and_flags() {
    // Word, r4, XER, result register, result, field, its value, XER after.
    let cases = [
        (d_form(7, 3, 4, 0xFFFE), 0x8000_0000, 0, 3, 0, 0, 0, 0),
        (
            d_form(10, 8, 4, 0xFFFF),
            0x0001_0000,
            SUMMARY,
            4,
            0x0001_0000,
            2,
            0x5,
            SUMMARY,
        ),
        (d_form(8, 3, 4, 5), 3, SUMMARY, 3, 2, 0, 0, 0xA000_0000),
        (
            d_form(11, 4, 4, 0xFFFF),
            0x8000_0000,
            SUMMARY,
            4,
            0x8000_0000,
            1,
            0x9,
            SUMMARY,
        ),
        (
            d_form(12, 3, 4, 0xFFFF),
            0,
            0xA000_0000,
            3,
            0xFFFF_FFFF,
            0,
            0,
            SUMMARY,
        ),
        (
            d_form(13, 3, 4, 1),
            0xFFFF_FFFF,
            SUMMARY,
            3,
            0,
            0,
            0x3,
            0xA000_0000,
        ),
        (
            d_form(14, 3, 0, 0x8000),
            0xDEAD_BEEF,
            0,
            3,
            0xFFFF_8000,
            0,
            0,
            0,
        ),
        (
            d_form(15, 3, 0, 0xFFFF),
            0xDEAD_BEEF,
            0,
            3,
            0xFFFF_0000,
            0,
            0,
            0,
        ),
        (
            d_form(24, 4, 3, 0x00F0),
            0xA500_000F,
            0,
            3,
            0xA500_00FF,
            0,
            0,
            0,
        ),
        (
            d_form(25, 4, 3, 0xFFFF),
            0xA500_00FF,
            0,
            3,
            0xFFFF_00FF,
            0,
            0,
            0,
        ),
        (
            d_form(26, 4, 3, 0xFFFF),
            0xA500_00FF,
            0,
            3,
            0xA500_FF00,
            0,
            0,
            0,
        ),
        (
            d_form(27, 4, 3, 0x8000),
            0xA500_00FF,
            0,
            3,
            0x2500_00FF,
            0,
            0,
            0,
        ),
        (
            d_form(28, 4, 3, 0x0017),
            0xA500_0017,
            SUMMARY,
            3,
            0x17,
            0,
            0x5,
            SUMMARY,
        ),
    ];
    for (word, source, xer, register, result, field, value, after) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[4] = source;
        machine.context.cpu.xer = xer;
        machine.run_word(word);
        let cpu = &machine.context.cpu;
        assert_eq!(
            (cpu.gpr[register], cpu.cr[field], cpu.xer, cpu.pc),
            (result, value, after, NEXT),
            "{word:#010x}"
        );
    }
}

#[test]
fn rotations_mask_and_insert() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[4] = 0x8123_4567;
    machine.context.cpu.xer = SUMMARY;
    machine.run_word(rlwinm(4, 3, 8, 8, 23) | RECORD);
    assert_eq!(
        (machine.context.cpu.gpr[3], machine.context.cpu.cr[0]),
        (0x0045_6700, 0x5)
    );
    machine.context.cpu.gpr[4] = 0x1122_3344;
    machine.context.cpu.gpr[3] = 0xAABB_CCDD;
    machine.run_word(20 << 26 | 4 << 21 | 3 << 16 | 16 << 11 | 8 << 6 | 15 << 1);
    assert_eq!(machine.context.cpu.gpr[3], 0xAA44_CCDD);
    machine.context.cpu.gpr[28] = 0x8000_0001;
    machine.context.cpu.gpr[4] = 1;
    machine.run_word(0x5F84_203E); // rlwnm r4,r28,r4,0,31
    assert_eq!(machine.context.cpu.gpr[4], 3);
    machine.context.cpu.xer = 0;
    machine.context.cpu.gpr[10] = 0xF0FF_FFFF;
    machine.run_word(0x7549_1028); // andis. r9,r10,0x1028
    assert_eq!(
        (machine.context.cpu.gpr[9], machine.context.cpu.cr[0]),
        (0x1028_0000, 0x4)
    );
}

#[test]
fn register_forms_give_their_results_and_flags() {
    let rec = RECORD;
    // Word, r4, r5, XER, result register, result, field, its value, XER after.
    let cases = [
        (
            x_form(31, 4, 4, 5, 0),
            0x8000_0000,
            1,
            SUMMARY,
            4,
            0x8000_0000,
            1,
            0x9,
            SUMMARY,
        ),
        (
            x_form(31, 8, 4, 5, 32),
            0xFFFF_FFFF,
            1,
            SUMMARY,
            4,
            0xFFFF_FFFF,
            2,
            0x5,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 40) | rec,
            5,
            3,
            SUMMARY,
            3,
            0xFFFF_FFFE,
            0,
            0x9,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 136) | rec,
            5,
            3,
            0xA000_0000,
            3,
            0xFFFF_FFFE,
            0,
            0x9,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 8),
            3,
            5,
            SUMMARY,
            3,
            2,
            0,
            0,
            0xA000_0000,
        ),
        (
            x_form(31, 3, 4, 0, 104) | rec,
            5,
            0,
            0,
            3,
            0xFFFF_FFFB,
            0,
            0x8,
            0,
        ),
        (
            x_form(31, 4, 3, 5, 60) | rec,
            0xFFFF_0000,
            0x0F0F_0F0F,
            0,
            3,
            0xF0F0_0000,
            0,
            0x8,
            0,
        ),
        (
            x_form(31, 4, 3, 5, 124) | rec,
            0x0F0F_0000,
            0x00FF_00FF,
            SUMMARY,
            3,
            0xF000_FF00,
            0,
            0x9,
            SUMMARY,
        ),
        (x_form(31, 4, 3, 5, 24), 1, 4, SUMMARY, 3, 16, 0, 0, SUMMARY),
        (
            x_form(31, 4, 3, 5, 536),
            0x8000_0000,
            4,
            SUMMARY,
            3,
            0x0800_0000,
            0,
            0,
            SUMMARY,
        ),
        (
            x_form(31, 4, 3, 5, 28) | rec,
            0xFFFF_00FF,
            0x0F0F_0F0F,
            0,
            3,
            0x0F0F_000F,
            0,
            0x4,
            0,
        ),
        (
            x_form(31, 3, 4, 5, 11),
            0xFFFF_FFFF,
            2,
            SUMMARY,
            3,
            1,
            0,
            0,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 235) | rec,
            0x8000_0000,
            2,
            SUMMARY,
            3,
            0,
            0,
            0x3,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 459),
            10,
            3,
            SUMMARY,
            3,
            3,
            0,
            0,
            SUMMARY,
        ),
        (
            x_form(31, 3, 4, 5, 266) | rec,
            0xFFFF_FFFF,
            1,
            SUMMARY,
            3,
            0,
            0,
            0x3,
            SUMMARY,
        ),
        (
            x_form(31, 4, 3, 5, 444) | rec,
            0x8000_0000,
            1,
            SUMMARY,
            3,
            0x8000_0001,
            0,
            0x9,
            SUMMARY,
        ),
        (
            x_form(31, 4, 3, 4, 824) | rec,
            0x8000_000F,
            0,
            SUMMARY,
            3,
            0xF800_0000,
            0,
            0x9,
            0xA000_0000,
        ),
        (
            x_form(31, 4, 3, 0, 954) | rec,
            0x80,
            0,
            SUMMARY,
            3,
            0xFFFF_FF80,
            0,
            0x9,
            SUMMARY,
        ),
    ];
    for (word, a, b, xer, register, result, field, value, after) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[4] = a;
        machine.context.cpu.gpr[5] = b;
        machine.context.cpu.xer = xer;
        machine.run_word(word);
        let cpu = &machine.context.cpu;
        assert_eq!(
            (cpu.gpr[register], cpu.cr[field], cpu.xer),
            (result, value, after),
            "{word:#010x}"
        );
    }
}

#[test]
fn signed_division_truncates_and_logic_works_across_registers() {
    let mut machine = Machine::new(&[]);
    let cpu = &mut machine.context.cpu;
    cpu.gpr[4] = -100i32 as u32;
    cpu.gpr[6] = 7;
    machine.run_word(0x7CE4_33D6); // divw r7,r4,r6
    assert_eq!(machine.context.cpu.gpr[7], -14i32 as u32);
    machine.context.cpu.gpr[4] = 0x0010_0000;
    machine.run_word(x_form(31, 4, 3, 0, 26) | RECORD); // cntlzw. r3,r4
    assert_eq!(
        (machine.context.cpu.gpr[3], machine.context.cpu.cr[0]),
        (11, 0x4)
    );
    machine.context.cpu.gpr[9] = 0x1234_8001;
    machine.run_word(0x7D2B_0734); // extsh r11,r9
    assert_eq!(machine.context.cpu.gpr[11], 0xFFFF_8001);
    machine.context.cpu.gpr[11] = 0xFF00_FF00;
    machine.context.cpu.gpr[31] = 0x0FFF_F000;
    machine.run_word(0x7D6B_FA78); // xor r11,r11,r31
    assert_eq!(machine.context.cpu.gpr[11], 0xF0FF_0F00);
    machine.context.cpu.gpr[11] = 0x8000_0000;
    machine.context.cpu.gpr[31] = 0;
    machine.run_word(x_form(31, 11, 11, 31, 316) | RECORD);
    assert_eq!(
        (machine.context.cpu.gpr[11], machine.context.cpu.cr[0]),
        (0x8000_0000, 0x8)
    );
    machine.context.cpu.gpr[4] = 0xFFFF_FFFF;
    machine.context.cpu.gpr[11] = 2;
    machine.run_word(0x7C84_5814); // addc r4,r4,r11
    assert_eq!(machine.context.cpu.gpr[4], 1);
    assert_eq!(machine.context.cpu.xer & CARRY, CARRY);
    machine.context.cpu.gpr[4] = 0x8000_0000;
    machine.context.cpu.gpr[11] = 0;
    machine.run_word(x_form(31, 4, 4, 11, 10) | RECORD);
    assert_eq!(machine.context.cpu.cr[0], 0x8);
}

#[test]
fn additions_to_zero_and_minus_one_apply_carry_and_overflow() {
    // Word, r3, XER, result register, result, XER after, field 0.
    let addzeo = x_form(31, 3, 3, 0, 714) | RECORD;
    let subfzeo = x_form(31, 3, 3, 0, 712) | RECORD;
    let cases = [
        (
            0x7C63_0194,
            0xFFFF_FFFF,
            0xA123_4567,
            3,
            0,
            0xA123_4567,
            0x6,
        ),
        (
            x_form(31, 3, 3, 0, 202) | RECORD,
            0,
            0x6123_4567,
            3,
            1,
            0x4123_4567,
            0x4,
        ),
        (
            addzeo,
            0x7FFF_FFFF,
            0x2123_4567,
            3,
            0x8000_0000,
            0xC123_4567,
            0x9,
        ),
        (addzeo, 0, 0xE123_4567, 3, 1, 0x8123_4567, 0x5),
        (
            subfzeo,
            0x8000_0000,
            0x2123_4567,
            3,
            0x8000_0000,
            0xC123_4567,
            0x9,
        ),
        (subfzeo, 0, 0xE123_4567, 3, 0, 0xA123_4567, 0x3),
    ];
    for (word, source, xer, register, result, after, field) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[3] = source;
        machine.context.cpu.xer = xer;
        machine.context.cpu.cr[0] = 0x6;
        machine.run_word(word);
        let cpu = &machine.context.cpu;
        assert_eq!(
            (cpu.gpr[register], cpu.xer, cpu.cr[0]),
            (result, after, field),
            "{word:#010x}"
        );
    }
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[0] = 0x1234_5678;
    machine.context.cpu.xer = CARRY;
    machine.run_word(0x7CC0_0191); // subfze. r6,r0
    let cpu = &machine.context.cpu;
    assert_eq!(
        (cpu.gpr[6], cpu.xer & CARRY, cpu.cr[0]),
        (0xEDCB_A988, 0, 0x8)
    );
}

#[test]
fn divide_with_overflow_keeps_a_sticky_summary() {
    let reached = 0x7CE4_37D6;
    let recorded = reached | RECORD;
    // Word, dividend, divisor, XER, quotient, XER after, field 0 after 0x6.
    let cases = [
        (
            reached,
            -100i32 as u32,
            7,
            0x4123_4567,
            -14i32 as u32,
            0x0123_4567,
            0x6,
        ),
        (recorded, 10, 0, 0x2123_4567, 0, 0xE123_4567, 0x3),
        (
            recorded,
            0x8000_0000,
            0xFFFF_FFFF,
            0x0123_4567,
            0x8000_0000,
            0xC123_4567,
            0x9,
        ),
        (recorded, 9, 3, 0xC123_4567, 3, 0x8123_4567, 0x5),
    ];
    for (word, dividend, divisor, xer, quotient, after, field) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[4] = dividend;
        machine.context.cpu.gpr[6] = divisor;
        machine.context.cpu.xer = xer;
        machine.context.cpu.cr[0] = 0x6;
        machine.run_word(word);
        let cpu = &machine.context.cpu;
        assert_eq!(
            (cpu.gpr[7], cpu.xer, cpu.cr[0], cpu.pc),
            (quotient, after, field, NEXT)
        );
    }
}

#[test]
fn neighbouring_and_extra_operand_forms_are_refused() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[7] = 0xA5A5_A5A5;
    machine.context.cpu.xer = 0x8123_4567;
    for word in [
        0x7CE4_37D4,
        x_form(31, 4, 4, 11, 522),
        x_form(31, 4, 3, 1, 26),
        x_form(31, 3, 4, 1, 104),
        x_form(31, 9, 11, 1, 922),
        x_form(31, 3, 3, 1, 202),
        x_form(31, 3, 3, 1, 714),
        x_form(31, 3, 3, 1, 200),
        x_form(31, 3, 3, 1, 712),
        x_form(31, 1, 2, 3, 1),
        x_form(31, 3, 898 & 31, 898 >> 5, 339),
    ] {
        refused(&mut machine, word);
    }
}

#[test]
fn a_trap_stops_only_when_a_chosen_condition_holds() {
    for (conditions, a, b) in [
        (0x10, 0xFFFF_FFFF, 0),
        (0x08, 1, 0),
        (0x04, 7, 7),
        (0x02, 0, 0xFFFF_FFFF),
        (0x01, 0xFFFF_FFFF, 0),
    ] {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[4] = a;
        machine.context.cpu.gpr[5] = b;
        let trapped = machine.execute(x_form(31, conditions, 4, 5, 4));
        assert!(trapped.is_err(), "{conditions:#x}");
    }
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[4] = 7;
    machine.context.cpu.gpr[5] = 7;
    machine.run_word(x_form(31, 0x10, 4, 5, 4));
    assert_eq!(machine.context.cpu.pc, NEXT);
}

#[test]
fn further_integer_forms_reach_the_right_registers() {
    let mut machine = Machine::new(&[]);
    for (field, value) in machine.context.cpu.cr.iter_mut().zip(1..) {
        *field = value;
    }
    machine.run_word(0x7D80_0026); // mfcr r12
    assert_eq!(machine.context.cpu.gpr[12], 0x1234_5678);
    machine.context.cpu.gpr[0] = 0x8000_0000;
    machine.context.cpu.gpr[8] = 2;
    machine.run_word(0x7D40_4096); // mulhw r10,r0,r8
    assert_eq!(machine.context.cpu.gpr[10], 0xFFFF_FFFF);
    machine.context.cpu.gpr[7] = DATA + 0x20;
    machine.context.cpu.gpr[8] = 4;
    machine.memory.write16(DATA + 0x24, 0x8123, 0).unwrap();
    machine.run_word(0x7C87_422E); // lhzx r4,r7,r8
    assert_eq!(machine.context.cpu.gpr[4], 0x8123);
    machine.context.cpu.gpr[9] = DATA + 0x20;
    machine.context.cpu.gpr[10] = 6;
    machine.memory.write16(DATA + 0x26, 0xFEDC, 0).unwrap();
    machine.run_word(0x7C09_526E); // lhzux r0,r9,r10
    assert_eq!(machine.context.cpu.gpr[0], 0xFEDC);
    assert_eq!(machine.context.cpu.gpr[9], DATA + 0x26);
    machine.context.cpu.gpr[8] = DATA + 0x240;
    machine.memory.write16(DATA + 0x28, 0xFF80, 0).unwrap();
    machine.run_word(0xACE8_FDE8); // lhau r7,-536(r8)
    assert_eq!(machine.context.cpu.gpr[7], 0xFFFF_FF80);
    assert_eq!(machine.context.cpu.gpr[8], DATA + 0x28);
    machine.context.cpu.gpr[9] = 0x8000_0001;
    machine.context.cpu.gpr[0] = 1;
    machine.run_word(0x7D2A_0630); // sraw r10,r9,r0
    assert_eq!(machine.context.cpu.gpr[10], 0xC000_0000);
    assert_eq!(machine.context.cpu.xer & CARRY, CARRY);
    machine.context.cpu.gpr[12] = DATA + 0x20;
    machine.context.cpu.gpr[27] = 8;
    machine.set_word(DATA + 0x28, 0x1234_5678);
    machine.run_word(0x7D6C_D86E); // lwzux r11,r12,r27
    assert_eq!(machine.context.cpu.gpr[11], 0x1234_5678);
    assert_eq!(machine.context.cpu.gpr[12], DATA + 0x28);
    machine.context.cpu.gpr[5] = 0x89AB_CDEF;
    machine.context.cpu.gpr[27] = DATA + 0x20;
    machine.context.cpu.gpr[10] = 12;
    machine.run_word(0x7CBB_516E); // stwux r5,r27,r10
    assert_eq!(machine.word(DATA + 0x2C), 0x89AB_CDEF);
    assert_eq!(machine.context.cpu.gpr[27], DATA + 0x2C);
}

#[test]
fn implementation_control_registers_can_be_written() {
    let mut machine = Machine::new(&[]);
    for word in [0x7D62_E3A6, 0x7D83_E3A6, 0x7C04_E3A6, 0x7C05_E3A6] {
        machine.run_word(word);
        assert_eq!(machine.context.cpu.pc, NEXT);
    }
    machine.run_word(x_form(19, 0, 0, 0, 150)); // isync
    assert_eq!(machine.context.cpu.pc, NEXT);
}

#[test]
fn reserved_fields_of_every_family_are_refused() {
    let mut words = vec![
        d_form(10, 5, 3, 1),
        d_form(10, 6, 3, 1),
        d_form(11, 5, 3, 1),
        d_form(11, 6, 3, 1),
        x_form(31, 5, 3, 5, 0),
        x_form(31, 6, 3, 5, 0),
        x_form(31, 5, 3, 5, 32),
        x_form(31, 6, 3, 5, 32),
        x_form(19, 1, 0, 0, 150),
        x_form(19, 0, 1, 0, 150),
        x_form(19, 0, 0, 1, 150),
        x_form(63, 3, 1, 5, 12),
        x_form(63, 3, 1, 5, 15),
        x_form(63, 3, 1, 5, 72),
        x_form(63, 5, 3, 5, 0),
        x_form(63, 6, 3, 5, 0),
        x_form(63, 4, 3, 5, 0) | RECORD,
        x_form(59, 3, 4, 5, 20) | RECORD,
        x_form(4, 10, 5, 10, 40),
        a_form(4, 5, 0, 4, 3, 21),
        a_form(4, 5, 0, 4, 3, 20),
        a_form(4, 5, 0, 4, 3, 18),
        x_form(4, 10, 5, 10, 72),
        x_form(63, 30, 1, 30, 14),
        0xFC1E_02F3,
        a_form(63, 0, 30, 1, 11, 25),
        0xFC20_0A11,
        x_form(63, 1, 1, 1, 264),
        0xFFC0_F01D,
        0xFDA0_6B3B,
        0xFD49_6A3D,
        0xEE4D_95FD,
        0xFDAA_682B,
        a_form(63, 13, 10, 13, 1, 21),
        0xFC21_0025,
        a_form(63, 1, 1, 0, 1, 18),
    ];
    // Branch hints of bclr and bcctr.
    for extended in [16, 528] {
        words.extend([4, 8, 16].map(|hint| x_form(19, 20, 0, hint, extended)));
    }
    words.extend([25, 18, 20, 21].map(|short| a_form(59, 3, 4, 5, 6, short)));
    words.extend([12, 15, 20, 72].map(|extended| x_form(63, 3, 0, 5, extended) | RECORD));
    words.extend([592, 560, 624, 40].map(|extended| x_form(4, 1, 2, 3, extended) | RECORD));
    let mut machine = Machine::new(&[]);
    for word in words {
        refused(&mut machine, word);
    }
}
