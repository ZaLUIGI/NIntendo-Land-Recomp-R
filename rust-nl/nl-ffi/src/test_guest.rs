//! A guest whose memory is a byte vector, for tests of the hooks.

use crate::guest::{NlGuest, SAMPLES_READ};
use std::ffi::c_void;

pub(crate) const READER_ADDRESS: u32 = 0x100;
pub(crate) const REMOTE_BASE: u32 = 0x2000;

unsafe extern "C" fn read(memory: *mut c_void, address: u32, bytes: *mut u8, count: u32) -> bool {
    let memory = unsafe { &*(memory as *const Vec<u8>) };
    let Some(range) = memory.get(address as usize..(address + count) as usize) else {
        return false;
    };
    unsafe { std::ptr::copy_nonoverlapping(range.as_ptr(), bytes, range.len()) };
    true
}

unsafe extern "C" fn write(
    memory: *mut c_void,
    address: u32,
    bytes: *const u8,
    count: u32,
) -> bool {
    let memory = unsafe { &mut *(memory as *mut Vec<u8>) };
    let Some(range) = memory.get_mut(address as usize..(address + count) as usize) else {
        return false;
    };
    unsafe { std::ptr::copy_nonoverlapping(bytes, range.as_mut_ptr(), range.len()) };
    true
}

fn guest_over(memory: &mut Vec<u8>, samples_read: i32) -> NlGuest {
    let mut gpr = [0; 32];
    gpr[SAMPLES_READ] = samples_read as u32;
    NlGuest {
        gpr,
        memory: (memory as *mut Vec<u8>).cast(),
        read,
        write,
    }
}

/// A guest that has just read the GamePad.
pub(crate) fn gamepad_guest(memory: &mut Vec<u8>, samples_read: i32) -> NlGuest {
    let mut guest = guest_over(memory, samples_read);
    guest.gpr[31] = READER_ADDRESS;
    guest
}

/// A guest that has just read the Wii Remote on `channel`.
pub(crate) fn remote_guest(memory: &mut Vec<u8>, channel: u32, samples_read: i32) -> NlGuest {
    let mut guest = guest_over(memory, samples_read);
    guest.gpr[30] = REMOTE_BASE;
    guest.gpr[31] = REMOTE_BASE + channel * 0xF08;
    guest
}
