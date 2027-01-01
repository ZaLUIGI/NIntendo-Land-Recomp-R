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

/// Where the readings of the controllers come from. Every function gets
/// `context`, and those for a remote its number from 0 to 3.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlControllers {
    pub context: *mut c_void,
    /// Fills the 172 bytes of a reading, with the held buttons first, or
    /// returns false if there is no GamePad.
    pub read_gamepad: unsafe extern "C" fn(*mut c_void, *mut u8) -> bool,
    pub has_remote: unsafe extern "C" fn(*mut c_void, u32) -> bool,
    /// The same for the 240 bytes of a remote's reading.
    pub read_remote: unsafe extern "C" fn(*mut c_void, u32, *mut u8) -> bool,
    /// Starts or stops the GamePad motor with `bits` MSB-first steps at 120 Hz.
    pub set_gamepad_motor: unsafe extern "C" fn(*mut c_void, *const u8, u8),
    /// Starts or stops one Wii Remote's motor.
    pub set_remote_motor: unsafe extern "C" fn(*mut c_void, u32, bool),
}

/// All of the small libraries. `mii` may be null.
///
/// # Safety
/// `mii` must be safe to call with 96 writable bytes, and the functions of
/// `controllers` with its context and their bytes, for as long as the result is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_system_new(
    mii: NlMiiSource,
    controllers: NlControllers,
) -> *mut NlLibrary {
    NlLibrary::export(libraries(mii, controllers))
}

/// The libraries of `nl_system_new`.
///
/// # Safety
/// As for `nl_system_new`.
pub unsafe fn system_libraries(
    mii: NlMiiSource,
    controllers: NlControllers,
) -> Vec<Box<dyn Library>> {
    libraries(mii, controllers)
}

fn libraries(mii: NlMiiSource, controllers: NlControllers) -> Vec<Box<dyn Library>> {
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
        Box::new(pads::remotes(controllers)),
        Box::new(pads::gamepad(controllers)),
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
