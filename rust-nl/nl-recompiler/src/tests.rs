use std::fs;
use std::path::Path;

use crate::shard::{Block, shard};
use crate::translate::translate;

const START: u32 = 0x1000;

fn word(opcode: u32, t: u32, a: u32, low: u32) -> u32 {
    opcode << 26 | t << 21 | a << 16 | low & 0xFFFF
}

fn registers(opcode: u32, [t, a, b, c]: [u32; 4], extended: u32) -> u32 {
    word(opcode, t, a, b << 11 | c << 6 | extended << 1)
}

/// Each instruction in at least one form. Memory is reached through register 4
/// with an offset in register 5, and numbers are in registers 7 to 9.
fn every_instruction() -> Vec<u32> {
    let mut words = Vec::new();
    for immediate in [0x7FFF, 0x8000, 0xFFFF] {
        for opcode in [7, 8, 12, 13, 14, 15, 24, 25, 26, 27, 28, 29] {
            words.push(word(opcode, 3, 7, immediate));
        }
        words.extend([word(10, 8, 7, immediate), word(11, 8, 7, immediate)]);
    }
    words.extend([word(14, 3, 0, 5), word(15, 3, 0, 5)]);
    for (shift, first, last) in [(0, 0, 31), (8, 24, 7), (31, 5, 5), (3, 16, 28)] {
        for record in [0, 1] {
            let mask = first << 6 | last << 1 | record;
            words.push(word(20, 7, 3, shift << 11 | mask));
            words.push(word(21, 7, 3, shift << 11 | mask));
            words.push(word(23, 7, 3, 8 << 11 | mask));
            words.push(word(31, 7, 3, shift << 11 | 824 << 1 | record));
        }
    }
    for record in [0, 1] {
        for extended in [
            8, 10, 11, 24, 28, 40, 60, 75, 124, 136, 138, 235, 266, 316, 412, 444, 459, 491, 536,
            792, 1003,
        ] {
            words.push(registers(31, [3, 7, 8, 0], extended) | record);
        }
        for extended in [26, 104, 200, 202, 712, 714, 922, 954] {
            words.push(registers(31, [3, 7, 0, 0], extended) | record);
        }
    }
    words.extend([0, 32].map(|extended| registers(31, [8, 7, 8, 0], extended)));
    words.extend([1, 2, 4, 8, 16].map(|conditions| registers(31, [conditions, 7, 8, 0], 4)));
    words.extend([19, 339, 467].map(|extended| {
        let link_register = if extended == 19 { 0 } else { 8 };
        registers(31, [3, link_register, 0, 0], extended)
    }));
    words.extend([339, 467].map(|extended| registers(31, [3, 9, 0, 0], extended)));
    words.push(registers(31, [3, 898 & 31, 898 >> 5, 0], 467));
    words.extend([54, 86, 1014].map(|extended| registers(31, [0, 4, 5, 0], extended)));
    for extended in [
        20, 23, 55, 87, 119, 151, 183, 215, 247, 279, 311, 343, 375, 407, 439, 534, 535, 567, 662,
        663, 695, 983,
    ] {
        words.push(registers(31, [3, 4, 5, 0], extended));
    }
    words.push(registers(31, [3, 4, 5, 0], 150) | 1);
    for bytes in [0, 1, 7] {
        words.extend([597, 725].map(|extended| registers(31, [28, 4, bytes, 0], extended)));
    }
    for opcode in (32..=55).filter(|&opcode| opcode != 51) {
        words.extend([0x10, 0xFFF0].map(|displacement| word(opcode, 28, 4, displacement)));
    }
    for packing in [0, 2, 3, 4, 5] {
        for single in [0, 1] {
            let low = single << 15 | packing << 12 | 0xFF8;
            words.extend([word(56, 3, 4, low), word(60, 3, 4, low)]);
            if packing == 0 {
                words.extend([word(57, 3, 4, low), word(61, 3, 4, low)]);
            }
        }
    }
    for options in [0x00, 0x02, 0x04, 0x08, 0x0A, 0x0C, 0x10, 0x12, 0x14] {
        words.push(word(16, options, 6, 0x40));
        words.push(word(16, options, 6, 0xFFC1));
        words.push(registers(19, [options, 6, 0, 0], 16));
        if options & 4 != 0 {
            words.push(registers(19, [options, 6, 0, 0], 528) | 1);
        }
    }
    words.extend([18 << 26 | 0x100, 18 << 26 | 0x03FF_FF01, 18 << 26 | 0x2002]);
    words.push(registers(19, [0; 4], 150));
    words.extend([193, 289].map(|extended| registers(19, [5, 6, 11, 0], extended)));

    for opcode in [59, 63] {
        for extended in [18, 20, 21] {
            words.push(registers(opcode, [3, 7, 8, 0], extended));
        }
        words.push(registers(opcode, [3, 7, 0, 9], 25));
        for extended in [28, 29, 30] {
            words.push(registers(opcode, [3, 7, 8, 9], extended));
        }
    }
    words.push(registers(59, [3, 0, 8, 0], 24));
    words.push(registers(63, [3, 7, 8, 9], 23));
    words.push(registers(63, [8, 7, 8, 0], 0));
    for extended in [12, 14, 15, 26, 40, 72, 136, 264] {
        words.push(registers(63, [3, 0, 8, 0], extended));
    }
    for extended in [528, 560, 592, 624, 18, 20, 21] {
        words.push(registers(4, [3, 7, 8, 0], extended));
    }
    for extended in [12, 13, 25] {
        words.push(registers(4, [3, 7, 0, 9], extended));
    }
    for extended in [10, 11, 14, 15, 23, 28, 29, 30, 31] {
        words.push(registers(4, [3, 7, 8, 9], extended));
    }
    for extended in [26, 40, 72] {
        words.push(registers(4, [3, 0, 8, 0], extended));
    }
    words.push(registers(4, [8, 7, 8, 0], 32));
    words
}

fn block(start: u32, instructions: &[u32]) -> Block<'_> {
    Block {
        start,
        instructions,
        moved_branches: &[],
        checked_words: &[],
        hooked: false,
    }
}

/// `recompiled_code_test` builds this file and compares each instruction with
/// the runtime's interpreter.
#[test]
fn the_fixture_is_current() {
    let words = every_instruction();
    let blocks: Vec<_> = (START..)
        .step_by(4)
        .zip(words.chunks(1))
        .map(|(start, instructions)| block(start, instructions))
        .collect();
    let source = shard(0, &blocks).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/instructions.rs");
    let current = fs::read_to_string(&path).unwrap_or_default();
    if current.replace("\r\n", "\n") != source {
        fs::write(&path, source).unwrap();
        panic!("the fixture was out of date and is written anew");
    }
}

#[test]
fn unknown_forms_are_refused() {
    let unsupported = Err("unsupported PowerPC instruction");
    for word in [
        0,
        word(10, 1, 7, 0),
        word(62, 3, 4, 0),
        word(56, 3, 4, 1 << 12),
        registers(31, [3, 7, 8, 0], 0) | 1,
        registers(31, [3, 7, 1, 0], 26),
        registers(31, [3, 1, 0, 0], 339),
        registers(31, [3, 4, 5, 0], 597),
        registers(31, [3, 4, 5, 0], 150),
        registers(31, [3, 3, 5, 0], 55),
        registers(59, [3, 7, 8, 0], 21) | 1,
        registers(63, [3, 7, 8, 9], 21),
        registers(19, [0x14, 0, 4, 0], 16),
    ] {
        assert_eq!(translate(word, START, None), unsupported, "{word:08X}");
    }
    let update = Err("reserved update form");
    assert_eq!(translate(word(33, 3, 3, 0), START, None), update);
    assert_eq!(translate(word(37, 3, 0, 0), START, None), update);
    assert!(translate(word(49, 3, 3, 0), START, None).is_ok());
    assert!(translate(registers(19, [0x10, 0, 0, 0], 528), START, None).is_err());
    assert!(translate(word(14, 3, 3, 0), START, Some(0)).is_err());
}

/// Real instructions with one reserved bit or field changed.
#[test]
fn reserved_forms_are_refused() {
    for word in [
        0x28A3_0001,
        0x28C3_0001,
        0x2CA3_0001,
        0x2CC3_0001,
        0x7CA3_2800,
        0x7CC3_2800,
        0x7CA3_2840,
        0x7CC3_2840,
        0x4C20_012C,
        0x4C01_012C,
        0x4C00_092C,
        0x4E80_2020,
        0x4E80_4020,
        0x4E80_8020,
        0x4E80_2420,
        0x4E80_4420,
        0x4E80_8420,
        0xFC61_2818,
        0xFC61_281E,
        0xFC61_2890,
        0xFCA3_2800,
        0xFCC3_2800,
        0xFC83_2801,
        0xEC64_2829,
        0xFC60_2819,
        0xFC60_281F,
        0xFC64_2829,
        0xFC60_2891,
        0x1022_1CA1,
        0x135B_E4E1,
        0x13DD_FC61,
        0x1020_1051,
        0x1023_1050,
        0xEC64_29A4,
        0xEC64_29A8,
        0xEC64_29AA,
        0xEC09_5079,
        0x10A6_01D9,
        0x1109_02B3,
        0x10A6_19D8,
        0x1109_1AB2,
        0x1007_482B,
        0x1007_48EA,
        0x1274_A829,
        0x1274_A8E8,
        0x12D7_C679,
        0x7C00_24AA,
        0x7D09_44AA,
        0x7FE1_64AA,
        0x7C84_5C14,
        0x7C63_0994,
        0x7C63_0D94,
        0x7CC0_0991,
        0x7C63_0D91,
        0x7CE4_37D4,
        0xFDA0_6B3B,
        0xFFC1_F01C,
        0xFFC0_F01D,
        0xFC21_0A10,
        0xFC20_0A11,
        0xFC1E_0AF2,
        0xFC1E_02F3,
        0xFDAA_686A,
        0xFDAA_682B,
        0xFC21_0064,
        0xFC21_0025,
        0x7D69_00AF,
        0xFD49_6A3D,
        0xEE4D_95FD,
        0x7D7B_42AF,
        0x7D2B_0F34,
        0xDDA0_0008,
        0x7FA7_DB2F,
    ] {
        assert!(translate(word, START, None).is_err(), "{word:08X}");
    }
}

#[test]
fn a_shard_names_every_block_it_cannot_write() {
    let refusals = shard(0, &[block(0x1000, &[0]), block(0x1004, &[0x4E80_0020, 0])]).unwrap_err();
    let lines: Vec<_> = refusals.lines().collect();
    assert_eq!(
        lines,
        [
            "  0x00001000: instruction 0x00001000 (0x00000000): unsupported PowerPC instruction",
            "  0x00001004: instruction 0x00001004 (0x4E800020): branch must end its block",
        ]
    );
}

#[test]
fn moved_branches_checks_and_hooks_reach_the_source() {
    let source = shard(
        12,
        &[Block {
            moved_branches: &[(0x1004, 0x0300_0000)],
            checked_words: &[(0x1000, 0x6000_0000)],
            hooked: true,
            ..block(0x1000, &[0x6000_0000, 0x4800_0001])
        }],
    )
    .unwrap();
    for part in [
        "relocated_target(memory, 0x00001004, 0x48000001, 0x03000000), true);",
        "static HOOK_00001000: Hook = Hook::new(0x00001000, || Hook::find(0x00001000));",
        "let original = cpu.runs_original(0x00001000, 0x00001008);",
        "0x00001000 => break 'b00001000,",
        "if !(cpu.has_time(2) && (original || ",
        "cpu.may_run(flat, 0x00001000, 2, &[(0x00001000, 0x60000000)]))) {",
        "if !HOOK_00001000.run(cpu, memory) {",
        "block_00001000(cpu, flat);",
        "fn dispatch_recompiled_blocks_0012(",
        "fn register_recompiled_blocks_0012(",
        "(0x00001000, 2),",
    ] {
        assert!(source.contains(part), "{part}");
    }
}

#[test]
fn a_block_jumps_right_to_itself_and_to_later_blocks() {
    let source = shard(
        0,
        &[
            // bdnz to itself, or on to the next block
            block(0x1000, &[0x4200_0000]),
            // b back to the first block
            block(0x1004, &[0x4BFF_FFFC]),
        ],
    )
    .unwrap();
    assert!(source.contains("if cpu.pc != 0x00001000 {\n    break;\n}"));
    assert!(source.contains("if cpu.pc == 0x00001004 {\n    break 'b00001004;\n}"));
    assert!(!source.contains("if cpu.pc == 0x00001000 {"));
}

#[test]
fn a_call_comes_back_and_a_return_leaves() {
    let source = shard(
        0,
        &[
            block(0x1000, &[0x4800_1001]),
            block(0x1004, &[0x4E80_0421]),
            block(0x1008, &[0x4E80_0020]),
        ],
    )
    .unwrap();
    for after in ["1004", "1008"] {
        let call =
            format!("if cpu.call(memory, 0x0000{after}) {{\n    break 'b0000{after};\n}}\nreturn;");
        assert!(source.contains(&call), "{after}");
    }
    assert!(source.contains("block_00001008(cpu, flat);\nreturn;\n"));
}

#[test]
fn a_block_that_falls_through_ends_after_its_last_instruction() {
    let source = shard(0, &[block(0x1000, &[0x3860_0005])]).unwrap();
    assert!(source.contains("    addi(cpu, 3, 0, 5);\n}\n"));
}

#[test]
fn instruction_fields_come_from_their_bits() {
    use crate::Instruction;

    let addi = Instruction(0x3860_FFFB);
    assert_eq!((addi.t(), addi.a(), addi.signed()), (3, 0, -5));
    let mr = Instruction(0x7C9F_2378);
    assert_eq!((mr.t(), mr.a(), mr.b()), (4, 31, 4));
    let beq = Instruction(0x4182_0008);
    assert_eq!((beq.t(), beq.a()), (12, 2));
    assert_eq!(Instruction(0x7C08_02A6).special_register(), 8);
    assert!(Instruction(0x7C9F_2379).record());
    let lhzu = Instruction(0xA4EA_0002);
    assert_eq!(
        (lhzu.opcode(), lhzu.t(), lhzu.a(), lhzu.signed()),
        (41, 7, 10, 2)
    );
    let stfsx = Instruction(0x7FDD_052E);
    assert_eq!((stfsx.opcode(), stfsx.extended()), (31, 663));
    assert_eq!((stfsx.t(), stfsx.a(), stfsx.b()), (30, 29, 0));
    let load = Instruction(0xE0E7_0000);
    assert_eq!((load.opcode(), load.t(), load.a()), (56, 7, 7));
    assert!(!load.packed_single());
    assert_eq!((load.packing(), load.packed_displacement()), (0, 0));
    assert_eq!(Instruction(0xF1A1_0010).packed_displacement(), 16);
    let muls = Instruction(0x11A7_0598);
    assert_eq!((muls.short_extended(), muls.c()), (12, 22));
    let rotate = Instruction(0x5483_3A2E);
    assert_eq!(
        (rotate.unsigned(), rotate.condition_field()),
        (0x3A2E, Some(1))
    );
    assert_eq!((rotate.b(), rotate.c(), rotate.mask_end()), (7, 8, 23));
    assert_eq!(Instruction(0xFC43_2028).short_extended(), 20);
}
