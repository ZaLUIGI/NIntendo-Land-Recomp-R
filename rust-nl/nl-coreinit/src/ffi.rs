//! What the C++ coreinit runtime calls into.

use crate::heaps::{self, Heaps};
use crate::time::{self, NlCalendarTime};
use nl_guest::NlConsole;

#[unsafe(no_mangle)]
pub extern "C" fn nl_coreinit_nanoseconds_to_ticks(nanoseconds: u64) -> u64 {
    time::nanoseconds_to_ticks(nanoseconds)
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_coreinit_ticks_to_calendar(ticks: i64) -> NlCalendarTime {
    time::ticks_to_calendar(ticks)
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_heaps_new() -> *mut Heaps {
    Box::into_raw(Box::default())
}

/// # Safety
/// `heaps` must come from `nl_heaps_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_free(heaps: *mut Heaps) {
    if !heaps.is_null() {
        drop(unsafe { Box::from_raw(heaps) });
    }
}

/// # Safety
/// `heaps` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_write_base_headers(
    heaps: *const Heaps,
    console: *mut NlConsole,
) -> bool {
    unsafe { (*heaps).write_base_headers(&mut *console) }.is_ok()
}

/// # Safety
/// `console` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_base_heap(
    console: *mut NlConsole,
    kind: u32,
    out: *mut u32,
) -> bool {
    match heaps::base_heap(unsafe { &mut *console }, kind) {
        Ok(handle) => {
            unsafe { out.write(handle) };
            true
        }
        Err(_) => false,
    }
}

unsafe fn write_out<T>(result: Result<T, nl_guest::Fault>, out: *mut T) -> bool {
    match result {
        Ok(value) => {
            unsafe { out.write(value) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_create_frame(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    base: u32,
    size: u32,
    flags: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).create_frame_heap(&mut *console, base, size, flags), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_destroy_frame(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    handle: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).destroy_frame_heap(&mut *console, handle), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_alloc_frame(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    handle: u32,
    size: u32,
    alignment: i32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).allocate_frame(&mut *console, handle, size, alignment), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_frame_allocatable(
    heaps: *const Heaps,
    console: *mut NlConsole,
    handle: u32,
    alignment: i32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).frame_allocatable(&mut *console, handle, alignment), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_create_expanded(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    base: u32,
    size: u32,
    flags: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).create_expanded_heap(&mut *console, base, size, flags), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_destroy_expanded(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    handle: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).destroy_expanded_heap(&mut *console, handle), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_alloc_expanded(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    handle: u32,
    size: u32,
    alignment: i32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).allocate_expanded(&mut *console, handle, size, alignment), out) }
}

/// # Safety
/// `heaps` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_free_expanded(
    heaps: *mut Heaps,
    console: *mut NlConsole,
    handle: u32,
    address: u32,
) -> bool {
    unsafe { (*heaps).free_expanded(&mut *console, handle, address) }.is_ok()
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_expanded_allocatable(
    heaps: *const Heaps,
    console: *mut NlConsole,
    handle: u32,
    alignment: i32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).expanded_allocatable(&mut *console, handle, alignment), out) }
}

/// # Safety
/// `heaps`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_heaps_expanded_total_free(
    heaps: *const Heaps,
    console: *mut NlConsole,
    handle: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*heaps).expanded_total_free(&mut *console, handle), out) }
}
