//! What the runtime calls.

use std::path::Path;

use nl_guest::{Fault, NlConsole, NlLibrary, NlText};

use crate::calls;
use crate::calls::GHS_MUTEX;
use crate::state::{NlDynloadAllocator, NlHeapCall, Shared};
use crate::sys;

/// The coreinit library, shared by the title's calls and the runtime.
pub struct NlCoreinit(Shared);

#[repr(C)]
pub enum NlFontStatus {
    Loaded,
    Unopenable,
    Invalid,
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
unsafe fn shared<'a>(coreinit: *const NlCoreinit) -> &'a Shared {
    // SAFETY: the caller vouches for the pointer.
    unsafe { &(*coreinit).0 }
}

/// # Safety
/// `console` must be valid and nothing else may use it meanwhile.
unsafe fn run(
    console: *const NlConsole,
    work: impl FnOnce(&mut NlConsole) -> Result<(), Fault>,
) -> bool {
    // SAFETY: the caller vouches for the console.
    let mut console = unsafe { *console };
    work(&mut console).is_ok()
}

/// Must be given back to `nl_coreinit_free`.
#[unsafe(no_mangle)]
pub extern "C" fn nl_coreinit_new() -> *mut NlCoreinit {
    Box::into_raw(Box::new(NlCoreinit(Shared::default())))
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_free(coreinit: *mut NlCoreinit) {
    if !coreinit.is_null() {
        // SAFETY: the caller hands back what `nl_coreinit_new` boxed.
        drop(unsafe { Box::from_raw(coreinit) });
    }
}

/// The calls of `coreinit`.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_library(coreinit: *const NlCoreinit) -> *mut NlLibrary {
    // SAFETY: the caller vouches for the pointer.
    NlLibrary::export(calls::libraries(unsafe { shared(coreinit) }.clone()))
}

/// Writes what a title finds in memory when it starts.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and `console` be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_start(
    coreinit: *const NlCoreinit,
    console: *const NlConsole,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let state = shared(coreinit);
        run(console, |memory| {
            state.borrow().heaps.write_base_headers(memory)?;
            state.borrow_mut().init_mutex(memory, GHS_MUTEX)?;
            sys::write_system_info(memory)
        })
    }
}

/// Says where the title imported `OSExitThread` and `_iob`, zero if it did not.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_set_imports(
    coreinit: *const NlCoreinit,
    exit_thread: u32,
    iob: u32,
) {
    // SAFETY: the caller vouches for the pointer.
    let mut state = unsafe { shared(coreinit) }.borrow_mut();
    state.exit_thread = (exit_thread != 0).then_some(exit_thread);
    state.iob_alias = iob;
}

/// Reads the font that `OSGetSharedData` hands out.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`; `path` must be valid text.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_load_font(
    coreinit: *const NlCoreinit,
    path: NlText,
) -> NlFontStatus {
    // SAFETY: the caller vouches for both.
    let (state, path) = unsafe { (shared(coreinit), path.as_str()) };
    let Some(Ok(font)) = path.map(|path| std::fs::read(Path::new(path))) else {
        return NlFontStatus::Unopenable;
    };
    if font.is_empty() || u32::try_from(font.len()).is_err() {
        return NlFontStatus::Invalid;
    }
    state.borrow_mut().font = font;
    NlFontStatus::Loaded
}

/// Runs a heap function for the runtime.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`; `console` and the three
/// `arguments` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_heap(
    coreinit: *const NlCoreinit,
    console: *const NlConsole,
    call: NlHeapCall,
    arguments: *const u32,
    out: *mut u32,
) -> bool {
    // SAFETY: the caller vouches for all the pointers.
    unsafe {
        let state = shared(coreinit);
        let arguments = *arguments.cast::<[u32; 3]>();
        run(console, |memory| {
            let result = state.borrow_mut().heap(memory, call, arguments)?;
            out.write(result);
            Ok(())
        })
    }
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and `console` be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_init_mutex(
    coreinit: *const NlCoreinit,
    console: *const NlConsole,
    address: u32,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let state = shared(coreinit);
        run(console, |memory| {
            state.borrow_mut().init_mutex(memory, address)
        })
    }
}

/// Writes the structure of a thread the runtime starts itself.
///
/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_init_boot_thread(
    console: *const NlConsole,
    address: u32,
    id: u16,
    priority: i32,
    stack_start: u32,
    stack_end: u32,
) -> bool {
    // SAFETY: the caller vouches for the console.
    unsafe {
        run(console, |memory| {
            sys::init_boot_thread(memory, address, id, priority, stack_start, stack_end)
        })
    }
}

/// Takes a thread off the waiters of an object whose timed wait ran out.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and `console` be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_cancel_timed_wait(
    coreinit: *const NlCoreinit,
    console: *const NlConsole,
    thread: u32,
    object: u32,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    unsafe {
        let state = shared(coreinit);
        run(console, |memory| {
            state
                .borrow_mut()
                .sync
                .cancel_timed_wait(memory, thread, object)
        })
    }
}

/// Where the allocator stays while `coreinit` lives. It changes only inside
/// calls.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_dynload(
    coreinit: *const NlCoreinit,
) -> *const NlDynloadAllocator {
    // SAFETY: the caller vouches for the pointer. The cell never moves what it
    // holds, and no reference is made here.
    unsafe { &raw const (*shared(coreinit).as_ptr()).dynload }
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_ticks(coreinit: *const NlCoreinit) -> u64 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(coreinit) }.borrow().ticks
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_advance_ticks(coreinit: *const NlCoreinit, delta: u64) {
    // SAFETY: the caller vouches for the pointer.
    let mut state = unsafe { shared(coreinit) }.borrow_mut();
    state.ticks = state.ticks.wrapping_add(delta);
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_home_button_menu_enabled(coreinit: *const NlCoreinit) -> bool {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(coreinit) }.borrow().home_button_menu
}

/// One bit for each core whose interrupts are off.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_disabled_interrupts_mask(coreinit: *const NlCoreinit) -> u8 {
    // SAFETY: the caller vouches for the pointer.
    let state = unsafe { shared(coreinit) }.borrow();
    (0..)
        .zip(state.interrupts)
        .filter(|&(_, enabled)| !enabled)
        .fold(0, |mask, (core, _)| mask | 1 << core)
}

/// Sets up a mutex as a test wants it.
///
/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_seed_mutex(
    coreinit: *const NlCoreinit,
    address: u32,
    owner: u32,
    recursion: u32,
) {
    // SAFETY: the caller vouches for the pointer.
    let mut state = unsafe { shared(coreinit) }.borrow_mut();
    state.sync.seed_mutex(address, owner, recursion);
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and hold a mutex at `address`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_mutex_owner(coreinit: *const NlCoreinit, address: u32) -> u32 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(coreinit) }
        .borrow()
        .sync
        .mutex_owner(address)
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new` and hold a mutex at `address`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_mutex_recursion(
    coreinit: *const NlCoreinit,
    address: u32,
) -> u32 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(coreinit) }
        .borrow()
        .sync
        .mutex_recursion(address)
}

/// # Safety
/// `coreinit` must come from `nl_coreinit_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_seed_message_queue(coreinit: *const NlCoreinit, address: u32) {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(coreinit) }
        .borrow_mut()
        .sync
        .seed_message_queue(address);
}
