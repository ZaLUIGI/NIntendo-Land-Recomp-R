//! The console's file and save calls, on folders of the host.

mod error;
mod files;
mod guest;
mod host;
#[cfg(test)]
mod tests;

use std::ffi::c_void;
use std::path::Path;

use error::Failure;
use files::{CALLS, Files};
use guest::{Guest, Memory};
use host::Roots;

/// The files and saves of one title.
pub struct NlFiles(Files);

/// Text that is not zero-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlText {
    pub bytes: *const u8,
    pub length: usize,
}

/// The thread that made a call: its registers, and the game's memory through
/// two callbacks that return false for an address the game does not have.
#[repr(C)]
pub struct NlFileGuest {
    pub gpr: *mut u32,
    pub memory: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> bool,
    pub write: unsafe extern "C" fn(*mut c_void, u32, *const u8, u32) -> bool,
}

impl Memory for NlFileGuest {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Failure> {
        // SAFETY: the callback fills exactly the bytes it is given, and the
        // caller of `nl_files_call` vouches for `memory`.
        let read =
            unsafe { (self.read)(self.memory, address, bytes.as_mut_ptr(), bytes.len() as u32) };
        if read { Ok(()) } else { Err(Failure::Fault) }
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Failure> {
        // SAFETY: as for `read`; the callback only reads the bytes.
        let written =
            unsafe { (self.write)(self.memory, address, bytes.as_ptr(), bytes.len() as u32) };
        if written { Ok(()) } else { Err(Failure::Fault) }
    }
}

/// # Safety
/// `text` must be null or point to `length` readable bytes.
unsafe fn text<'a>(text: NlText) -> Option<&'a str> {
    if text.bytes.is_null() {
        return None;
    }
    // SAFETY: the caller vouches for the pointer and the length.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(text.bytes, text.length) }).ok()
}

/// Opens a title's folder. `save` is null for a title without saves.
///
/// # Safety
/// Both texts must be null or readable for their length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_files_new(title: NlText, save: NlText) -> *mut NlFiles {
    // SAFETY: the caller vouches for both texts.
    let (title, save) = unsafe { (text(title), text(save)) };
    let roots = Roots::new(Path::new(title.unwrap_or_default()), save.map(Path::new));
    Box::into_raw(Box::new(NlFiles(Files::new(roots))))
}

/// # Safety
/// `files` must come from `nl_files_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_files_free(files: *mut NlFiles) {
    if !files.is_null() {
        // SAFETY: the caller hands back what `nl_files_new` boxed.
        drop(unsafe { Box::from_raw(files) });
    }
}

/// How many calls there are to bind.
#[unsafe(no_mangle)]
pub extern "C" fn nl_files_call_count() -> usize {
    CALLS.len()
}

/// The library that call `index` belongs to. `index` must be below the count.
#[unsafe(no_mangle)]
pub extern "C" fn nl_files_call_module(index: usize) -> NlText {
    exported(CALLS[index].module)
}

/// The name of call `index`. `index` must be below the count.
#[unsafe(no_mangle)]
pub extern "C" fn nl_files_call_symbol(index: usize) -> NlText {
    exported(CALLS[index].symbol)
}

fn exported(text: &'static str) -> NlText {
    NlText {
        bytes: text.as_ptr(),
        length: text.len(),
    }
}

/// Makes call `index` and leaves its result in register 3. Returns false if
/// the game passed an address it does not have.
///
/// # Safety
/// `files` must come from `nl_files_new`, `guest.gpr` must point to 32
/// registers, and the callbacks must accept `guest.memory`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_files_call(
    files: *mut NlFiles,
    index: usize,
    guest: *mut NlFileGuest,
) -> bool {
    // SAFETY: the caller vouches for all three, and nothing else holds them
    // during the call.
    let (files, memory) = unsafe { (&mut (*files).0, &mut *guest) };
    // SAFETY: `gpr` points to 32 registers.
    let registers = unsafe { &mut *memory.gpr.cast::<[u32; 32]>() };
    let mut guest = Guest {
        gpr: *registers,
        memory,
    };
    match files.run(&CALLS[index], &mut guest) {
        Ok(status) => {
            registers[3] = status as u32;
            true
        }
        Err(_) => false,
    }
}

/// Copies the host path of a content file to `output` and returns its length,
/// or 0 if the file does not exist or the path does not fit.
///
/// # Safety
/// `files` must come from `nl_files_new`, `path` must be readable for its
/// length and `output` writable for `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_files_content_path(
    files: *const NlFiles,
    path: NlText,
    output: *mut u8,
    capacity: usize,
) -> usize {
    // SAFETY: the caller vouches for the text and the files.
    let (Some(path), files) = (unsafe { text(path) }, unsafe { &(*files).0 }) else {
        return 0;
    };
    let Ok(found) = files.roots().content(path, false) else {
        return 0;
    };
    let found = found.path.to_string_lossy();
    let found = found.strip_prefix(r"\\?\").unwrap_or(&found);
    if found.len() > capacity {
        return 0;
    }
    // SAFETY: `output` has room for `capacity` bytes, checked above.
    unsafe { std::ptr::copy_nonoverlapping(found.as_ptr(), output, found.len()) };
    found.len()
}
