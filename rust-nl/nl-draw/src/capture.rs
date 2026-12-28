//! Descriptions the console reads during a call, kept for when the display
//! gets to it.

use nl_guest::{Fault, Memory, NlAccess};
use nl_surface::SURFACE_BYTES;

/// A surface and the three view fields of a colour or depth buffer.
const TARGET_BYTES: usize = SURFACE_BYTES + 12;

#[derive(Clone, Default)]
pub struct Capture(Vec<(u32, [u8; TARGET_BYTES])>);

impl Capture {
    pub fn of(memory: &dyn Memory, targets: impl IntoIterator<Item = u32>) -> Self {
        let mut capture = Self::default();
        capture.take(memory, targets);
        capture
    }

    /// Keeps the targets in place of what was kept. One that is not readable
    /// is left out, so that using it fails as it would have.
    pub fn take(&mut self, memory: &dyn Memory, targets: impl IntoIterator<Item = u32>) {
        self.0.clear();
        for address in targets {
            let mut bytes = [0; TARGET_BYTES];
            if memory.read(address, &mut bytes).is_ok() {
                self.0.push((address, bytes));
            }
        }
    }

    fn find(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.0.iter().find_map(|(start, bytes)| {
            let from = address.checked_sub(*start)? as usize;
            bytes.get(from..from.checked_add(length)?)
        })
    }
}

/// The game's memory with what was captured in front of it.
pub struct Captured<'a> {
    capture: &'a Capture,
    memory: &'a dyn Memory,
}

impl<'a> Captured<'a> {
    pub fn new(capture: &'a Capture, memory: &'a dyn Memory) -> Self {
        Self { capture, memory }
    }
}

impl Memory for Captured<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        match self.capture.find(address, bytes.len()) {
            Some(kept) => {
                bytes.copy_from_slice(kept);
                Ok(())
            }
            None => self.memory.read(address, bytes),
        }
    }

    fn write(&mut self, _: u32, _: &[u8]) -> Result<(), Fault> {
        Err(Fault)
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.memory.check(address, length, access)
    }

    fn refuse(&mut self, _: &str, _: u32, _: NlAccess) -> Fault {
        Fault
    }

    fn slice(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.capture
            .find(address, length)
            .or_else(|| self.memory.slice(address, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    fn word(memory: &dyn Memory, address: u32) -> [u8; 4] {
        let mut bytes = [0; 4];
        memory.read(address, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_target_stays_as_it_was_and_the_rest_does_not() {
        let after = BASE + TARGET_BYTES as u32;
        let mut ram = Ram(vec![1; 0x200]);
        let capture = Capture::of(&ram, [BASE]);
        ram.write(BASE, &[2; 0x200]).unwrap();
        let memory = Captured::new(&capture, &ram);
        assert_eq!(word(&memory, BASE), [1; 4]);
        assert_eq!(word(&memory, after - 4), [1; 4]);
        assert_eq!(word(&memory, after), [2; 4]);
        assert_eq!(memory.slice(BASE + 8, 4), Some(&[1; 4][..]));
    }

    #[test]
    fn a_target_that_is_not_readable_is_left_out() {
        let ram = Ram(vec![0; 0x10]);
        let capture = Capture::of(&ram, [BASE]);
        assert!(capture.find(BASE, 4).is_none());
    }
}
