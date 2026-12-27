//! A guest whose memory is a byte vector, for tests of the hooks.

use crate::guest::{Guest, HookMemory, SAMPLES_READ};

pub(crate) const READER_ADDRESS: u32 = 0x100;
pub(crate) const REMOTE_BASE: u32 = 0x2000;

fn range(address: u32, count: usize) -> std::ops::Range<usize> {
    address as usize..address as usize + count
}

impl HookMemory for Vec<u8> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> bool {
        let found = self.get(range(address, bytes.len()));
        found.map(|found| bytes.copy_from_slice(found)).is_some()
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> bool {
        let found = self.get_mut(range(address, bytes.len()));
        found.map(|found| found.copy_from_slice(bytes)).is_some()
    }
}

fn guest_over(memory: &mut Vec<u8>, samples_read: i32) -> Guest<'_> {
    let mut gpr = [0; 32];
    gpr[SAMPLES_READ] = samples_read as u32;
    Guest { gpr, memory }
}

/// A guest that has just read the GamePad.
pub(crate) fn gamepad_guest(memory: &mut Vec<u8>, samples_read: i32) -> Guest<'_> {
    let mut guest = guest_over(memory, samples_read);
    guest.gpr[31] = READER_ADDRESS;
    guest
}

/// A guest that has just read the Wii Remote on `channel`.
pub(crate) fn remote_guest(memory: &mut Vec<u8>, channel: u32, samples_read: i32) -> Guest<'_> {
    let mut guest = guest_over(memory, samples_read);
    guest.gpr[30] = REMOTE_BASE;
    guest.gpr[31] = REMOTE_BASE + channel * 0xF08;
    guest
}
