//! What the runtime calls.

use std::ffi::c_void;

use nl_guest::{Memory, NlConsole, NlHook, NlLibrary, NlText};

use crate::calls::Gx2Calls;
use crate::commands;
use crate::display_list::Replayed;
use crate::gpu_state::NlGx2State;
use crate::runtime::{self, Shared};
use crate::state;
use crate::surface_copy::{SliceOf, copy_surface};

/// The graphics library, shared by the title's calls and the runtime.
pub struct NlGx2(Shared);

/// Runs one recorded command: eight general and eight floating-point argument
/// registers, and the stack pointer unless that is zero. Returns false to stop
/// the replay.
pub type NlGx2Replay = unsafe extern "C" fn(
    context: *mut c_void,
    command: u32,
    gpr: *const u32,
    fpr: *const u64,
    stack_pointer: u32,
) -> bool;

/// # Safety
/// `gx2` must come from `nl_gx2_new`.
unsafe fn shared<'a>(gx2: *const NlGx2) -> &'a Shared {
    // SAFETY: the caller vouches for the pointer.
    unsafe { &(*gx2).0 }
}

/// # Safety
/// `symbol` must be null or valid UTF-8 for its length.
unsafe fn text<'a>(symbol: NlText) -> &'a str {
    // SAFETY: the caller vouches for the text.
    unsafe { symbol.as_str() }.unwrap_or("")
}

/// # Safety
/// `symbol` must be null or valid UTF-8 for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_is_gpu_command(symbol: NlText) -> bool {
    // SAFETY: the caller vouches for the text.
    commands::is_gx2_gpu_command(unsafe { text(symbol) })
}

/// Must be given back to `nl_gx2_free`.
#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_new() -> *mut NlGx2 {
    Box::into_raw(Box::new(NlGx2(Shared::default())))
}

/// # Safety
/// `gx2` must come from `nl_gx2_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_free(gx2: *mut NlGx2) {
    if !gx2.is_null() {
        // SAFETY: the caller hands back what `nl_gx2_new` boxed.
        drop(unsafe { Box::from_raw(gx2) });
    }
}

/// The calls of `gx2`.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_library(gx2: *const NlGx2) -> *mut NlLibrary {
    // SAFETY: the caller vouches for the pointer.
    let calls = Gx2Calls(unsafe { shared(gx2) }.clone());
    NlLibrary::export(vec![Box::new(calls)])
}

/// Where the state stays while `gx2` lives. It changes only inside calls, and
/// must not be read while one is changing it.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_state(gx2: *const NlGx2) -> *const NlGx2State {
    // SAFETY: the caller vouches for the pointer. The cell never moves what it
    // holds, and no reference is made here.
    unsafe { &raw const (*shared(gx2).as_ptr()).state }
}

/// Sets what is run for each event, or nothing if `hook` is null. With
/// `gpu_surfaces` the guest memory of colour, depth and scan buffers is left
/// alone.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`; `hook` must be null or readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_set_events(
    gx2: *const NlGx2,
    hook: *const NlHook,
    gpu_surfaces: bool,
) {
    // SAFETY: the caller vouches for both pointers.
    let (gx2, hook) = unsafe { (shared(gx2), hook.as_ref()) };
    let mut gx2 = gx2.borrow_mut();
    gx2.events = hook.copied();
    gx2.gpu_surfaces = gpu_surfaces;
}

/// The texture descriptors bound to a stage, one after another.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_texture_bytes(gx2: *const NlGx2, pixel: bool) -> *const u8 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(gx2) }
        .borrow()
        .bindings
        .texture_bytes(pixel)
}

/// The sampler descriptors bound to a stage, one after another.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_sampler_bytes(gx2: *const NlGx2, pixel: bool) -> *const u8 {
    // SAFETY: the caller vouches for the pointer.
    unsafe { shared(gx2) }
        .borrow()
        .bindings
        .sampler_bytes(pixel)
}

/// Takes the oldest range the title has invalidated. Returns false if there is
/// none.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`; `address` and `size` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_take_invalidate(
    gx2: *const NlGx2,
    address: *mut u32,
    size: *mut u32,
) -> bool {
    // SAFETY: the caller vouches for the pointer.
    let Some(range) = unsafe { shared(gx2) }.borrow_mut().invalidates.pop_front() else {
        return false;
    };
    // SAFETY: the caller vouches for both outputs.
    unsafe {
        address.write(range.0);
        size.write(range.1);
    }
    true
}

/// Copies the picture of screen `target` into `output`.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`, the callbacks of `console` must accept
/// its `context`, `output` must be writable for `length` bytes and `copied`
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_copy_scan_buffer(
    gx2: *const NlGx2,
    console: *const NlConsole,
    target: u32,
    output: *mut u8,
    length: usize,
    copied: *mut bool,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    let (gx2, console) = unsafe { (shared(gx2), &*console) };
    let scan = {
        let state = &gx2.borrow().state;
        match target {
            1 => state.tv_scan_buffer.target(),
            4 => state.drc_scan_buffer.target(),
            _ => Default::default(),
        }
    };
    let bytes = match length {
        0 => &mut [],
        // SAFETY: the caller vouches for the output.
        _ => unsafe { std::slice::from_raw_parts_mut(output, length) },
    };
    let result = state::copy_scan_buffer(console, &scan, bytes);
    // SAFETY: the caller vouches for the output.
    unsafe { copied.write(result == Ok(true)) };
    result.is_ok()
}

/// Makes `symbol` a command that display lists can hold, and returns its
/// number, which is never zero.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`; `symbol` must be valid text.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_register_command(gx2: *const NlGx2, symbol: NlText) -> u32 {
    // SAFETY: the caller vouches for both.
    let (gx2, symbol) = unsafe { (shared(gx2), text(symbol)) };
    gx2.borrow_mut().register_command(symbol)
}

/// Adds command `command` to the list that `core` is recording, and sets
/// `recorded` if there is one.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`, `command` from
/// `nl_gx2_register_command`, `core` be below 3, and the callbacks of
/// `console` accept its `context`. `gpr` must hold 32 registers, `fpr` 32
/// pairs, and `recorded` be writable.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nl_gx2_record(
    gx2: *const NlGx2,
    console: *const NlConsole,
    core: u32,
    command: u32,
    gpr: *const u32,
    fpr: *const u64,
    pc: u32,
    lr: u32,
    recorded: *mut bool,
) -> bool {
    // SAFETY: the caller vouches for the pointers and the register counts.
    let (gx2, mut console, gpr, fpr) = unsafe {
        (
            shared(gx2),
            *console,
            &*gpr.cast::<[u32; 32]>(),
            &*fpr.cast::<[[u64; 2]; 32]>(),
        )
    };
    let result =
        gx2.borrow_mut()
            .record(&mut console, core as usize, command, (gpr, fpr), (pc, lr));
    // SAFETY: the caller vouches for the output.
    unsafe { recorded.write(result == Ok(true)) };
    result.is_ok()
}

/// Replays the display lists at `address` that cover `size` bytes.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`, the callbacks of `console` must accept
/// its `context`, and `replay` must accept `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_call_display_list(
    gx2: *const NlGx2,
    console: *const NlConsole,
    address: u32,
    size: u32,
    context: *mut c_void,
    replay: NlGx2Replay,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    let (gx2, mut console) = unsafe { (shared(gx2), *console) };
    let mut run = |command: Replayed| {
        // SAFETY: the caller vouches for `replay`, which gets eight registers
        // of each kind.
        unsafe {
            replay(
                context,
                command.command,
                command.gpr.as_ptr(),
                command.fpr.as_ptr(),
                command.stack_pointer,
            )
        }
    };
    let memory: &mut dyn Memory = &mut console;
    runtime::call_display_list(gx2, memory, address, size, &mut run).is_ok()
}

/// Copies one slice of a surface to another. Both arrays name the surface
/// structure, the level and the slice.
///
/// # Safety
/// The callbacks of `console` must accept its `context`; `source` and
/// `destination` must each hold three words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_copy_surface(
    console: *const NlConsole,
    source: *const u32,
    destination: *const u32,
) -> bool {
    // SAFETY: the caller vouches for the pointers and the lengths.
    let (mut console, source, destination) = unsafe {
        (
            *console,
            *source.cast::<[u32; 3]>(),
            *destination.cast::<[u32; 3]>(),
        )
    };
    let slice = |[address, level, slice]: [u32; 3]| SliceOf {
        address,
        level,
        slice,
    };
    copy_surface(&mut console, slice(source), slice(destination)).is_ok()
}
