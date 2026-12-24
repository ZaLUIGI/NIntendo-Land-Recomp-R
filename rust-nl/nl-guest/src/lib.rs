//! What every console library in this workspace shares: the thread that makes
//! a call, the list of calls, and the C interface the runtime binds them by.

mod guest;
mod library;
#[cfg(feature = "testing")]
pub mod testing;

use std::ffi::c_void;

pub use guest::{Fault, Guest, Memory};
pub use library::{Call, Library, Module, Name};

/// Console libraries behind one list of calls.
pub struct NlLibrary(Vec<Box<dyn Library>>);

impl NlLibrary {
    /// Hands the libraries to the runtime, which gives them back to
    /// `nl_library_free`.
    pub fn export(parts: Vec<Box<dyn Library>>) -> *mut Self {
        Box::into_raw(Box::new(Self(parts)))
    }

    fn locate(&self, mut index: usize) -> Option<(usize, usize)> {
        for (part, library) in self.0.iter().enumerate() {
            if index < library.len() {
                return Some((part, index));
            }
            index -= library.len();
        }
        None
    }

    fn name(&self, index: usize) -> Option<Name> {
        let (part, index) = self.locate(index)?;
        Some(self.0[part].name(index))
    }
}

/// Text that is not zero-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlText {
    pub bytes: *const u8,
    pub length: usize,
}

impl From<&str> for NlText {
    fn from(text: &str) -> Self {
        Self {
            bytes: text.as_ptr(),
            length: text.len(),
        }
    }
}

impl NlText {
    /// # Safety
    /// The text must be null or point to `length` readable bytes that outlive
    /// the result.
    pub unsafe fn as_str<'a>(self) -> Option<&'a str> {
        if self.bytes.is_null() {
            return None;
        }
        // SAFETY: the caller vouches for the pointer and the length.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.bytes, self.length) }).ok()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlAccess {
    Read,
    Write,
    Execute,
}

/// The thread that makes a call. The callbacks reach the game's memory; those
/// that return false keep the reason, and the call then returns false too.
#[repr(C)]
pub struct NlCaller {
    pub gpr: *mut u32,
    pub fpr: *mut u64,
    pub memory: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> bool,
    pub write: unsafe extern "C" fn(*mut c_void, u32, *const u8, u32) -> bool,
    pub check: unsafe extern "C" fn(*mut c_void, u32, u32, NlAccess) -> bool,
    pub refuse: unsafe extern "C" fn(*mut c_void, NlText, u32, NlAccess),
}

fn allowed(allowed: bool) -> Result<(), Fault> {
    if allowed { Ok(()) } else { Err(Fault) }
}

impl Memory for NlCaller {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        // SAFETY: the callback fills exactly the bytes it is given, and the
        // caller of `nl_library_call` vouches for `memory`.
        allowed(unsafe {
            (self.read)(self.memory, address, bytes.as_mut_ptr(), bytes.len() as u32)
        })
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        // SAFETY: as for `read`; the callback only reads the bytes.
        allowed(unsafe { (self.write)(self.memory, address, bytes.as_ptr(), bytes.len() as u32) })
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        // SAFETY: as for `read`; no pointer but `memory` is passed.
        allowed(unsafe { (self.check)(self.memory, address, length, access) })
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        // SAFETY: as for `read`; the callback copies the text.
        unsafe { (self.refuse)(self.memory, reason.into(), address, access) };
        Fault
    }
}

/// # Safety
/// `library` must come from this workspace and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_free(library: *mut NlLibrary) {
    if !library.is_null() {
        // SAFETY: the caller hands back what `export` boxed.
        drop(unsafe { Box::from_raw(library) });
    }
}

/// Names call `index`. Returns false when there are no more calls.
///
/// # Safety
/// `library` must come from this workspace; `module` and `symbol` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_name(
    library: *const NlLibrary,
    index: usize,
    module: *mut NlText,
    symbol: *mut NlText,
) -> bool {
    // SAFETY: the caller vouches for the library.
    let Some(name) = (unsafe { &*library }).name(index) else {
        return false;
    };
    // SAFETY: the caller vouches for both outputs.
    unsafe {
        module.write(name.module.into());
        symbol.write(name.symbol.into());
    }
    true
}

/// Makes call `index`. Returns false if the game has to stop.
///
/// # Safety
/// `library` must come from this workspace and `index` have a name in it.
/// `caller` must hold 32 general registers, 32 pairs of floating-point
/// registers, and callbacks that accept its `memory`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_call(
    library: *mut NlLibrary,
    index: usize,
    caller: *mut NlCaller,
) -> bool {
    // SAFETY: the caller vouches for both, and nothing else uses them during
    // the call.
    let (library, caller) = unsafe { (&mut *library, &mut *caller) };
    // SAFETY: the registers are separate arrays of these sizes.
    let (gpr, fpr) = unsafe {
        (
            &mut *caller.gpr.cast::<[u32; 32]>(),
            &mut *caller.fpr.cast::<[[u64; 2]; 32]>(),
        )
    };
    let Some((part, index)) = library.locate(index) else {
        return false;
    };
    library.0[part]
        .call(
            index,
            &mut Guest {
                gpr,
                fpr,
                memory: caller,
            },
        )
        .is_ok()
}
