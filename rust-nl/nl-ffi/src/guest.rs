/// Where a read call leaves the number of samples it returned.
pub(crate) const SAMPLES_READ: usize = 3;

/// The game's memory as a hook uses it: false for a range that is refused.
pub(crate) trait HookMemory {
    fn read(&self, address: u32, bytes: &mut [u8]) -> bool;
    fn write(&mut self, address: u32, bytes: &[u8]) -> bool;
}

/// What a hook sees of the game: the registers of the thread that reached the
/// hooked address, and its memory. Registers a hook changes are carried back
/// when it returns.
pub(crate) struct Guest<'a> {
    pub gpr: [u32; 32],
    pub memory: &'a mut dyn HookMemory,
}

impl Guest<'_> {
    pub(crate) fn read_bytes(&self, address: u32, bytes: &mut [u8]) -> bool {
        self.memory.read(address, bytes)
    }

    pub(crate) fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> bool {
        self.memory.write(address, bytes)
    }

    pub(crate) fn write_word(&mut self, address: u32, value: u32) -> bool {
        self.write_bytes(address, &value.to_be_bytes())
    }

    /// Puts `sample` in place of the first sample a read returned, clears
    /// the error word and says one sample came back.
    pub(crate) fn replace_first_sample(&mut self, samples: u32, error: u32, sample: &[u8]) -> bool {
        let no_error = 0;
        let replaced = self.write_bytes(samples, sample) && self.write_word(error, no_error);
        if replaced {
            self.gpr[SAMPLES_READ] = 1;
        }
        replaced
    }
}
