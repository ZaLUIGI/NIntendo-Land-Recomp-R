//! One instruction at a time: the word is checked for reserved forms, then
//! carried out by the same function that recompiled code uses.

use std::ffi::CStr;

use nl_ppc::{self as ppc, Access, Cpu, Memory};
use nl_recompiler::Instruction;

use crate::fault::NlFault;
use crate::memory::MemoryState;

const UNSUPPORTED: &CStr = c"unsupported PowerPC instruction";
const LINK_REGISTER: u32 = 8;
const COUNT_REGISTER: u32 = 9;
const PACKING_REGISTERS: std::ops::RangeInclusive<u32> = 898..=901;

/// The fields of one instruction as nl-ppc takes them.
struct Word {
    i: Instruction,
    pc: u32,
    t: usize,
    a: usize,
    b: usize,
    c: usize,
}

impl Word {
    /// The condition field a comparison sets.
    fn field(&self) -> usize {
        self.t >> 2
    }

    fn refuse_if(&self, reserved: bool, reason: &'static CStr) -> Result<(), NlFault> {
        if reserved {
            Err(NlFault::instruction(reason, self.pc))
        } else {
            Ok(())
        }
    }

    fn unsupported(&self) -> NlFault {
        NlFault::instruction(UNSUPPORTED, self.pc)
    }
}

/// `state` is what lies behind `memory`, and `moved` gives the target that a loader put in place of this branch's.
pub fn execute(
    cpu: &mut Cpu,
    memory: &mut Memory,
    state: &MemoryState,
    word: u32,
    moved: impl FnOnce() -> Option<u32>,
) -> Result<(), NlFault> {
    let i = Instruction(word);
    let w = Word {
        i,
        pc: cpu.pc,
        t: i.t() as usize,
        a: i.a() as usize,
        b: i.b() as usize,
        c: i.c() as usize,
    };
    match i.opcode() {
        4 => paired(cpu, &w),
        7 | 8 | 10..=15 | 20..=29 => immediate(cpu, &w),
        16 | 18 => {
            let original = i.branch_target(w.pc).unwrap_or_default();
            let target = moved().unwrap_or(original);
            if i.opcode() == 16 {
                ppc::bc(cpu, target, i.t(), w.a, i.record());
            } else {
                ppc::b(cpu, target, i.record());
            }
            Ok(())
        }
        19 => condition(cpu, &w),
        31 => {
            check_extended(&w)?;
            check_string(cpu, state, &w)?;
            extended(cpu, memory, &w)
        }
        32..=50 | 52..=55 => displaced(cpu, memory, &w),
        56 | 57 | 60 | 61 => packed(cpu, memory, &w),
        59 => single(cpu, &w),
        63 => double(cpu, &w),
        _ => Err(w.unsupported()),
    }
}

fn paired(cpu: &mut Cpu, w: &Word) -> Result<(), NlFault> {
    let (xo, short) = (w.i.extended(), w.i.short_extended());
    let (t, a, b, c) = (w.t, w.a, w.b, w.c);
    w.refuse_if(w.i.record(), c"reserved paired-single record bit")?;
    match short {
        12 | 13 | 25 => w.refuse_if(b != 0, c"reserved paired-single FRB field")?,
        18 | 20 | 21 => w.refuse_if(c != 0, c"reserved paired-single FRC field")?,
        10 | 11 | 14 | 15 | 23 | 28..=31 => {}
        _ => match xo {
            26 if a == 0 => {}
            32 => w.refuse_if(t & 3 != 0, c"reserved paired-single compare bits")?,
            40 | 72 => w.refuse_if(a != 0, c"reserved paired-single FRA field")?,
            528 | 560 | 592 | 624 => {}
            _ => return Err(w.unsupported()),
        },
    }
    match (xo, short) {
        (528, _) => ppc::ps_merge00(cpu, t, a, b),
        (592, _) => ppc::ps_merge10(cpu, t, a, b),
        (560, _) => ppc::ps_merge01(cpu, t, a, b),
        (624, _) => ppc::ps_merge11(cpu, t, a, b),
        (40, _) => ppc::ps_neg(cpu, t, b),
        (72, _) => ppc::ps_mr(cpu, t, b),
        (32, _) => ppc::ps_cmpo0(cpu, w.field(), a, b),
        (26, _) => ppc::ps_rsqrte(cpu, t, b),
        (_, 10) => ppc::ps_sum0(cpu, t, a, c, b),
        (_, 11) => ppc::ps_sum1(cpu, t, a, c, b),
        (_, 13) => ppc::ps_muls1(cpu, t, a, c),
        (_, 14) => ppc::ps_madds0(cpu, t, a, c, b),
        (_, 15) => ppc::ps_madds1(cpu, t, a, c, b),
        (_, 18) => ppc::ps_div(cpu, t, a, b),
        (_, 20) => ppc::ps_sub(cpu, t, a, b),
        (_, 21) => ppc::ps_add(cpu, t, a, b),
        (_, 23) => ppc::ps_sel(cpu, t, a, c, b),
        (_, 25) => ppc::ps_mul(cpu, t, a, c),
        (_, 28) => ppc::ps_msub(cpu, t, a, c, b),
        (_, 29) => ppc::ps_madd(cpu, t, a, c, b),
        (_, 30) => ppc::ps_nmsub(cpu, t, a, c, b),
        (_, 31) => ppc::ps_nmadd(cpu, t, a, c, b),
        _ => ppc::ps_muls0(cpu, t, a, c),
    }
    Ok(())
}

/// The integer instructions with a number in the word, and the rotations.
fn immediate(cpu: &mut Cpu, w: &Word) -> Result<(), NlFault> {
    let (t, a, b) = (w.t, w.a, w.b);
    let (signed, unsigned) = (w.i.signed(), w.i.unsigned());
    let (by, first, last) = (w.i.b(), w.i.c(), w.i.mask_end());
    let record = w.i.record();
    match w.i.opcode() {
        7 => ppc::mulli(cpu, t, a, signed),
        8 => ppc::subfic(cpu, t, a, signed),
        10 => {
            w.refuse_if(t & 3 != 0, c"reserved compare bits")?;
            ppc::cmpli(cpu, w.field(), a, unsigned);
        }
        11 => {
            w.refuse_if(t & 3 != 0, c"reserved compare bits")?;
            ppc::cmpi(cpu, w.field(), a, signed);
        }
        opcode @ (12 | 13) => ppc::addic(cpu, t, a, signed, opcode == 13),
        14 => ppc::addi(cpu, t, a, signed),
        15 => ppc::addis(cpu, t, a, signed),
        20 => ppc::rlwimi(cpu, a, t, by, first, last, record),
        21 => ppc::rlwinm(cpu, a, t, by, first, last, record),
        23 => ppc::rlwnm(cpu, a, t, b, first, last, record),
        24 => ppc::ori(cpu, a, t, unsigned),
        25 => ppc::ori(cpu, a, t, unsigned << 16),
        26 => ppc::xori(cpu, a, t, unsigned),
        27 => ppc::xori(cpu, a, t, unsigned << 16),
        28 => ppc::andi_dot(cpu, a, t, unsigned),
        29 => ppc::andi_dot(cpu, a, t, unsigned << 16),
        _ => return Err(w.unsupported()),
    }
    Ok(())
}

/// Branches to a register and the instructions on condition bits.
fn condition(cpu: &mut Cpu, w: &Word) -> Result<(), NlFault> {
    let xo = w.i.extended();
    let (options, bit, link) = (w.i.t(), w.a, w.i.record());
    if !matches!(xo, 16 | 150 | 193 | 289 | 528) {
        return Err(w.unsupported());
    }
    w.refuse_if(
        xo == 150 && (options != 0 || bit != 0 || w.b != 0 || link),
        c"reserved isync bits",
    )?;
    w.refuse_if(
        matches!(xo, 193 | 289) && link,
        c"reserved condition-register logic bit",
    )?;
    w.refuse_if(
        matches!(xo, 16 | 528) && w.b & 0x1C != 0,
        c"reserved branch hint bits",
    )?;
    w.refuse_if(xo == 528 && options & 4 == 0, c"bcctr cannot decrement CTR")?;
    match xo {
        16 => ppc::bclr(cpu, options, bit, link),
        528 => ppc::bcctr(cpu, options, bit, link),
        193 => ppc::crxor(cpu, w.t, w.a, w.b),
        289 => ppc::creqv(cpu, w.t, w.a, w.b),
        _ => ppc::isync(cpu),
    }
    Ok(())
}

/// Whether `lswi` leaves its address register alone.
fn string_fits(t: usize, a: usize, bytes: usize) -> bool {
    let registers = (if bytes == 0 { 32 } else { bytes }).div_ceil(4);
    !(t == 0 && a == 0) && (a == 0 || (a.wrapping_sub(t) & 31) >= registers)
}

fn check_extended(w: &Word) -> Result<(), NlFault> {
    let xo = w.i.extended();
    let (t, a, b) = (w.t, w.a, w.b);
    let special = w.i.special_register();
    match xo {
        0 | 4 | 19 | 20 | 23 | 32 | 54 | 55 | 86 | 87 | 119 | 151 | 183 | 215 | 247 | 279 | 311
        | 339 | 343 | 375 | 407 | 439 | 467 | 534 | 535 | 567 | 597 | 662 | 663 | 695 | 725
        | 983 | 1014 => w.refuse_if(
            w.i.record() || (matches!(xo, 0 | 32) && t & 3 != 0),
            c"reserved opcode-31 bit",
        )?,
        8 | 10 | 11 | 24 | 26 | 28 | 40 | 60 | 75 | 104 | 124 | 136 | 138 | 200 | 202 | 235
        | 266 | 316 | 412 | 444 | 459 | 491 | 536 | 712 | 714 | 792 | 824 | 922 | 954 | 1003 => {}
        150 => w.refuse_if(!w.i.record(), c"stwcx. requires record bit")?,
        _ => return Err(w.unsupported()),
    }
    w.refuse_if(
        matches!(xo, 26 | 104 | 922 | 954) && b != 0,
        c"reserved opcode-31 RB field",
    )?;
    w.refuse_if(
        matches!(xo, 200 | 202 | 712 | 714) && b != 0,
        c"reserved zero-operand RB field",
    )?;
    w.refuse_if(xo == 19 && (a != 0 || b != 0), c"reserved mfcr field")?;
    w.refuse_if(
        matches!(xo, 55 | 119 | 311 | 375) && (a == 0 || a == t) || xo == 567 && a == 0,
        c"reserved update load form",
    )?;
    w.refuse_if(
        matches!(xo, 183 | 247 | 439 | 695) && a == 0,
        c"reserved update store form",
    )?;
    w.refuse_if(
        matches!(xo, 54 | 86) && t != 0,
        c"reserved cache instruction field",
    )?;
    w.refuse_if(xo == 1014 && t != 0, c"reserved dcbz field")?;
    let branch_register = matches!(special, LINK_REGISTER | COUNT_REGISTER);
    w.refuse_if(xo == 339 && !branch_register, c"unsupported SPR")?;
    w.refuse_if(
        xo == 467 && !branch_register && !PACKING_REGISTERS.contains(&special),
        c"unsupported SPR",
    )?;
    w.refuse_if(
        xo == 597 && !string_fits(t, a, b),
        c"reserved lswi register overlap",
    )
}

/// Unlike recompiled code, the interpreter keeps a string instruction inside
/// one mapping.
fn check_string(cpu: &Cpu, state: &MemoryState, w: &Word) -> Result<(), NlFault> {
    let access = match w.i.extended() {
        597 => Access::Read,
        725 => Access::Write,
        _ => return Ok(()),
    };
    let count = match w.i.b() {
        0 => 32,
        count => count,
    };
    let address = if w.a == 0 { 0 } else { cpu.gpr[w.a] };
    state.check(address, count, w.pc, access, true)
}

fn extended(cpu: &mut Cpu, memory: &mut Memory, w: &Word) -> Result<(), NlFault> {
    let xo = w.i.extended();
    let (t, a, b) = (w.t, w.a, w.b);
    let record = w.i.record();
    match xo {
        0 => ppc::cmp(cpu, w.field(), a, b),
        4 => ppc::tw(cpu, w.i.t(), a, b),
        8 => ppc::subfc(cpu, t, a, b, record),
        10 => ppc::addc(cpu, t, a, b, record),
        11 => ppc::mulhwu(cpu, t, a, b, record),
        19 => ppc::mfcr(cpu, t),
        20 => ppc::lwarx(cpu, memory, t, a, b),
        23 => ppc::lwzx(cpu, memory, t, a, b),
        24 => ppc::slw(cpu, a, t, b, record),
        26 => ppc::cntlzw(cpu, a, t, record),
        28 => ppc::and_(cpu, a, t, b, record),
        32 => ppc::cmpl(cpu, w.field(), a, b),
        40 => ppc::subf(cpu, t, a, b, record),
        54 => ppc::dcbst(cpu),
        55 => ppc::lwzux(cpu, memory, t, a, b),
        60 => ppc::andc(cpu, a, t, b, record),
        75 => ppc::mulhw(cpu, t, a, b, record),
        86 => ppc::dcbf(cpu),
        87 => ppc::lbzx(cpu, memory, t, a, b),
        104 => ppc::neg(cpu, t, a, record),
        119 => ppc::lbzux(cpu, memory, t, a, b),
        124 => ppc::nor_(cpu, a, t, b, record),
        136 => ppc::subfe(cpu, t, a, b, record),
        138 => ppc::adde(cpu, t, a, b, record),
        150 => ppc::stwcx(cpu, memory, t, a, b),
        151 => ppc::stwx(cpu, memory, t, a, b),
        183 => ppc::stwux(cpu, memory, t, a, b),
        200 | 712 => ppc::subfze(cpu, t, a, xo == 712, record),
        202 | 714 => ppc::addze(cpu, t, a, xo == 714, record),
        215 => ppc::stbx(cpu, memory, t, a, b),
        235 => ppc::mullw(cpu, t, a, b, record),
        247 => ppc::stbux(cpu, memory, t, a, b),
        266 => ppc::add(cpu, t, a, b, record),
        279 => ppc::lhzx(cpu, memory, t, a, b),
        311 => ppc::lhzux(cpu, memory, t, a, b),
        316 => ppc::xor_(cpu, a, t, b, record),
        339 => ppc::mfspr(cpu, t, w.i.special_register()),
        343 => ppc::lhax(cpu, memory, t, a, b),
        375 => ppc::lhaux(cpu, memory, t, a, b),
        407 => ppc::sthx(cpu, memory, t, a, b),
        412 => ppc::orc(cpu, a, t, b, record),
        439 => ppc::sthux(cpu, memory, t, a, b),
        444 => ppc::or_(cpu, a, t, b, record),
        459 => ppc::divwu(cpu, t, a, b, record),
        467 => ppc::mtspr(cpu, t, w.i.special_register()),
        491 | 1003 => ppc::divw(cpu, t, a, b, xo == 1003, record),
        534 => ppc::lwbrx(cpu, memory, t, a, b),
        535 => ppc::lfsx(cpu, memory, t, a, b),
        536 => ppc::srw(cpu, a, t, b, record),
        567 => ppc::lfsux(cpu, memory, t, a, b),
        597 => ppc::lswi(cpu, memory, t, a, w.i.b()),
        662 => ppc::stwbrx(cpu, memory, t, a, b),
        663 => ppc::stfsx(cpu, memory, t, a, b),
        695 => ppc::stfsux(cpu, memory, t, a, b),
        725 => ppc::stswi(cpu, memory, t, a, w.i.b()),
        792 => ppc::sraw(cpu, a, t, b, record),
        824 => ppc::srawi(cpu, a, t, w.i.b(), record),
        922 => ppc::extsh(cpu, a, t, record),
        954 => ppc::extsb(cpu, a, t, record),
        983 => ppc::stfiwx(cpu, memory, t, a, b),
        1014 => ppc::dcbz(cpu, memory, a, b),
        _ => return Err(w.unsupported()),
    }
    Ok(())
}

/// Loads and stores at a register and a displacement.
fn displaced(cpu: &mut Cpu, memory: &mut Memory, w: &Word) -> Result<(), NlFault> {
    let (t, a, d) = (w.t, w.a, w.i.signed());
    let operation = match w.i.opcode() {
        32 => ppc::lwz,
        33 => ppc::lwzu,
        34 => ppc::lbz,
        35 => ppc::lbzu,
        36 => ppc::stw,
        37 => ppc::stwu,
        38 => ppc::stb,
        39 => ppc::stbu,
        40 => ppc::lhz,
        41 => ppc::lhzu,
        42 => ppc::lha,
        43 => {
            w.refuse_if(a == 0 || a == t, c"reserved update load form")?;
            ppc::lhau
        }
        44 => ppc::sth,
        45 => ppc::sthu,
        46 => ppc::lmw,
        47 => ppc::stmw,
        48 => ppc::lfs,
        49 => ppc::lfsu,
        50 => ppc::lfd,
        52 => ppc::stfs,
        53 => ppc::stfsu,
        54 => ppc::stfd,
        55 => ppc::stfdu,
        _ => return Err(w.unsupported()),
    };
    operation(cpu, memory, t, a, d);
    Ok(())
}

/// Loads and stores of paired singles.
fn packed(cpu: &mut Cpu, memory: &mut Memory, w: &Word) -> Result<(), NlFault> {
    let (t, a) = (w.t, w.a);
    let (single, packing) = (w.i.packed_single(), w.i.packing());
    let d = w.i.packed_displacement();
    let update = a == 0 || packing != 0;
    let operation = match w.i.opcode() {
        56 | 60 => {
            w.refuse_if(
                packing == 1 || packing > 5,
                c"unsupported paired-single GQR index",
            )?;
            if w.i.opcode() == 56 {
                ppc::psq_l
            } else {
                ppc::psq_st
            }
        }
        57 => {
            w.refuse_if(update, c"reserved paired-single update load form")?;
            ppc::psq_lu
        }
        _ => {
            w.refuse_if(update, c"reserved paired-single update store form")?;
            ppc::psq_stu
        }
    };
    operation(cpu, memory, t, a, single, packing, d);
    Ok(())
}

fn single(cpu: &mut Cpu, w: &Word) -> Result<(), NlFault> {
    let (xo, short) = (w.i.extended(), w.i.short_extended());
    let (t, a, b, c) = (w.t, w.a, w.b, w.c);
    let known = matches!(short, 18 | 20 | 21 | 25 | 28..=30) || xo == 24;
    w.refuse_if(!known || w.i.record(), UNSUPPORTED)?;
    w.refuse_if(
        matches!(short, 18 | 20 | 21) && c != 0,
        c"reserved binary floating-point FRC field",
    )?;
    w.refuse_if(short == 25 && b != 0, c"reserved fmuls FRB field")?;
    w.refuse_if(xo == 24 && a != 0, c"reserved fres FRA field")?;
    match short {
        _ if xo == 24 => ppc::fres(cpu, t, b),
        18 => ppc::fdivs(cpu, t, a, b),
        25 => ppc::fmuls(cpu, t, a, c),
        29 => ppc::fmadds(cpu, t, a, b, c),
        30 => ppc::fnmsubs(cpu, t, a, b, c),
        28 => ppc::fmsubs(cpu, t, a, b, c),
        21 => ppc::fadds(cpu, t, a, b),
        _ => ppc::fsubs(cpu, t, a, b),
    }
    Ok(())
}

fn double(cpu: &mut Cpu, w: &Word) -> Result<(), NlFault> {
    let (xo, short) = (w.i.extended(), w.i.short_extended());
    let (t, a, b, c) = (w.t, w.a, w.b, w.c);
    w.refuse_if(w.i.record(), c"reserved floating-point record bit")?;
    match short {
        18 | 21 if c == 0 => {}
        25 if b == 0 => {}
        20 | 23 | 28..=30 => {}
        _ => match xo {
            0 => w.refuse_if(t & 3 != 0, c"reserved floating-point compare bits")?,
            12 | 14 | 15 | 26 | 40 | 72 | 136 | 264 if a == 0 => {}
            _ => return Err(w.unsupported()),
        },
    }
    match short {
        18 => ppc::fdiv(cpu, t, a, b),
        20 => ppc::fsub(cpu, t, a, b),
        21 => ppc::fadd(cpu, t, a, b),
        23 => ppc::fsel(cpu, t, a, c, b),
        25 => ppc::fmul(cpu, t, a, c),
        28 => ppc::fmsub(cpu, t, a, b, c),
        29 => ppc::fmadd(cpu, t, a, b, c),
        30 => ppc::fnmsub(cpu, t, a, b, c),
        _ => match xo {
            0 => ppc::fcmpu(cpu, w.field(), a, b),
            12 => ppc::frsp(cpu, t, b),
            14 => ppc::fctiw(cpu, t, b),
            15 => ppc::fctiwz(cpu, t, b),
            26 => ppc::frsqrte(cpu, t, b),
            40 => ppc::fneg(cpu, t, b),
            136 => ppc::fnabs(cpu, t, b),
            264 => ppc::fabs(cpu, t, b),
            _ => ppc::fmr(cpu, t, b),
        },
    }
    Ok(())
}
