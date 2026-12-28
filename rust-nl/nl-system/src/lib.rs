//! The console's small system libraries: the ones that only answer for a
//! console that is offline, in the foreground and without Wii Remotes.

mod act;
mod alarm;
mod boss;
mod cache;
mod camera;
mod format;
mod microphone;
mod mptask;
mod network;
mod olv;
mod pads;
mod process;
mod registers;
mod report;
#[cfg(test)]
mod tests;
mod uds;
mod unit_heap;
mod zlib;

use std::ffi::c_void;

use nl_guest::{Library, NlLibrary};

/// The console's time base.
const TICKS_PER_SECOND: u64 = 248_625_000 / 4;

/// Writes the 96 bytes of the account's Mii, or returns false if it has none.
pub type NlMiiSource = Option<unsafe extern "C" fn(*mut u8) -> bool>;

/// Where the GamePad's readings come from. `read` gets `context` and fills the
/// 172 bytes of one, with the held buttons first, or returns false if there is
/// no GamePad.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlGamepad {
    pub context: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, *mut u8) -> bool,
}

/// All of the small libraries. `mii` may be null.
///
/// # Safety
/// `mii` must be safe to call with 96 writable bytes, and `gamepad.read` with
/// its context and 172, for as long as the result is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_system_new(mii: NlMiiSource, gamepad: NlGamepad) -> *mut NlLibrary {
    NlLibrary::export(libraries(mii, gamepad))
}

/// The libraries of `nl_system_new`.
///
/// # Safety
/// As for `nl_system_new`.
pub unsafe fn system_libraries(mii: NlMiiSource, gamepad: NlGamepad) -> Vec<Box<dyn Library>> {
    libraries(mii, gamepad)
}

fn libraries(mii: NlMiiSource, gamepad: NlGamepad) -> Vec<Box<dyn Library>> {
    vec![
        Box::new(act::library(mii)),
        Box::new(alarm::library()),
        Box::new(boss::library()),
        Box::new(cache::library()),
        Box::new(camera::library()),
        Box::new(microphone::library()),
        Box::new(mptask::library()),
        Box::new(network::connection()),
        Box::new(network::curl()),
        Box::new(network::ndm()),
        Box::new(network::sockets()),
        Box::new(olv::library()),
        Box::new(pads::remotes()),
        Box::new(pads::gamepad(gamepad)),
        Box::new(pads::gamepad_base()),
        Box::new(process::foreground()),
        Box::new(process::hardware()),
        Box::new(process::applications()),
        Box::new(process::title()),
        Box::new(registers::library()),
        Box::new(report::library()),
        Box::new(uds::library()),
        Box::new(unit_heap::library()),
        Box::new(zlib::library()),
    ]
}
