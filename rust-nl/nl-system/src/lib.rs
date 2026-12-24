//! The console's small system libraries: the ones that only answer for a
//! console that is offline, in the foreground and without Wii Remotes.

mod act;
mod alarm;
mod boss;
mod cache;
mod camera;
mod format;
mod microphone;
mod olv;
mod pads;
mod process;
mod registers;
mod report;
#[cfg(test)]
mod tests;
mod zlib;

use nl_guest::{Library, NlLibrary};

/// The console's time base.
const TICKS_PER_SECOND: u64 = 248_625_000 / 4;

/// Writes the 96 bytes of the account's Mii, or returns false if it has none.
pub type NlMiiSource = Option<unsafe extern "C" fn(*mut u8) -> bool>;

/// All of the small libraries. `mii` may be null.
///
/// # Safety
/// `mii` must be safe to call with 96 writable bytes for as long as the
/// result is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_system_new(mii: NlMiiSource) -> *mut NlLibrary {
    NlLibrary::export(libraries(mii))
}

fn libraries(mii: NlMiiSource) -> Vec<Box<dyn Library>> {
    vec![
        Box::new(act::library(mii)),
        Box::new(alarm::library()),
        Box::new(boss::library()),
        Box::new(cache::library()),
        Box::new(camera::library()),
        Box::new(microphone::library()),
        Box::new(olv::library()),
        Box::new(pads::remotes()),
        Box::new(pads::gamepad()),
        Box::new(pads::gamepad_base()),
        Box::new(process::foreground()),
        Box::new(process::hardware()),
        Box::new(process::applications()),
        Box::new(process::title()),
        Box::new(registers::library()),
        Box::new(report::library()),
        Box::new(zlib::library()),
    ]
}
