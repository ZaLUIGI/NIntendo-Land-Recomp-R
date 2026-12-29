//! The state of one processor core.

use crate::host::{self, Executor};
use crate::{Memory, Ram, range_has_patch};

const SUMMARY_OVERFLOW: u32 = 1 << 31;
const OVERFLOW: u32 = 1 << 30;
const CARRY: u32 = 1 << 29;
const COMPARE_SHIFT: u32 = 12;
const COMPARE_MASK: u32 = 0xF << COMPARE_SHIFT;

/// The first fields of the runtime's `CPUContext`, in the same order.
#[repr(C)]
pub struct Cpu {
    pub gpr: [u32; 32],
    /// The two halves of each paired single, as doubles.
    pub fpr: [[u64; 2]; 32],
    /// One condition field per byte: less, greater, equal, summary overflow.
    pub cr: [u8; 8],
    pub xer: u32,
    pub lr: u32,
    pub ctr: u32,
    pub pc: u32,
    pub fpscr: u32,
    pub reservation_address: u32,
    pub reservation_value: u32,
    pub reservation_valid: bool,
    pub instruction_count: u64,
    pub native_instruction_endpoint: u64,
    native_executor: Option<&'static Executor>,
}

impl Cpu {
    /// Counts an instruction as started.
    #[inline]
    pub fn count(&mut self) {
        self.instruction_count += 1;
    }

    /// Whether `count` instructions fit in before the scheduler's turn comes.
    #[inline]
    pub fn has_time(&self, count: u32) -> bool {
        self.instruction_count + u64::from(count) <= self.native_instruction_endpoint
    }

    /// Whether all code from `start` up to `end` is what was recompiled.
    /// Without an executor another program loaded it, and may have changed it.
    #[inline]
    pub fn runs_original(&self, start: u32, end: u32) -> bool {
        self.native_executor
            .is_some_and(|executor| !host::nl_ppc_has_patch(executor, start, end))
            && !range_has_patch(start, (end - start) / 4)
    }

    /// Whether the block of `count` instructions at `start` may run where
    /// some code was changed. `words` are addresses with the instructions that
    /// must be there.
    #[cold]
    pub fn may_run(&self, memory: &impl Ram, start: u32, count: u32, words: &[(u32, u32)]) -> bool {
        let unchanged = match self.native_executor {
            Some(executor) => !host::nl_ppc_has_patch(executor, start, start + 4),
            None => words
                .iter()
                .all(|&(address, word)| memory.read32(address, address) == word),
        };
        unchanged && !range_has_patch(start, count)
    }

    /// Runs the function at the program counter. Returns whether it came back to
    /// `after`; if not, the caller has to return too.
    #[inline]
    pub fn call(&mut self, memory: &mut Memory, after: u32) -> bool {
        match self.native_executor {
            Some(executor) => host::nl_ppc_call(executor, self, memory, after),
            None => false,
        }
    }

    #[inline]
    pub(crate) fn next(&mut self) {
        self.pc = self.pc.wrapping_add(4);
    }

    /// Stores the result of an instruction, compares it with zero if asked and
    /// moves on.
    #[inline]
    pub(crate) fn finish(&mut self, register: usize, value: u32, record: bool) {
        self.gpr[register] = value;
        if record {
            self.compare(0, value as i32, 0);
        }
        self.next();
    }

    #[inline]
    pub(crate) fn compare<T: PartialOrd>(&mut self, field: usize, a: T, b: T) {
        let summary = self.xer & SUMMARY_OVERFLOW != 0;
        self.set_condition(field, a < b, a > b, a == b, summary);
    }

    #[inline]
    pub(crate) fn compare_floats(&mut self, field: usize, a: f64, b: f64) {
        let unordered = a.is_nan() || b.is_nan();
        self.set_condition(field, a < b, a > b, a == b, unordered);
        self.fpscr = (self.fpscr & !COMPARE_MASK) | (u32::from(self.cr[field]) << COMPARE_SHIFT);
    }

    #[inline]
    fn set_condition(&mut self, field: usize, less: bool, greater: bool, equal: bool, last: bool) {
        self.cr[field] =
            u8::from(less) << 3 | u8::from(greater) << 2 | u8::from(equal) << 1 | u8::from(last);
    }

    /// The result of a conditional store.
    #[inline]
    pub(crate) fn set_stored(&mut self, stored: bool) {
        let summary = self.xer & SUMMARY_OVERFLOW != 0;
        self.set_condition(0, false, false, stored, summary);
    }

    #[inline]
    pub(crate) fn condition(&self, bit: usize) -> bool {
        (self.cr[bit / 4] >> (3 - bit % 4)) & 1 != 0
    }

    #[inline]
    pub(crate) fn set_condition_bit(&mut self, bit: usize, value: bool) {
        let mask = 1 << (3 - bit % 4);
        let field = &mut self.cr[bit / 4];
        *field = if value { *field | mask } else { *field & !mask };
    }

    #[inline]
    pub(crate) fn carry(&self) -> bool {
        self.xer & CARRY != 0
    }

    #[inline]
    pub(crate) fn set_carry(&mut self, carry: bool) {
        self.xer = (self.xer & !CARRY) | if carry { CARRY } else { 0 };
    }

    #[inline]
    pub(crate) fn set_overflow(&mut self, overflow: bool) {
        self.xer &= !OVERFLOW;
        if overflow {
            self.xer |= OVERFLOW | SUMMARY_OVERFLOW;
        }
    }

    /// Register `a`, or zero for register 0, which addresses treat as nothing.
    #[inline]
    pub(crate) fn base(&self, a: usize) -> u32 {
        if a == 0 { 0 } else { self.gpr[a] }
    }

    #[inline]
    pub(crate) fn address(&self, a: usize, displacement: i32) -> u32 {
        self.base(a).wrapping_add(displacement as u32)
    }

    #[inline]
    pub(crate) fn indexed(&self, a: usize, b: usize) -> u32 {
        self.base(a).wrapping_add(self.gpr[b])
    }

    #[inline]
    pub(crate) fn double(&self, register: usize) -> f64 {
        f64::from_bits(self.fpr[register][0])
    }

    /// One half of a paired single.
    #[inline]
    pub(crate) fn half(&self, register: usize, half: usize) -> f64 {
        f64::from_bits(self.fpr[register][half])
    }

    #[inline]
    pub(crate) fn set_double(&mut self, register: usize, value: f64) {
        self.fpr[register][0] = value.to_bits();
    }

    /// Rounds a single-precision result, which fills both halves.
    #[inline]
    pub(crate) fn set_single(&mut self, register: usize, value: f64) {
        let bits = f64::from(value as f32).to_bits();
        self.fpr[register] = [bits, bits];
    }

    #[cfg(test)]
    pub fn new(pc: u32) -> Self {
        Self {
            gpr: [0; 32],
            fpr: [[0; 2]; 32],
            cr: [0; 8],
            xer: 0,
            lr: 0,
            ctr: 0,
            pc,
            fpscr: 0,
            reservation_address: 0,
            reservation_value: 0,
            reservation_valid: false,
            instruction_count: 0,
            native_instruction_endpoint: 0,
            native_executor: None,
        }
    }
}
