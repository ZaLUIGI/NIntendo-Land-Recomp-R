//! The runtime's `CPUContext`: what recompiled code knows of it, followed by
//! what only the runtime reads.

use std::mem::{offset_of, size_of};

use nl_ppc::Cpu;

pub const HISTORY: usize = 32;

/// A word that may be missing.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MaybeWord {
    pub word: u32,
    pub present: bool,
}

#[repr(C)]
pub struct Context {
    pub cpu: Cpu,
    /// The instruction the interpreter is on.
    pub current_instruction: MaybeWord,
    pub pc_history: [u32; HISTORY],
    pub history_size: usize,
    pub history_cursor: usize,
    pub running: bool,
}

// cpu_context.h asserts the same numbers.
const _: () = assert!(size_of::<Cpu>() == 704);
const _: () = assert!(offset_of!(Context, pc_history) == 712);
const _: () = assert!(offset_of!(Context, history_size) == 840);
const _: () = assert!(offset_of!(Context, running) == 856);

impl Context {
    /// Records the instruction that is about to be interpreted.
    #[inline]
    pub fn trace(&mut self, word: u32) {
        self.current_instruction = MaybeWord {
            word,
            present: true,
        };
        self.pc_history[self.history_cursor] = self.cpu.pc;
        self.history_cursor = (self.history_cursor + 1) % HISTORY;
        self.history_size = HISTORY.min(self.history_size + 1);
        self.cpu.count();
    }
}
