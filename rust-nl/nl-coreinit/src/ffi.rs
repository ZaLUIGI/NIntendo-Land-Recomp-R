//! What the C++ coreinit runtime calls into.

use crate::heaps::{self, Heaps};
use crate::memory_ops;
use crate::sync::{NlSyncResult, Sync, WakeCallback};
use crate::sys::{self, NlThreadCreateLayout, NlThreadCreateParams, NlThreadInit};
use crate::time::{self, NlCalendarTime};
use nl_guest::NlConsole;
use std::ffi::c_void;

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

#[unsafe(no_mangle)]
pub extern "C" fn nl_sync_new() -> *mut Sync {
    Box::into_raw(Box::default())
}

/// # Safety
/// `sync` must come from `nl_sync_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_free(sync: *mut Sync) {
    if !sync.is_null() {
        drop(unsafe { Box::from_raw(sync) });
    }
}

/// # Safety
/// `sync` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_seed_mutex(
    sync: *mut Sync,
    address: u32,
    owner: u32,
    recursion: u32,
) {
    unsafe { (*sync).seed_mutex(address, owner, recursion) };
}

/// # Safety
/// `sync` must be valid and hold a mutex at `address`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_mutex_owner(sync: *const Sync, address: u32) -> u32 {
    unsafe { (*sync).mutex_owner(address) }
}

/// # Safety
/// `sync` must be valid and hold a mutex at `address`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_mutex_recursion(sync: *const Sync, address: u32) -> u32 {
    unsafe { (*sync).mutex_recursion(address) }
}

/// # Safety
/// `sync` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_seed_message_queue(sync: *mut Sync, address: u32) {
    unsafe { (*sync).seed_message_queue(address) };
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_erase_mutex(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
) -> bool {
    unsafe { (*sync).erase_mutex(&mut *console, address) }.is_ok()
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_init_mutex(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
) -> bool {
    unsafe { (*sync).init_mutex(&mut *console, address) }.is_ok()
}

/// # Safety
/// `sync`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_lock_mutex(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    current: u32,
    priority: i32,
    out: *mut NlSyncResult,
) -> bool {
    unsafe { write_out((*sync).lock_mutex(&mut *console, address, current, priority), out) }
}

/// # Safety
/// `sync`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_try_lock_mutex(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    current: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out((*sync).try_lock_mutex(&mut *console, address, current), out) }
}

/// # Safety
/// `sync` and `console` must be valid, and `wake` safe for `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_unlock_mutex(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    current: u32,
    context: *mut c_void,
    wake: WakeCallback,
) -> bool {
    unsafe { (*sync).unlock_mutex(&mut *console, address, current, context, wake) }.is_ok()
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_init_event(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    value: bool,
    mode: u32,
) -> bool {
    unsafe { (*sync).init_event(&mut *console, address, value, mode) }.is_ok()
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_reset_event(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
) -> bool {
    unsafe { (*sync).reset_event(&mut *console, address) }.is_ok()
}

/// # Safety
/// `sync`, `console`, and `out` must be valid.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nl_sync_wait_event(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    current: u32,
    priority: i32,
    timed: bool,
    timeout_nanoseconds: u64,
    timed_out: bool,
    out: *mut NlSyncResult,
) -> bool {
    unsafe {
        write_out(
            (*sync).wait_event(
                &mut *console,
                address,
                current,
                priority,
                timed,
                timeout_nanoseconds,
                timed_out,
            ),
            out,
        )
    }
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_cancel_timed_wait(
    sync: *mut Sync,
    console: *mut NlConsole,
    thread: u32,
    wait_object: u32,
) -> bool {
    unsafe { (*sync).cancel_timed_wait(&mut *console, thread, wait_object) }.is_ok()
}

/// # Safety
/// `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_signal_event(
    sync: *mut Sync,
    console: *mut NlConsole,
    address: u32,
    all: bool,
    context: *mut c_void,
    wake: WakeCallback,
    out: *mut NlSyncResult,
) -> bool {
    unsafe { write_out((*sync).signal_event(&mut *console, address, all, context, wake), out) }
}

/// # Safety
/// `sync` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sync_init_message_queue(
    sync: *mut Sync,
    console: *mut NlConsole,
    queue: u32,
    messages: u32,
    size: u32,
) -> bool {
    unsafe { (*sync).init_message_queue(&mut *console, queue, messages, size) }.is_ok()
}

/// # Safety
/// `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nl_sync_send_message(
    sync: *mut Sync,
    console: *mut NlConsole,
    queue: u32,
    message: u32,
    flags: u32,
    current: u32,
    priority: i32,
    context: *mut c_void,
    wake: WakeCallback,
    out: *mut NlSyncResult,
) -> bool {
    unsafe {
        write_out(
            (*sync).send_message(
                &mut *console,
                queue,
                message,
                flags,
                current,
                priority,
                context,
                wake,
            ),
            out,
        )
    }
}

/// # Safety
/// `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nl_sync_receive_message(
    sync: *mut Sync,
    console: *mut NlConsole,
    queue: u32,
    message: u32,
    flags: u32,
    current: u32,
    priority: i32,
    context: *mut c_void,
    wake: WakeCallback,
    out: *mut NlSyncResult,
) -> bool {
    unsafe {
        write_out(
            (*sync).receive_message(
                &mut *console,
                queue,
                message,
                flags,
                current,
                priority,
                context,
                wake,
            ),
            out,
        )
    }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_memmove(
    console: *mut NlConsole,
    destination: u32,
    source: u32,
    count: u32,
) -> bool {
    memory_ops::memmove(unsafe { &mut *console }, destination, source, count).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_memset(
    console: *mut NlConsole,
    destination: u32,
    value: u8,
    count: u32,
) -> bool {
    memory_ops::memset(unsafe { &mut *console }, destination, value, count).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_yaz0_decompress(
    console: *mut NlConsole,
    destination: u32,
    source: u32,
) -> bool {
    memory_ops::yaz0_decompress(unsafe { &mut *console }, destination, source).is_ok()
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_uc_read_sys_config(
    console: *mut NlConsole,
    handle: u32,
    count: u32,
    settings: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out(sys::uc_read_sys_config(&mut *console, handle, count, settings), out) }
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_dynload_acquire(
    console: *mut NlConsole,
    name: u32,
    out_handle: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out(sys::dynload_acquire(&mut *console, name, out_handle), out) }
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_dynload_find_export(
    console: *mut NlConsole,
    handle: u32,
    is_data: u32,
    name: u32,
    out_address: u32,
    out: *mut u32,
) -> bool {
    unsafe {
        write_out(
            sys::dynload_find_export(&mut *console, handle, is_data, name, out_address),
            out,
        )
    }
}

/// # Safety
/// `console` and `init` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_write_thread_struct(
    console: *mut NlConsole,
    init: *const NlThreadInit,
) -> bool {
    sys::write_thread_struct(unsafe { &mut *console }, unsafe { &*init }).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_write_system_info(console: *mut NlConsole) -> bool {
    sys::write_system_info(unsafe { &mut *console }).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_init_boot_thread(
    console: *mut NlConsole,
    address: u32,
    id: u16,
    priority: i32,
    stack_start: u32,
    stack_end: u32,
) -> bool {
    sys::init_boot_thread(
        unsafe { &mut *console },
        address,
        id,
        priority,
        stack_start,
        stack_end,
    )
    .is_ok()
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_get_thread_priority(
    console: *mut NlConsole,
    thread: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out(sys::get_thread_priority(&mut *console, thread), out) }
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_resume_thread_counter(
    console: *mut NlConsole,
    thread: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out(sys::resume_thread_counter(&mut *console, thread), out) }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_set_thread_affinity(
    console: *mut NlConsole,
    thread: u32,
    affinity: u8,
) -> bool {
    sys::set_thread_affinity(unsafe { &mut *console }, thread, affinity).is_ok()
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_get_thread_specific(
    console: *mut NlConsole,
    thread: u32,
    index: u32,
    out: *mut u32,
) -> bool {
    unsafe { write_out(sys::get_thread_specific(&mut *console, thread, index), out) }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_set_thread_specific(
    console: *mut NlConsole,
    thread: u32,
    index: u32,
    value: u32,
) -> bool {
    sys::set_thread_specific(unsafe { &mut *console }, thread, index, value).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_set_thread_name(
    console: *mut NlConsole,
    thread: u32,
    name: u32,
) -> bool {
    sys::set_thread_name(unsafe { &mut *console }, thread, name).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_init_thread_queue(
    console: *mut NlConsole,
    queue: u32,
) -> bool {
    sys::init_thread_queue(unsafe { &mut *console }, queue).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_init_rendezvous(
    console: *mut NlConsole,
    rendezvous: u32,
) -> bool {
    sys::init_rendezvous(unsafe { &mut *console }, rendezvous).is_ok()
}

/// # Safety
/// `console` and `complete` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_wait_rendezvous(
    console: *mut NlConsole,
    rendezvous: u32,
    core: u32,
    core_mask: u32,
    complete: *mut bool,
) -> bool {
    unsafe {
        write_out(
            sys::wait_rendezvous(&mut *console, rendezvous, core, core_mask),
            complete,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_coreinit_is_address_range_dc_valid(begin: u32, size: u32) -> bool {
    sys::is_address_range_dc_valid(begin, size)
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_write_calendar_time(
    console: *mut NlConsole,
    out: u32,
    ticks: i64,
) -> bool {
    sys::write_calendar_time(unsafe { &mut *console }, out, ticks).is_ok()
}

/// # Safety
/// `console`, `params`, and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_validate_create_thread(
    console: *mut NlConsole,
    params: *const NlThreadCreateParams,
    out: *mut NlThreadCreateLayout,
) -> bool {
    unsafe { write_out(sys::validate_create_thread(&mut *console, &*params), out) }
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_ghs_flock_ptr(
    base: u32,
    alias: u32,
    pointer: u32,
    flocks_base: u32,
    out: *mut u32,
) -> bool {
    let Some(result) = sys::ghs_flock_ptr(base, alias, pointer, flocks_base) else {
        return false;
    };
    unsafe { out.write(result) };
    true
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_coreinit_write_shared_font_ptrs(
    console: *mut NlConsole,
    out_address: u32,
    out_size: u32,
    address: u32,
    size: u32,
) -> bool {
    sys::write_shared_font_ptrs(
        unsafe { &mut *console },
        out_address,
        out_size,
        address,
        size,
    )
    .is_ok()
}
