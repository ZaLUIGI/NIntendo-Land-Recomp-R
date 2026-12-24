//! What the C++ side calls.

use crate::copy::{self, NlSurfaceSlice};
use crate::layout::{self, NlLayoutError, NlSurfaceLayout};
use crate::scan::{self, NlScanBuffer, NlScanError};
use crate::surface::{NlSurface, NlSurfaceShape, SURFACE_BYTES, TILE_2D_THIN};
use std::ffi::c_char;

/// Why something failed, as text that ends with a zero.
#[repr(C)]
pub struct NlReason {
    pub text: [c_char; 128],
}

impl From<&str> for NlReason {
    fn from(reason: &str) -> Self {
        let mut text = [0; 128];
        let (_, room) = text.split_last_mut().expect("the text has room");
        for (to, from) in room.iter_mut().zip(reason.bytes()) {
            *to = from as c_char;
        }
        Self { text }
    }
}

unsafe fn answer<T, E>(result: Result<T, E>, value: *mut T, error: *mut E) -> bool {
    match result {
        Ok(found) => unsafe { value.write(found) },
        Err(why) => {
            unsafe { error.write(why) };
            return false;
        }
    }
    true
}

unsafe fn answer_or_reason<T>(
    result: Result<T, String>,
    value: *mut T,
    reason: *mut NlReason,
) -> bool {
    match result {
        Ok(found) => unsafe { value.write(found) },
        Err(why) => {
            unsafe { reason.write(why.as_str().into()) };
            return false;
        }
    }
    true
}

unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data, length) }
    }
}

/// Works out a new surface as GX2CalcSurfaceSizeAndAlignment does.
///
/// # Safety
/// `shape` must be readable, `layout` and `error` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_layout(
    shape: *const NlSurfaceShape,
    layout: *mut NlSurfaceLayout,
    error: *mut NlLayoutError,
) -> bool {
    unsafe { answer(layout::new_surface(&*shape), layout, error) }
}

/// # Safety
/// `buffer` and `error` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_tv_scan_buffer(
    mode: u32,
    format: u32,
    buffers: u32,
    buffer: *mut NlScanBuffer,
    error: *mut NlScanError,
) -> bool {
    unsafe { answer(scan::tv(mode, format, buffers), buffer, error) }
}

/// # Safety
/// `buffer` and `error` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gamepad_scan_buffer(
    mode: u32,
    format: u32,
    buffers: u32,
    buffer: *mut NlScanBuffer,
    error: *mut NlScanError,
) -> bool {
    unsafe { answer(scan::gamepad(mode, format, buffers), buffer, error) }
}

/// Reads the 0x74 bytes of a surface structure.
///
/// # Safety
/// `structure` must have 0x74 readable bytes, `surface` and `reason` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_read(
    structure: *const u8,
    surface: *mut NlSurface,
    reason: *mut NlReason,
) -> bool {
    let structure = unsafe { &*structure.cast::<[u8; SURFACE_BYTES]>() };
    unsafe { answer_or_reason(NlSurface::from_guest(structure), surface, reason) }
}

/// Where the bytes of the mip levels start.
///
/// # Safety
/// `surface` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_mip_data(surface: *const NlSurface) -> u32 {
    let surface = unsafe { &*surface };
    let macro_tiled = surface.mip_data(true) != surface.mip_address
        && layout::levels(&surface.description)
            .is_ok_and(|(_, levels)| levels.get(1).is_some_and(|l| l.tile_mode == TILE_2D_THIN));
    surface.mip_data(macro_tiled)
}

/// # Safety
/// `surface` must be readable, `view` and `reason` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_slice(
    surface: *const NlSurface,
    level: u32,
    slice: u32,
    view: *mut NlSurfaceSlice,
    reason: *mut NlReason,
) -> bool {
    unsafe { answer_or_reason(copy::view(&*surface, level, slice), view, reason) }
}

/// Copies between two slices whose elements have the same size.
///
/// # Safety
/// `input` and `output` must have as many bytes as their slices say, and must
/// not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_copy(
    from: *const NlSurfaceSlice,
    input: *const u8,
    to: *const NlSurfaceSlice,
    output: *mut u8,
    reason: *mut NlReason,
) -> bool {
    let (from, to) = unsafe { (&*from, &*to) };
    let input = unsafe { bytes(input, from.size as usize) };
    let output = match to.size as usize {
        0 => &mut [],
        length => unsafe { std::slice::from_raw_parts_mut(output, length) },
    };
    let result = copy::copy(from, input, to, output);
    unsafe { answer_or_reason(result, &mut (), reason) }
}
