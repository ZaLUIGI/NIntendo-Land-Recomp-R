use super::{a_form, d_form, double, lane, lanes, refused, set_lanes, x_form};
use crate::tests::harness::{CODE, DATA, Machine};

#[test]
fn single_loads_widen_and_update_their_base() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA;
    machine.set_word(DATA, 1.5f32.to_bits());
    machine
        .memory
        .write64(DATA + 8, 0x7FF8_1234_5678_9ABC, 0)
        .unwrap();
    machine.run_word(d_form(48, 2, 1, 0)); // lfs
    assert_eq!(lane(&machine, 2), 1.5);
    machine.set_word(DATA + 4, 2.5f32.to_bits());
    machine.run_word(d_form(49, 1, 1, 4)); // lfsu
    assert_eq!(
        (lane(&machine, 1), machine.context.cpu.gpr[1]),
        (2.5, DATA + 4)
    );
    machine.context.cpu.gpr[1] = DATA;
    machine.run_word(d_form(50, 3, 1, 8)); // lfd
    assert_eq!(machine.context.cpu.fpr[3][0], 0x7FF8_1234_5678_9ABC);
    machine.context.cpu.gpr[12] = DATA + 0x20;
    machine.context.cpu.gpr[26] = 8;
    machine.set_word(DATA + 0x28, 1.25f32.to_bits());
    machine.run_word(0x7CEC_D42E); // lfsx f7,r12,r26
    assert_eq!(lane(&machine, 7), 1.25);
    machine.context.cpu.gpr[11] = 12;
    machine.set_word(DATA + 0x2C, (-2.5f32).to_bits());
    machine.run_word(0x7DAC_5C6E); // lfsux f13,r12,r11
    assert_eq!(
        (lane(&machine, 13), machine.context.cpu.gpr[12]),
        (-2.5, DATA + 0x2C)
    );
    machine.context.cpu.gpr[1] = DATA;
    machine.set_word(DATA + 48, 1);
    machine.run_word(d_form(48, 5, 1, 48));
    assert_eq!(machine.context.cpu.fpr[5], [0x36A0_0000_0000_0000; 2]);
}

#[test]
fn a_word_survives_a_single_load_and_store() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA;
    for word in [
        0x000D_423F,
        0x8000_0001,
        0x7FA0_0001,
        0xFF80_0000,
        0x8000_0000,
    ] {
        machine.set_word(DATA + 48, word);
        machine.run_word(d_form(48, 5, 1, 48));
        machine.run_word(d_form(52, 5, 1, 52));
        assert_eq!(machine.word(DATA + 52), word, "{word:#010x}");
    }
}

#[test]
fn float_stores_keep_their_bits_and_update_their_base() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[1] = DATA;
    machine.context.cpu.fpr[4][0] = double(1.0 / 3.0);
    machine.run_word(d_form(52, 4, 1, 16)); // stfs, truncating
    assert_eq!(machine.word(DATA + 16), 0x3EAA_AAAA);
    machine.run_word(d_form(53, 4, 1, 32)); // stfsu
    assert_eq!(
        (machine.context.cpu.gpr[1], machine.word(DATA + 32)),
        (DATA + 32, 0x3EAA_AAAA)
    );
    machine.context.cpu.gpr[1] = DATA;
    machine.context.cpu.fpr[5][0] = 0xFFF8_1234_5678_9ABC;
    machine.run_word(d_form(54, 5, 1, 24)); // stfd
    assert_eq!(
        machine.memory.read64(DATA + 24, 0).unwrap(),
        0xFFF8_1234_5678_9ABC
    );
    machine.context.cpu.gpr[9] = DATA - 0x468;
    machine.context.cpu.fpr[13][0] = 0x0123_4567_89AB_CDEF;
    machine.run_word(0xDDA9_04E8); // stfdu f13,0x4E8(r9)
    assert_eq!(machine.context.cpu.gpr[9], DATA + 0x80);
    assert_eq!(
        machine.memory.read64(DATA + 0x80, 0).unwrap(),
        0x0123_4567_89AB_CDEF
    );
    machine.context.cpu.gpr[27] = DATA + 0x40;
    machine.context.cpu.gpr[0] = 8;
    machine.context.cpu.fpr[30][0] = double(3.25);
    machine.run_word(x_form(31, 30, 27, 0, 663)); // stfsx
    assert_eq!(machine.word(DATA + 0x48), 3.25f32.to_bits());
    machine.context.cpu.gpr[9] = DATA + 0x20;
    machine.context.cpu.gpr[4] = 4;
    machine.context.cpu.fpr[9][0] = double(1.5);
    machine.run_word(0x7D29_256E); // stfsux f9,r9,r4
    assert_eq!(machine.word(DATA + 0x24), 1.5f32.to_bits());
    assert_eq!(machine.context.cpu.gpr[9], DATA + 0x24);
    machine.context.cpu.gpr[1] = DATA;
    machine.context.cpu.gpr[2] = 32;
    machine.context.cpu.fpr[11][0] = 0xABCD_EF12_8765_4321;
    machine.run_word(x_form(31, 11, 1, 2, 983)); // stfiwx
    assert_eq!(machine.word(DATA + 32), 0x8765_4321);
}

#[test]
fn quantized_loads_and_stores_move_one_or_two_singles() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.gpr[7] = DATA + 0x50;
    machine.set_word(DATA + 0x50, 1.25f32.to_bits());
    machine.set_word(DATA + 0x54, (-4.5f32).to_bits());
    machine.run_word(0xE0E7_0000); // psq_l f7,0(r7),0,GQR0
    assert_eq!(lanes(&machine, 7), [1.25, -4.5]);
    machine.run_word(0xE0E7_8000); // W=1
    assert_eq!(lanes(&machine, 7), [1.25, 1.0]);
    machine.context.cpu.gpr[1] = DATA + 0x60;
    set_lanes(&mut machine, 13, [2.5, -1.25]);
    machine.set_word(DATA + 0x74, 0xDEAD_BEEF);
    machine.run_word(0xF1A1_8010); // psq_st f13,16(r1),W=1
    assert_eq!(machine.word(DATA + 0x70), 2.5f32.to_bits());
    assert_eq!(machine.word(DATA + 0x74), 0xDEAD_BEEF);
    machine.run_word(0xF1A1_0010);
    assert_eq!(machine.word(DATA + 0x74), (-1.25f32).to_bits());
    refused(&mut machine, 0xE0E7_1000);
    refused(&mut machine, 0xF1A1_1010);
}

#[test]
fn double_arithmetic_rounds_once() {
    let mut machine = Machine::new(&[]);
    let cpu = &mut machine.context.cpu;
    (cpu.fpr[30][0], cpu.fpr[11][0]) = (double(1.5), double(-2.0));
    machine.run_word(0xFC1E_02F2); // fmul f0,f30,f11
    assert_eq!(lane(&machine, 0), -3.0);
    machine.context.cpu.fpr[1][0] = 0xFFF8_1234_5678_9ABC;
    machine.run_word(0xFC20_0A10); // fabs f1,f1
    assert_eq!(machine.context.cpu.fpr[1][0], 0x7FF8_1234_5678_9ABC);
    machine.context.cpu.fpr[13][0] = double(2.5);
    machine.run_word(0xFC00_6910); // fnabs f0,f13
    assert_eq!(lane(&machine, 0), -2.5);
    machine.context.cpu.fpr[13][0] = double(3.0);
    machine.context.cpu.fpr[27][0] = double(2.0);
    machine.run_word(0xFD6D_6EF8); // fmsub f11,f13,f27,f13
    assert_eq!(lane(&machine, 11), 3.0);
    let cpu = &mut machine.context.cpu;
    cpu.fpr[0][0] = double(1.0 + 2f64.powi(-27));
    cpu.fpr[12][0] = double(1.0 - 2f64.powi(-27));
    cpu.fpr[13][0] = double(-1.0);
    machine.run_word(0xFDA0_6B3A); // fmadd f13,f0,f12,f13
    assert_eq!(lane(&machine, 13), -2f64.powi(-54));
    let cpu = &mut machine.context.cpu;
    cpu.fpr[9][0] = double(1.0 + 2f64.powi(-27));
    cpu.fpr[8][0] = double(1.0 - 2f64.powi(-27));
    cpu.fpr[13][0] = double(1.0);
    machine.run_word(0xFD49_6A3C); // fnmsub f10,f9,f8,f13
    assert_eq!(lane(&machine, 10), 2f64.powi(-54));
    machine.context.cpu.fpr[10][0] = double(1.25);
    machine.context.cpu.fpr[13][0] = double(2.5);
    machine.run_word(0xFDAA_682A); // fadd f13,f10,f13
    assert_eq!(lane(&machine, 13), 3.75);
    machine.context.cpu.fpr[0][0] = double(2.5);
    machine.context.cpu.fpr[1][0] = double(7.5);
    machine.run_word(0xFC21_0024); // fdiv f1,f1,f0
    assert_eq!(lane(&machine, 1), 3.0);
    machine.context.cpu.fpr[6][0] = double(5.25);
    machine.context.cpu.fpr[7][0] = double(2.0);
    machine.run_word(x_form(63, 9, 6, 7, 20)); // fsub
    assert_eq!(lane(&machine, 9), 3.25);
}

#[test]
fn single_arithmetic_rounds_its_result_once() {
    let mut machine = Machine::new(&[]);
    let cpu = &mut machine.context.cpu;
    cpu.fpr[13][0] = double(1.0 + 2f64.powi(-52));
    cpu.fpr[23][0] = double(1.0 + 2f64.powi(-24));
    cpu.fpr[18][0] = double(1.0 + 2f64.powi(-24) + 2f64.powi(-52));
    machine.run_word(0xEE4D_95FC); // fnmsubs f18,f13,f23,f18
    assert_eq!(lane(&machine, 18), -2f64.powi(-76));
    let cpu = &mut machine.context.cpu;
    (cpu.fpr[13][0], cpu.fpr[23][0], cpu.fpr[18][0]) = (double(1.0), double(0.1), 0);
    machine.run_word(0xEE4D_95FC);
    assert_eq!(lane(&machine, 18), f64::from(-0.1f64 as f32));
    let cpu = &mut machine.context.cpu;
    (cpu.fpr[6][0], cpu.fpr[7][0], cpu.fpr[10][0]) = (double(5.25), double(2.0), double(3.0));
    for (word, result) in [
        (a_form(59, 8, 6, 7, 10, 29), 17.75),
        (a_form(59, 8, 6, 0, 10, 25), 15.75),
        (x_form(59, 8, 6, 7, 18), 2.625),
        (x_form(59, 8, 6, 7, 21), 7.25),
        (x_form(59, 8, 6, 7, 20), 3.25),
    ] {
        machine.run_word(word);
        assert_eq!(lane(&machine, 8), result, "{word:#010x}");
    }
    let cpu = &mut machine.context.cpu;
    (cpu.fpr[9][0], cpu.fpr[1][0], cpu.fpr[10][0]) = (double(3.0), double(4.0), double(5.0));
    machine.run_word(0xEC09_5078); // fmsubs f0,f9,f1,f10
    assert_eq!(lane(&machine, 0), 7.0);
    machine.context.cpu.fpr[6][0] = double(3.0);
    machine.context.cpu.fpr[10][0] = 0x3FF0_0000_0800_0000;
    machine.run_word(a_form(59, 8, 6, 0, 10, 25));
    assert_eq!(machine.context.cpu.fpr[8][0], 0x4008_0000_2000_0000);
}

#[test]
fn conversions_round_saturate_and_mark_negative_zero() {
    let mut machine = Machine::new(&[]);
    for (value, mode, result) in [(2.5, 0, 2), (2.1, 2, 3)] {
        machine.context.cpu.fpr[30][0] = double(value);
        machine.context.cpu.fpscr = mode;
        machine.run_word(0xFFC0_F01C); // fctiw f30,f30
        assert_eq!(machine.context.cpu.fpr[30][0] as u32, result);
    }
    machine.context.cpu.fpr[6][0] = double(5.25);
    machine.run_word(x_form(63, 10, 0, 6, 12)); // frsp
    assert_eq!(lane(&machine, 10), 5.25);
    machine.run_word(x_form(63, 11, 0, 6, 15)); // fctiwz
    assert_eq!(machine.context.cpu.fpr[11][0] as u32, 5);
    for (value, result) in [
        (f64::NAN, 0xFFF8_0000_8000_0000),
        (3.0e9, 0xFFF8_0000_7FFF_FFFF),
        (-0.25, 0xFFF8_0001_0000_0000),
    ] {
        machine.context.cpu.fpr[6][0] = double(value);
        machine.run_word(x_form(63, 11, 0, 6, 15));
        assert_eq!(machine.context.cpu.fpr[11][0], result, "{value}");
    }
}

#[test]
fn a_tiny_result_is_zero_only_in_the_non_ieee_mode() {
    let mut machine = Machine::new(&[]);
    machine
        .memory
        .patch32(CODE, a_form(63, 8, 6, 0, 10, 25)) // fmul
        .unwrap();
    for (mode, result) in [(0, 1e-200 * 1e-120), (4, 0.0), (0, 1e-200 * 1e-120)] {
        let cpu = &mut machine.context.cpu;
        (cpu.pc, cpu.fpscr) = (CODE, mode);
        (cpu.fpr[6][0], cpu.fpr[10][0]) = (double(1e-200), double(1e-120));
        let endpoint = cpu.instruction_count + 1;
        machine.run(endpoint);
        assert_eq!(lane(&machine, 8), result);
    }
}

#[test]
fn comparisons_moves_and_selection_work_on_the_raw_value() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.fpr[6][0] = double(-1.0);
    machine.context.cpu.fpr[7][0] = double(2.0);
    machine.context.cpu.fpscr = 0x2004;
    machine.run_word(x_form(63, 8, 6, 7, 0)); // fcmpu
    assert_eq!(
        (machine.context.cpu.cr[2], machine.context.cpu.fpscr),
        (0x8, 0x8004)
    );
    machine.context.cpu.fpr[6][0] = 0x7FF8_1234_5678_9ABC;
    machine.run_word(x_form(63, 12, 0, 6, 72)); // fmr
    assert_eq!(machine.context.cpu.fpr[12][0], 0x7FF8_1234_5678_9ABC);
    machine.run_word(x_form(63, 13, 0, 6, 40)); // fneg
    assert_eq!(machine.context.cpu.fpr[13][0], 0xFFF8_1234_5678_9ABC);
    machine.run_word(x_form(63, 8, 6, 7, 0));
    assert_eq!(machine.context.cpu.cr[2], 0x1);
    for (a, c, result) in [
        (3.0, 42.0, 3.0),
        (-1.0, 42.0, 42.0),
        (f64::NAN, -13.0, -13.0),
    ] {
        // fsel f27,f12,f26,f12: f26 is kept when f12 is below zero.
        machine.context.cpu.fpr[12][0] = double(a);
        machine.context.cpu.fpr[26][0] = double(c);
        let expected = if a >= 0.0 { a } else { c };
        machine.run_word(0xFF6C_D32E);
        assert_eq!((lane(&machine, 27), expected), (result, result));
    }
}

#[test]
fn reciprocal_square_root_is_the_processors_estimate() {
    let mut machine = Machine::new(&[]);
    for (value, result) in [
        (4.0, 0x3FDF_FE80_0000_0000),
        (0.0, f64::INFINITY.to_bits()),
        (f64::INFINITY, 0),
    ] {
        machine.context.cpu.fpr[1][0] = double(value);
        machine.run_word(0xFC80_0834); // frsqrte f4,f1
        assert_eq!(machine.context.cpu.fpr[4][0], result, "{value}");
    }
    machine.context.cpu.fpr[1][0] = double(-4.0);
    machine.run_word(0xFC80_0834);
    assert!(lane(&machine, 4).is_nan());
}

#[test]
fn paired_merges_and_moves_copy_whole_lanes() {
    let mut machine = Machine::new(&[]);
    let (one, two, three, four) = (0x1111, 0x2222, 0x3333, 0x4444);
    for (extended, target, result) in [
        (592, 13, [two, three]),
        (624, 12, [two, four]),
        (560, 12, [one, four]),
    ] {
        machine.context.cpu.fpr[13] = [one, two];
        machine.context.cpu.fpr[14] = [three, four];
        machine.run_word(x_form(4, target as u32, 13, 14, extended));
        assert_eq!(machine.context.cpu.fpr[target], result, "{extended}");
    }
    machine.context.cpu.fpr[12] = [one, two];
    machine.run_word(x_form(4, 11, 0, 12, 72)); // ps_mr
    assert_eq!(machine.context.cpu.fpr[11], [one, two]);
    set_lanes(&mut machine, 10, [2.0, -3.0]);
    machine.run_word(0x1140_5050); // ps_neg f10,f10
    assert_eq!(lanes(&machine, 10), [-2.0, 3.0]);
}

#[test]
fn paired_arithmetic_works_lane_by_lane() {
    let mut machine = Machine::new(&[]);
    set_lanes(&mut machine, 7, [2.0, -3.0]);
    set_lanes(&mut machine, 22, [1.5, 99.0]);
    machine.run_word(0x11A7_0598); // ps_muls0 f13,f7,f22
    assert_eq!(lanes(&machine, 13), [3.0, -4.5]);
    set_lanes(&mut machine, 2, [2.0, -3.0]);
    machine.run_word(0x1042_00B2); // ps_mul f2,f2,f2
    assert_eq!(lanes(&machine, 2), [4.0, 9.0]);
    set_lanes(&mut machine, 3, [2.0, -1.5]);
    set_lanes(&mut machine, 2, [0.5, 10.0]);
    machine.run_word(0x1023_10FA); // ps_madd f1,f3,f3,f2
    assert_eq!(lanes(&machine, 1), [4.5, 12.25]);
    set_lanes(&mut machine, 1, [3.0, 99.0]);
    set_lanes(&mut machine, 2, [7.0, 5.0]);
    machine.run_word(0x1021_1094); // ps_sum0 f1,f1,f2,f2
    assert_eq!(lanes(&machine, 1), [8.0, 5.0]);
    set_lanes(&mut machine, 7, [2.0, -3.0]);
    set_lanes(&mut machine, 9, [5.0, 1.5]);
    machine.run_word(0x1007_482A); // ps_add f0,f7,f9
    assert_eq!(lanes(&machine, 0), [7.0, -1.5]);
    set_lanes(&mut machine, 13, [2.0, -3.0]);
    set_lanes(&mut machine, 24, [5.0, 1.5]);
    machine.run_word(0x116D_C028); // ps_sub f11,f13,f24
    assert_eq!(lanes(&machine, 11), [-3.0, -4.5]);
    set_lanes(&mut machine, 12, [9.0, -3.0]);
    set_lanes(&mut machine, 13, [2.0, 1.5]);
    machine.run_word(0x11AC_6824); // ps_div f13,f12,f13
    assert_eq!(lanes(&machine, 13), [4.5, -2.0]);
}

#[test]
fn paired_results_are_rounded_to_single_once() {
    let mut machine = Machine::new(&[]);
    set_lanes(&mut machine, 0, [1.0 + 2f64.powi(-52); 2]);
    set_lanes(&mut machine, 3, [1.0 + 2f64.powi(-24); 2]);
    set_lanes(&mut machine, 4, [1.0 + 2f64.powi(-24) + 2f64.powi(-52); 2]);
    machine.run_word(0x10A0_20F8); // ps_msub f5,f0,f3,f4
    assert_eq!(lanes(&machine, 5), [2f64.powi(-76); 2]);
    set_lanes(&mut machine, 0, [1.0 + 2f64.powi(-24), 2f64.powi(-24)]);
    machine.context.cpu.fpr[7][0] = double(1.0 + 2f64.powi(-30));
    machine.run_word(0x1000_01D6); // ps_sum1 f0,f0,f7,f0
    assert_eq!(lanes(&machine, 0), [1.0, 1.0 + 2f64.powi(-23)]);
    set_lanes(
        &mut machine,
        5,
        [1.0 + 2f64.powi(-24), 2.0 + 2f64.powi(-23)],
    );
    machine.context.cpu.fpr[3][1] = double(1.0 + 2f64.powi(-23));
    machine.run_word(0x1185_00DA); // ps_muls1 f12,f5,f3
    assert_eq!(
        lanes(&machine, 12),
        [1.0 + 2f64.powi(-22), 2.0 + 2f64.powi(-21)]
    );
}
