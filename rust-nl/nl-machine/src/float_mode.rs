//! The host's float mode while the game's code runs.

use std::arch::asm;

const NON_IEEE: u32 = 4;
const FLUSH_TO_ZERO: u32 = 0x8000;

fn control() -> u32 {
    let mut control = 0;
    // SAFETY: stores the control word in the variable.
    unsafe { asm!("stmxcsr [{}]", in(reg) &raw mut control, options(nostack)) };
    control
}

fn set_control(control: u32) {
    // SAFETY: only the bit for tiny results differs from what the host set.
    unsafe { asm!("ldmxcsr [{}]", in(reg) &raw const control, options(nostack)) };
}

/// Puts the host's mode back when it goes.
pub struct FloatMode(u32);

impl FloatMode {
    /// In the console's non-IEEE mode a result too small for a normal number
    /// is zero. Games divide by such results where they check for zero.
    pub fn of(fpscr: u32) -> Self {
        let before = control();
        if fpscr & NON_IEEE != 0 {
            set_control(before | FLUSH_TO_ZERO);
        }
        Self(before)
    }
}

impl Drop for FloatMode {
    fn drop(&mut self) {
        set_control(self.0);
    }
}
