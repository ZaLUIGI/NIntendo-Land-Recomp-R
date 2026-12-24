use std::ffi::c_void;

/// Where a read call leaves the number of samples it returned.
pub(crate) const SAMPLES_READ: usize = 3;

/// What a hook sees of the game: the registers of the thread that reached the
/// hooked address, and its memory through the two callbacks. Registers a hook
/// changes are carried back when it returns.
#[repr(C)]
pub struct NlGuest {
    pub gpr: [u32; 32],
    pub memory: *mut c_void,
    /// Copies guest memory out; false if the runtime refuses the range.
    pub read:
        unsafe extern "C" fn(memory: *mut c_void, address: u32, bytes: *mut u8, count: u32) -> bool,
    /// Copies into guest memory; false if the runtime refuses the range.
    pub write: unsafe extern "C" fn(
        memory: *mut c_void,
        address: u32,
        bytes: *const u8,
        count: u32,
    ) -> bool,
}

impl NlGuest {
    pub(crate) fn read_bytes(&self, address: u32, bytes: &mut [u8]) -> bool {
        unsafe { (self.read)(self.memory, address, bytes.as_mut_ptr(), bytes.len() as u32) }
    }

    pub(crate) fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> bool {
        unsafe { (self.write)(self.memory, address, bytes.as_ptr(), bytes.len() as u32) }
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
