use super::{NEXT, RECORD, d_form, refused, x_form};
use crate::tests::harness::{DATA, Machine, READ_WRITE};

#[test]
fn loads_stores_and_special_registers_move_words() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA + 0x40;
    machine.context.cpu.lr = 0xAABB_CCDD;
    machine.run_word(0x3860_0005); // addi r3,0,5
    assert_eq!(
        (machine.context.cpu.gpr[3], machine.context.cpu.pc),
        (5, NEXT)
    );
    machine.run_word(0x9061_0000); // stw r3,0(r1)
    assert_eq!(machine.word(DATA + 0x40), 5);
    machine.run_word(0x8081_0000); // lwz r4,0(r1)
    assert_eq!(machine.context.cpu.gpr[4], 5);
    machine.run_word(0x9421_FFE8); // stwu r1,-24(r1)
    assert_eq!(machine.context.cpu.gpr[1], DATA + 0x28);
    assert_eq!(machine.word(DATA + 0x28), DATA + 0x40);
    machine.context.cpu.gpr[4] = 0xA5A5_000F;
    machine.run_word(0x7C9F_2378); // or r31,r4,r4
    assert_eq!(machine.context.cpu.gpr[31], 0xA5A5_000F);
    machine.run_word(0x7C08_02A6); // mflr r0
    assert_eq!(machine.context.cpu.gpr[0], 0xAABB_CCDD);
    machine.context.cpu.gpr[0] = 0x1122_3344;
    machine.run_word(0x7C08_03A6); // mtlr r0
    assert_eq!(machine.context.cpu.lr, 0x1122_3344);
    machine.context.cpu.ctr = 0x5566_7788;
    machine.run_word(0x7CA9_02A6); // mfctr r5
    assert_eq!(machine.context.cpu.gpr[5], 0x5566_7788);
    machine.context.cpu.gpr[5] = 0x99AA_BBCC;
    machine.run_word(0x7CA9_03A6); // mtctr r5
    assert_eq!(machine.context.cpu.ctr, 0x99AA_BBCC);
    assert_eq!(machine.context.cpu.instruction_count, 9);
    assert_eq!(machine.context.history_size, 9);
}

#[test]
fn words_and_doubles_may_be_unaligned() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA + 0x40;
    machine.set_word(DATA + 0x40, 0x0102_0304);
    machine.run_word(0x8081_0001); // lwz r4,1(r1)
    assert_eq!(machine.context.cpu.gpr[4], 0x0203_0400);
    machine.run_word(0x8461_0001); // lwzu r3,1(r1)
    assert_eq!(machine.context.cpu.gpr[3], 0x0203_0400);
    assert_eq!(machine.context.cpu.gpr[1], DATA + 0x41);
    machine.context.cpu.gpr[1] = DATA + 0x40;
    machine.context.cpu.gpr[2] = 1;
    machine.run_word(x_form(31, 5, 1, 2, 23)); // lwzx r5,r1,r2
    assert_eq!(machine.context.cpu.gpr[5], 0x0203_0400);
    machine.context.cpu.gpr[3] = 0xDEAD_BEEF;
    machine.run_word(0x9061_0001); // stw r3,1(r1)
    assert_eq!(machine.word(DATA + 0x41), 0xDEAD_BEEF);
    machine.context.cpu.fpr[1][0] = 0x1122_3344_5566_7788;
    machine.run_word(0xD821_0001); // stfd f1,1(r1)
    machine.run_word(0xC841_0001); // lfd f2,1(r1)
    assert_eq!(machine.context.cpu.fpr[2][0], 0x1122_3344_5566_7788);
    machine.run_word(0x9421_FFE9); // stwu r1,-23(r1)
    assert_eq!(machine.context.cpu.gpr[1], DATA + 0x29);
    assert_eq!(machine.word(DATA + 0x29), DATA + 0x40);
}

#[test]
fn indexed_loads_and_stores_reach_both_registers() {
    let mut machine = Machine::new(&[]);
    let gpr = &mut machine.context.cpu.gpr;
    (gpr[1], gpr[2], gpr[3]) = (DATA + 0x20, 4, 0xA1B2_C3D4);
    machine.set_word(DATA + 0x24, 0x1122_3344);
    machine.memory.write8(DATA + 0x28, 0xAB, 0).unwrap();
    machine.run_word(x_form(31, 4, 1, 2, 23)); // lwzx
    assert_eq!(machine.context.cpu.gpr[4], 0x1122_3344);
    machine.context.cpu.gpr[9] = DATA + 0x28;
    machine.context.cpu.gpr[0] = 0;
    machine.run_word(0x7D69_00AE); // lbzx r11,r9,r0
    assert_eq!(machine.context.cpu.gpr[11], 0xAB);
    machine.memory.write16(DATA + 0x26, 0x8001, 0).unwrap();
    machine.context.cpu.gpr[27] = DATA + 0x20;
    machine.context.cpu.gpr[8] = 6;
    machine.run_word(0x7D7B_42AE); // lhax r11,r27,r8
    assert_eq!(machine.context.cpu.gpr[11], 0xFFFF_8001);
    machine.run_word(x_form(31, 3, 1, 2, 151)); // stwx
    assert_eq!(machine.word(DATA + 0x24), 0xA1B2_C3D4);
    machine.context.cpu.gpr[2] = 0x10;
    machine.run_word(x_form(31, 3, 1, 2, 215)); // stbx
    assert_eq!(machine.memory.read8(DATA + 0x30, 0).unwrap(), 0xD4);
    let gpr = &mut machine.context.cpu.gpr;
    (gpr[7], gpr[27], gpr[29]) = (DATA + 0x40, 2, 0xA1B2_C3D4);
    machine.run_word(0x7FA7_DB2E); // sthx r29,r7,r27
    assert_eq!(machine.memory.read16(DATA + 0x42, 0).unwrap(), 0xC3D4);
    machine.context.cpu.gpr[31] = DATA + 0x24;
    machine.run_word(x_form(31, 8, 31, 4, 597)); // lswi r8,r31,4
    assert_eq!(machine.context.cpu.gpr[8], 0xA1B2_C3D4);
    machine.context.cpu.gpr[7] = DATA + 0x50;
    machine.run_word(x_form(31, 8, 7, 4, 725)); // stswi r8,r7,4
    assert_eq!(machine.word(DATA + 0x50), 0xA1B2_C3D4);
}

#[test]
fn displaced_loads_extend_and_update_their_base() {
    let base = DATA + 0x20;
    // Word, address and halfword put there, target, result, base after.
    let cases = [
        (d_form(42, 8, 1, 0x14), 0x34, 0xFF80, 8, 0xFFFF_FF80, base),
        (d_form(40, 9, 1, 0x14), 0x34, 0xFF80, 9, 0x0000_FF80, base),
        (
            d_form(33, 7, 1, 12),
            0x2C,
            0x5566,
            7,
            0x5566_0000,
            DATA + 0x2C,
        ),
        (
            d_form(41, 7, 1, 12),
            0x2C,
            0x8123,
            7,
            0x0000_8123,
            DATA + 0x2C,
        ),
        (d_form(34, 5, 1, 8), 0x28, 0xAB00, 5, 0xAB, base),
        (d_form(35, 6, 1, 8), 0x28, 0xAB00, 6, 0xAB, DATA + 0x28),
        (d_form(42, 7, 1, 1), 0x21, 0x8123, 7, 0xFFFF_8123, base),
    ];
    for (word, offset, half, target, result, after) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[1] = base;
        machine.memory.write16(DATA + offset, half, 0).unwrap();
        machine.run_word(word);
        let gpr = machine.context.cpu.gpr;
        assert_eq!((gpr[target], gpr[1]), (result, after), "{word:#010x}");
    }
}

#[test]
fn displaced_stores_write_their_width_and_update_their_base() {
    let base = DATA + 0x20;
    // Word, offset, the word found there, base after.
    let cases = [
        (d_form(38, 3, 1, 8), 0x28, 0xD400_0000, base),
        (d_form(39, 3, 1, 8), 0x28, 0xD400_0000, DATA + 0x28),
        (d_form(44, 3, 1, 12), 0x2C, 0xC3D4_0000, base),
        (d_form(45, 3, 1, 12), 0x2C, 0xC3D4_0000, DATA + 0x2C),
    ];
    for (word, offset, stored, after) in cases {
        let mut machine = Machine::new(&[]);
        machine.context.cpu.gpr[1] = base;
        machine.context.cpu.gpr[3] = 0xA1B2_C3D4;
        machine.run_word(word);
        assert_eq!(machine.word(DATA + offset), stored, "{word:#010x}");
        assert_eq!(machine.context.cpu.gpr[1], after, "{word:#010x}");
    }
}

#[test]
fn several_registers_load_and_store_at_once() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA + 0x40;
    machine.set_word(DATA + 0x40, 0x0102_0304);
    machine.set_word(DATA + 0x44, 0x0506_0708);
    machine.run_word(d_form(46, 30, 1, 0)); // lmw r30
    assert_eq!(machine.context.cpu.gpr[30..], [0x0102_0304, 0x0506_0708]);
    machine.context.cpu.gpr[30..].copy_from_slice(&[0xCAFE_BABE, 0x0BAD_F00D]);
    machine.run_word(d_form(47, 30, 1, 8)); // stmw r30
    assert_eq!(machine.word(DATA + 0x48), 0xCAFE_BABE);
    assert_eq!(machine.word(DATA + 0x4C), 0x0BAD_F00D);
}

#[test]
fn update_forms_without_a_base_of_their_own_change_nothing() {
    for word in [
        d_form(33, 3, 0, 0),
        d_form(33, 3, 3, 0),
        d_form(35, 3, 0, 0),
        d_form(35, 3, 3, 0),
        d_form(37, 3, 0, 0),
        d_form(39, 3, 0, 0),
        d_form(45, 3, 0, 0),
        d_form(41, 7, 7, 2),
        d_form(55, 13, 0, 8),
    ] {
        let mut machine = Machine::new(&[]);
        machine.map(0, 16, READ_WRITE);
        machine.context.cpu.gpr[3] = 0x4444_4444;
        machine.context.cpu.gpr[7] = DATA + 0x40;
        machine.context.cpu.fpr[13][0] = u64::MAX;
        let before = machine.context.cpu.gpr;
        assert!(machine.execute(word).is_err(), "{word:#010x}");
        assert_eq!(machine.context.cpu.gpr, before, "{word:#010x}");
        assert_eq!(machine.memory.read64(0, 0).unwrap(), 0, "{word:#010x}");
        assert_eq!(machine.memory.read64(8, 0).unwrap(), 0, "{word:#010x}");
    }
}

#[test]
fn recorded_indexed_and_string_forms_are_refused_before_memory() {
    let mut machine = Machine::new(&[]);
    let gpr = &mut machine.context.cpu.gpr;
    (gpr[1], gpr[7], gpr[9], gpr[27]) = (0x3000_0000, 0x3000_0000, 0x3000_0000, 2);
    for word in [
        0x7D69_00AF,
        x_form(31, 11, 27, 8, 343) | RECORD,
        x_form(31, 29, 7, 27, 407) | RECORD,
        x_form(31, 30, 27, 0, 663) | RECORD,
        // An lswi that overwrites its address, wraps onto it or names r0.
        x_form(31, 0, 0, 4, 597),
        x_form(31, 8, 9, 8, 597),
        x_form(31, 31, 1, 12, 597),
    ] {
        refused(&mut machine, word);
    }
}

#[test]
fn a_cache_line_is_zeroed_as_a_whole() {
    let mut machine = Machine::new(&[]);
    for offset in (0x1C..0x44).step_by(4) {
        machine.set_word(DATA + offset, 0xFFFF_FFFF);
    }
    machine.context.cpu.gpr[7] = DATA + 0x27;
    machine.run_word(0x7C00_3FEC); // dcbz 0,r7
    for offset in (0x20..0x40).step_by(4) {
        assert_eq!(machine.word(DATA + offset), 0, "{offset:#x}");
    }
    assert_eq!(machine.word(DATA + 0x1C), 0xFFFF_FFFF);
    assert_eq!(machine.word(DATA + 0x40), 0xFFFF_FFFF);
}

#[test]
fn string_load_may_end_just_before_its_address_register() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[9] = DATA + 0x40;
    machine.set_word(DATA + 0x40, 0x0102_0304);
    machine.run_word(x_form(31, 8, 9, 4, 597)); // lswi r8,r9,4
    assert_eq!(machine.context.cpu.gpr[8], 0x0102_0304);
    refused(&mut machine, x_form(31, 8, 9, 5, 597));
}
