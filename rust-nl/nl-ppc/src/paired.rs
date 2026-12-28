//! Paired singles: arithmetic on two halves at once, and packed loads and
//! stores.

use crate::estimate::inverse_square_root;
use crate::float::{factor, narrow, widen};
use crate::load::check_update;
use crate::{Access, Cpu, Ram, host};

const SIGN: u64 = 1 << 63;

/// Rounds two results and stores them.
#[inline]
fn set_pair(cpu: &mut Cpu, t: usize, pair: [f64; 2]) {
    cpu.fpr[t] = pair.map(|value| f64::from(value as f32).to_bits());
    cpu.next();
}

/// Stores two results that keep their bits.
#[inline]
fn set_bits(cpu: &mut Cpu, t: usize, pair: [u64; 2]) {
    cpu.fpr[t] = pair;
    cpu.next();
}

macro_rules! rounded_first {
    ($name:ident, $operator:tt) => {
        #[inline]
        pub fn $name(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
            let pair = [0, 1]
                .map(|half| cpu.half(a, half) as f32 $operator cpu.half(b, half) as f32)
                .map(f64::from);
            set_pair(cpu, t, pair);
        }
    };
}

rounded_first!(ps_add, +);
rounded_first!(ps_sub, -);
rounded_first!(ps_div, /);

macro_rules! fused {
    ($name:ident, |$a:ident, $c:ident, $b:ident| $result:expr) => {
        #[inline]
        pub fn $name(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
            let pair = [0, 1].map(|half| {
                let ($a, $b) = (cpu.half(a, half), cpu.half(b, half));
                let $c = factor(cpu.fpr[c][half]);
                $result
            });
            set_pair(cpu, t, pair);
        }
    };
}

fused!(ps_madd, |a, c, b| a.mul_add(c, b));
fused!(ps_msub, |a, c, b| a.mul_add(c, -b));
fused!(ps_nmadd, |a, c, b| -a.mul_add(c, b));
fused!(ps_nmsub, |a, c, b| -a.mul_add(c, -b));

#[inline]
fn madds(cpu: &mut Cpu, t: usize, a: usize, factor: f64, b: usize) {
    let pair = [0, 1].map(|half| cpu.half(a, half).mul_add(factor, cpu.half(b, half)));
    set_pair(cpu, t, pair);
}

#[inline]
pub fn ps_madds0(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let factor = factor(cpu.fpr[c][0]);
    madds(cpu, t, a, factor, b);
}

#[inline]
pub fn ps_madds1(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let factor = factor(cpu.fpr[c][1]);
    madds(cpu, t, a, factor, b);
}

#[inline]
pub fn ps_mul(cpu: &mut Cpu, t: usize, a: usize, c: usize) {
    let pair = [0, 1].map(|half| cpu.half(a, half) * factor(cpu.fpr[c][half]));
    set_pair(cpu, t, pair);
}

#[inline]
fn muls(cpu: &mut Cpu, t: usize, a: usize, factor: f64) {
    let pair = [0, 1].map(|half| cpu.half(a, half) * factor);
    set_pair(cpu, t, pair);
}

#[inline]
pub fn ps_muls0(cpu: &mut Cpu, t: usize, a: usize, c: usize) {
    let factor = factor(cpu.fpr[c][0]);
    muls(cpu, t, a, factor);
}

#[inline]
pub fn ps_muls1(cpu: &mut Cpu, t: usize, a: usize, c: usize) {
    let factor = factor(cpu.fpr[c][1]);
    muls(cpu, t, a, factor);
}

#[inline]
pub fn ps_sum0(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let sum = cpu.half(a, 0) as f32 + cpu.half(b, 1) as f32;
    set_bits(cpu, t, [f64::from(sum).to_bits(), cpu.fpr[c][1]]);
}

#[inline]
pub fn ps_sum1(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let sum = cpu.half(a, 0) + cpu.half(b, 1);
    set_pair(cpu, t, [cpu.half(c, 0), sum]);
}

#[inline]
pub fn ps_rsqrte(cpu: &mut Cpu, t: usize, b: usize) {
    let pair = [0, 1].map(|half| inverse_square_root(cpu.half(b, half)));
    set_pair(cpu, t, pair);
}

#[inline]
pub fn ps_sel(cpu: &mut Cpu, t: usize, a: usize, c: usize, b: usize) {
    let pair = [0, 1].map(|half| {
        let chosen = if cpu.half(a, half) >= 0.0 { c } else { b };
        cpu.fpr[chosen][half]
    });
    set_bits(cpu, t, pair);
}

#[inline]
pub fn ps_cmpo0(cpu: &mut Cpu, field: usize, a: usize, b: usize) {
    cpu.compare_floats(field, cpu.half(a, 0), cpu.half(b, 0));
    cpu.next();
}

#[inline]
pub fn ps_mr(cpu: &mut Cpu, t: usize, b: usize) {
    set_bits(cpu, t, cpu.fpr[b]);
}

#[inline]
pub fn ps_neg(cpu: &mut Cpu, t: usize, b: usize) {
    set_bits(cpu, t, cpu.fpr[b].map(|bits| bits ^ SIGN));
}

macro_rules! merge {
    ($name:ident, $first:literal, $second:literal) => {
        #[inline]
        pub fn $name(cpu: &mut Cpu, t: usize, a: usize, b: usize) {
            set_bits(cpu, t, [cpu.fpr[a][$first], cpu.fpr[b][$second]]);
        }
    };
}

merge!(ps_merge00, 0, 0);
merge!(ps_merge01, 0, 1);
merge!(ps_merge10, 1, 0);
merge!(ps_merge11, 1, 1);

/// How a value is packed in memory. The console's system sets the formats up
/// once, and no title changes them.
#[derive(Clone, Copy)]
enum Packing {
    Single,
    U8,
    U16,
    I8,
    I16,
}

impl Packing {
    #[inline]
    fn new(cpu: &Cpu, index: u32, access: Access) -> Self {
        match index {
            0 => Self::Single,
            2 => Self::U8,
            3 => Self::U16,
            4 => Self::I8,
            5 => Self::I16,
            _ => host::fault(
                c"unsupported paired-single GQR index",
                cpu.pc,
                4,
                cpu.pc,
                access,
            ),
        }
    }

    #[inline]
    fn width(self) -> u32 {
        match self {
            Self::Single => 4,
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
        }
    }

    #[inline]
    fn read(self, cpu: &Cpu, memory: &impl Ram, address: u32) -> u64 {
        let value = match self {
            Self::Single => return widen(memory.read32(address, cpu.pc)),
            Self::U8 => f64::from(memory.read8(address, cpu.pc)),
            Self::U16 => f64::from(memory.read16(address, cpu.pc)),
            Self::I8 => f64::from(memory.read8(address, cpu.pc) as i8),
            Self::I16 => f64::from(memory.read16(address, cpu.pc) as i16),
        };
        value.to_bits()
    }

    #[inline]
    fn write(self, cpu: &Cpu, memory: &mut impl Ram, address: u32, bits: u64) {
        let value = f64::from_bits(bits) as f32;
        match self {
            Self::Single => memory.write32(address, narrow(bits), cpu.pc),
            Self::U8 => memory.write8(address, value as u8, cpu.pc),
            Self::U16 => memory.write16(address, value as u16, cpu.pc),
            Self::I8 => memory.write8(address, value as i8 as u8, cpu.pc),
            Self::I16 => memory.write16(address, value as i16 as u16, cpu.pc),
        }
    }
}

/// Loads a pair, or one value and 1.0 for `single`.
#[inline]
pub fn psq_l(
    cpu: &mut Cpu,
    memory: &mut impl Ram,
    t: usize,
    a: usize,
    single: bool,
    packing: u32,
    displacement: i32,
) {
    let packing = Packing::new(cpu, packing, Access::Read);
    let (address, width) = (cpu.address(a, displacement), packing.width());
    let size = if single { width } else { 2 * width };
    memory.check(address, size, cpu.pc, Access::Read);
    let first = packing.read(cpu, memory, address);
    let second = if single {
        1f64.to_bits()
    } else {
        packing.read(cpu, memory, address.wrapping_add(width))
    };
    set_bits(cpu, t, [first, second]);
}

#[inline]
pub fn psq_st(
    cpu: &mut Cpu,
    memory: &mut impl Ram,
    s: usize,
    a: usize,
    single: bool,
    packing: u32,
    displacement: i32,
) {
    let packing = Packing::new(cpu, packing, Access::Write);
    let (address, width) = (cpu.address(a, displacement), packing.width());
    let size = if single { width } else { 2 * width };
    memory.check(address, size, cpu.pc, Access::Write);
    packing.write(cpu, memory, address, cpu.fpr[s][0]);
    if !single {
        packing.write(cpu, memory, address.wrapping_add(width), cpu.fpr[s][1]);
    }
    cpu.next();
}

#[inline]
pub fn psq_lu(
    cpu: &mut Cpu,
    memory: &mut impl Ram,
    t: usize,
    a: usize,
    single: bool,
    packing: u32,
    displacement: i32,
) {
    check_update(cpu, a, None);
    let address = cpu.address(a, displacement);
    psq_l(cpu, memory, t, a, single, packing, displacement);
    cpu.gpr[a] = address;
}

#[inline]
pub fn psq_stu(
    cpu: &mut Cpu,
    memory: &mut impl Ram,
    s: usize,
    a: usize,
    single: bool,
    packing: u32,
    displacement: i32,
) {
    check_update(cpu, a, None);
    let address = cpu.address(a, displacement);
    psq_st(cpu, memory, s, a, single, packing, displacement);
    cpu.gpr[a] = address;
}
