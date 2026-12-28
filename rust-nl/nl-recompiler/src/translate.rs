//! Turns one instruction into a call of the function in `nl-ppc` that carries
//! it out.

use std::fmt::Display;

use crate::instruction::Instruction;

pub type Refusal = &'static str;

const UNSUPPORTED: Refusal = "unsupported PowerPC instruction";

fn call(name: &str, arguments: impl Display) -> Option<String> {
    Some(format!("{name}(cpu, {arguments});"))
}

fn memory_call(name: &str, arguments: impl Display) -> Option<String> {
    Some(format!("{name}(cpu, memory, {arguments});"))
}

/// The code for the instruction at `address`. A loader may move the branch
/// there; `moved` is where it goes in the image that was recompiled.
pub fn translate(word: u32, address: u32, moved: Option<u32>) -> Result<String, Refusal> {
    let i = Instruction(word);
    let (t, a, b, record) = (i.t(), i.a(), i.b(), i.record());
    if moved.is_some() && i.branch_target(address).is_none() {
        return Err("only a direct branch can be moved");
    }
    let code = match i.opcode() {
        4 if !record => paired(i),
        7 => call("mulli", format_args!("{t}, {a}, {}", i.signed())),
        8 => call("subfic", format_args!("{t}, {a}, {}", i.signed())),
        10 => i
            .condition_field()
            .and_then(|field| call("cmpli", format_args!("{field}, {a}, {}", i.unsigned()))),
        11 => i
            .condition_field()
            .and_then(|field| call("cmpi", format_args!("{field}, {a}, {}", i.signed()))),
        opcode @ (12 | 13) => {
            let record = opcode == 13;
            call("addic", format_args!("{t}, {a}, {}, {record}", i.signed()))
        }
        14 => call("addi", format_args!("{t}, {a}, {}", i.signed())),
        15 => call("addis", format_args!("{t}, {a}, {}", i.signed())),
        16 | 18 => branch(i, address, moved),
        19 => condition(i)?,
        opcode @ (20 | 21 | 23) => {
            let name = match opcode {
                20 => "rlwimi",
                21 => "rlwinm",
                _ => "rlwnm",
            };
            let (first, last) = (i.c(), i.mask_end());
            call(
                name,
                format_args!("{a}, {t}, {b}, {first}, {last}, {record}"),
            )
        }
        opcode @ 24..=29 => {
            let name = ["ori", "xori", "andi_dot"][(opcode as usize - 24) / 2];
            let upper_half = opcode % 2 != 0;
            let immediate = i.unsigned() << if upper_half { 16 } else { 0 };
            call(name, format_args!("{a}, {t}, {immediate:#X}"))
        }
        31 => extended(i),
        32..=55 => displaced(i)?,
        56 | 57 | 60 | 61 => packed(i),
        59 if !record => single(i),
        63 if !record => double(i),
        _ => None,
    };
    code.ok_or(UNSUPPORTED)
}

fn branch(i: Instruction, address: u32, moved: Option<u32>) -> Option<String> {
    let target = i.branch_target(address)?;
    let target = match moved {
        None => format!("0x{target:08X}"),
        Some(fallback) => format!(
            "relocated_target(memory, 0x{address:08X}, 0x{:08X}, 0x{fallback:08X})",
            i.0
        ),
    };
    let link = i.record();
    if i.opcode() == 18 {
        return call("b", format_args!("{target}, {link}"));
    }
    call(
        "bc",
        format_args!("{target}, {:#X}, {}, {link}", i.t(), i.a()),
    )
}

/// Branches to registers and operations on condition bits.
fn condition(i: Instruction) -> Result<Option<String>, Refusal> {
    const KEEP_COUNT: u32 = 4;

    let (t, a, b, link) = (i.t(), i.a(), i.b(), i.record());
    let name = match i.extended() {
        16 => "bclr",
        528 if t & KEEP_COUNT == 0 => return Err("bcctr cannot decrement CTR"),
        528 => "bcctr",
        150 if (t, a, b, link) == (0, 0, 0, false) => return Ok(Some("isync(cpu);".into())),
        193 if !link => return Ok(call("crxor", format_args!("{t}, {a}, {b}"))),
        289 if !link => return Ok(call("creqv", format_args!("{t}, {a}, {b}"))),
        _ => return Ok(None),
    };
    if b & 0x1C != 0 {
        return Ok(None);
    }
    Ok(call(name, format_args!("{t:#X}, {a}, {link}")))
}

/// Integer instructions with three registers.
fn extended(i: Instruction) -> Option<String> {
    let (t, a, b, record) = (i.t(), i.a(), i.b(), i.record());
    let arithmetic = |name| call(name, format_args!("{t}, {a}, {b}, {record}"));
    let logic = |name| call(name, format_args!("{a}, {t}, {b}, {record}"));
    let of_one = |name| match b {
        0 => call(name, format_args!("{a}, {t}, {record}")),
        _ => None,
    };
    let of_carry = |name, overflow: bool| match b {
        0 => call(name, format_args!("{t}, {a}, {overflow}, {record}")),
        _ => None,
    };
    match i.extended() {
        8 => arithmetic("subfc"),
        10 => arithmetic("addc"),
        11 => arithmetic("mulhwu"),
        40 => arithmetic("subf"),
        75 => arithmetic("mulhw"),
        136 => arithmetic("subfe"),
        138 => arithmetic("adde"),
        235 => arithmetic("mullw"),
        266 => arithmetic("add"),
        459 => arithmetic("divwu"),
        extended @ (491 | 1003) => {
            let overflow = extended == 1003;
            call("divw", format_args!("{t}, {a}, {b}, {overflow}, {record}"))
        }
        104 if b == 0 => call("neg", format_args!("{t}, {a}, {record}")),
        200 => of_carry("subfze", false),
        712 => of_carry("subfze", true),
        202 => of_carry("addze", false),
        714 => of_carry("addze", true),
        232 => of_carry("subfme", false),
        744 => of_carry("subfme", true),
        24 => logic("slw"),
        28 => logic("and_"),
        60 => logic("andc"),
        124 => logic("nor_"),
        316 => logic("xor_"),
        412 => logic("orc"),
        444 => logic("or_"),
        536 => logic("srw"),
        792 => logic("sraw"),
        824 => logic("srawi"),
        26 => of_one("cntlzw"),
        922 => of_one("extsh"),
        954 => of_one("extsb"),
        150 if record => memory_call("stwcx", format_args!("{t}, {a}, {b}")),
        _ if record => None,
        0 => call("cmp", format_args!("{}, {a}, {b}", i.condition_field()?)),
        32 => call("cmpl", format_args!("{}, {a}, {b}", i.condition_field()?)),
        4 => call("tw", format_args!("{t:#X}, {a}, {b}")),
        19 if (a, b) == (0, 0) => call("mfcr", t),
        339 if matches!(i.special_register(), 8 | 9) => {
            call("mfspr", format_args!("{t}, {}", i.special_register()))
        }
        467 if matches!(i.special_register(), 8 | 9 | 898..=901) => {
            call("mtspr", format_args!("{t}, {}", i.special_register()))
        }
        54 if t == 0 => Some("dcbst(cpu);".into()),
        86 if t == 0 => Some("dcbf(cpu);".into()),
        1014 if t == 0 => memory_call("dcbz", format_args!("{a}, {b}")),
        _ => indexed(i),
    }
}

/// Loads and stores at the sum of two registers.
fn indexed(i: Instruction) -> Option<String> {
    let (t, a, b) = (i.t(), i.a(), i.b());
    let has_own_base = a != 0 && a != t;
    let name = match i.extended() {
        20 => "lwarx",
        23 => "lwzx",
        55 if has_own_base => "lwzux",
        87 => "lbzx",
        119 if has_own_base => "lbzux",
        151 => "stwx",
        183 if a != 0 => "stwux",
        215 => "stbx",
        247 if a != 0 => "stbux",
        279 => "lhzx",
        311 if has_own_base => "lhzux",
        343 => "lhax",
        375 if has_own_base => "lhaux",
        407 => "sthx",
        439 if a != 0 => "sthux",
        534 => "lwbrx",
        535 => "lfsx",
        567 if a != 0 => "lfsux",
        599 => "lfdx",
        631 if a != 0 => "lfdux",
        597 if string_fits(t, a, b) => "lswi",
        662 => "stwbrx",
        663 => "stfsx",
        695 if a != 0 => "stfsux",
        727 => "stfdx",
        759 if a != 0 => "stfdux",
        725 => "stswi",
        983 => "stfiwx",
        _ => return None,
    };
    memory_call(name, format_args!("{t}, {a}, {b}"))
}

/// Whether a string load leaves the register with its address alone.
fn string_fits(t: u32, a: u32, bytes: u32) -> bool {
    let registers = if bytes == 0 { 8 } else { bytes.div_ceil(4) };
    if a == 0 {
        t != 0
    } else {
        a.wrapping_sub(t) % 32 >= registers
    }
}

/// Loads and stores at a register plus a constant.
fn displaced(i: Instruction) -> Result<Option<String>, Refusal> {
    const NAMES: [&str; 24] = [
        "lwz", "lwzu", "lbz", "lbzu", "stw", "stwu", "stb", "stbu", "lhz", "lhzu", "lha", "lhau",
        "sth", "sthu", "lmw", "stmw", "lfs", "lfsu", "lfd", "lfdu", "stfs", "stfsu", "stfd",
        "stfdu",
    ];
    const FIRST_FLOAT: u32 = 48;

    let (t, a) = (i.t(), i.a());
    let name = NAMES[i.opcode() as usize - 32];
    if name.is_empty() {
        return Ok(None);
    }
    let loads_integer = name.starts_with('l') && i.opcode() < FIRST_FLOAT;
    if name.ends_with('u') && (a == 0 || loads_integer && a == t) {
        return Err("reserved update form");
    }
    Ok(memory_call(name, format_args!("{t}, {a}, {}", i.signed())))
}

/// Loads and stores of paired singles.
fn packed(i: Instruction) -> Option<String> {
    let (t, a, packing) = (i.t(), i.a(), i.packing());
    let name = match i.opcode() {
        56 if matches!(packing, 0 | 2..=5) => "psq_l",
        57 if a != 0 && packing == 0 => "psq_lu",
        60 if matches!(packing, 0 | 2..=5) => "psq_st",
        61 if a != 0 && packing == 0 => "psq_stu",
        _ => return None,
    };
    let (single, displacement) = (i.packed_single(), i.packed_displacement());
    memory_call(
        name,
        format_args!("{t}, {a}, {single}, {packing}, {displacement}"),
    )
}

/// Arithmetic on paired singles.
fn paired(i: Instruction) -> Option<String> {
    let (t, a, b, c) = (i.t(), i.a(), i.b(), i.c());
    let merge = |name| call(name, format_args!("{t}, {a}, {b}"));
    match i.extended() {
        528 => return merge("ps_merge00"),
        560 => return merge("ps_merge01"),
        592 => return merge("ps_merge10"),
        624 => return merge("ps_merge11"),
        32 => {
            let field = i.condition_field()?;
            return call("ps_cmpo0", format_args!("{field}, {a}, {b}"));
        }
        26 if a == 0 => return call("ps_rsqrte", format_args!("{t}, {b}")),
        40 if a == 0 => return call("ps_neg", format_args!("{t}, {b}")),
        72 if a == 0 => return call("ps_mr", format_args!("{t}, {b}")),
        _ => {}
    }
    let of_four = |name| call(name, format_args!("{t}, {a}, {c}, {b}"));
    match i.short_extended() {
        10 => of_four("ps_sum0"),
        11 => of_four("ps_sum1"),
        12 if b == 0 => call("ps_muls0", format_args!("{t}, {a}, {c}")),
        13 if b == 0 => call("ps_muls1", format_args!("{t}, {a}, {c}")),
        14 => of_four("ps_madds0"),
        15 => of_four("ps_madds1"),
        18 if c == 0 => merge("ps_div"),
        20 if c == 0 => merge("ps_sub"),
        21 if c == 0 => merge("ps_add"),
        23 => of_four("ps_sel"),
        25 if b == 0 => call("ps_mul", format_args!("{t}, {a}, {c}")),
        28 => of_four("ps_msub"),
        29 => of_four("ps_madd"),
        30 => of_four("ps_nmsub"),
        31 => of_four("ps_nmadd"),
        _ => None,
    }
}

/// Single-precision arithmetic.
fn single(i: Instruction) -> Option<String> {
    let (t, a, b, c) = (i.t(), i.a(), i.b(), i.c());
    match i.short_extended() {
        18 if c == 0 => call("fdivs", format_args!("{t}, {a}, {b}")),
        20 if c == 0 => call("fsubs", format_args!("{t}, {a}, {b}")),
        21 if c == 0 => call("fadds", format_args!("{t}, {a}, {b}")),
        24 if (a, c) == (0, 0) => call("fres", format_args!("{t}, {b}")),
        25 if b == 0 => call("fmuls", format_args!("{t}, {a}, {c}")),
        28 => call("fmsubs", format_args!("{t}, {a}, {b}, {c}")),
        29 => call("fmadds", format_args!("{t}, {a}, {b}, {c}")),
        30 => call("fnmsubs", format_args!("{t}, {a}, {b}, {c}")),
        _ => None,
    }
}

/// Double-precision arithmetic, and what works on either.
fn double(i: Instruction) -> Option<String> {
    let (t, a, b, c) = (i.t(), i.a(), i.b(), i.c());
    let of_one = |name| match a {
        0 => call(name, format_args!("{t}, {b}")),
        _ => None,
    };
    match i.extended() {
        0 => {
            let field = i.condition_field()?;
            return call("fcmpu", format_args!("{field}, {a}, {b}"));
        }
        12 => return of_one("frsp"),
        14 => return of_one("fctiw"),
        15 => return of_one("fctiwz"),
        26 => return of_one("frsqrte"),
        40 => return of_one("fneg"),
        72 => return of_one("fmr"),
        136 => return of_one("fnabs"),
        264 => return of_one("fabs"),
        _ => {}
    }
    match i.short_extended() {
        18 if c == 0 => call("fdiv", format_args!("{t}, {a}, {b}")),
        20 if c == 0 => call("fsub", format_args!("{t}, {a}, {b}")),
        21 if c == 0 => call("fadd", format_args!("{t}, {a}, {b}")),
        23 => call("fsel", format_args!("{t}, {a}, {c}, {b}")),
        25 if b == 0 => call("fmul", format_args!("{t}, {a}, {c}")),
        28 => call("fmsub", format_args!("{t}, {a}, {b}, {c}")),
        29 => call("fmadd", format_args!("{t}, {a}, {b}, {c}")),
        30 => call("fnmsub", format_args!("{t}, {a}, {b}, {c}")),
        _ => None,
    }
}
