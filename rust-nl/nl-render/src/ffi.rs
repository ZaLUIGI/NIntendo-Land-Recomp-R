//! The functions C++ calls. A renderer belongs to the thread that made it.

use crate::api::*;
use crate::renderer::{Renderer, slice};
use nl_surface::{NlReason, NlSurface};

/// Copies a message into the caller's buffer, cut to fit and ended by NUL.
unsafe fn report(message: &str, out: *mut u8, capacity: usize) {
    if out.is_null() || capacity == 0 {
        return;
    }
    let length = message.len().min(capacity - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(message.as_ptr(), out, length);
        out.add(length).write(0);
    }
}

unsafe fn outcome(result: Result<(), String>, error: *mut u8, capacity: usize) -> bool {
    match result {
        Ok(()) => true,
        Err(message) => {
            unsafe { report(&message, error, capacity) };
            false
        }
    }
}

/// Null on failure, with the reason in `error`.
///
/// # Safety
/// `config` and everything it points to must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_create(
    config: *const NlRenderConfig,
    error: *mut u8,
    capacity: usize,
) -> *mut Renderer {
    match unsafe { Renderer::new(&*config) } {
        Ok(renderer) => Box::into_raw(Box::new(renderer)),
        Err(message) => {
            unsafe { report(&message, error, capacity) };
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `renderer` must come from nl_render_create and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_destroy(renderer: *mut Renderer) {
    if !renderer.is_null() {
        drop(unsafe { Box::from_raw(renderer) });
    }
}

/// False once a window has been asked to close.
///
/// # Safety
/// `renderer` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_pump_events(renderer: *mut Renderer) -> bool {
    unsafe { (*renderer).pump_events() }
}

/// Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
/// console's own layout. A press shorter than a frame is in one sample.
///
/// # Safety
/// `renderer` must be valid and `sample` writable for 0xAC bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_read_gamepad(renderer: *mut Renderer, sample: *mut u8) {
    let held = unsafe { (*renderer).input.host.sample() };
    unsafe { std::ptr::copy_nonoverlapping(held.0.as_ptr(), sample, held.0.len()) };
}

/// Queues interleaved stereo taken at `rate` frames a second.
///
/// # Safety
/// `renderer` must be valid and `samples` readable for `count` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_play_audio(
    renderer: *mut Renderer,
    samples: *const i16,
    count: usize,
    rate: u32,
) {
    unsafe { (*renderer).audio.play(slice(samples, count), rate) };
}

/// # Safety
/// `renderer` and `key` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_find_texture(
    renderer: *mut Renderer,
    key: *const NlTextureKey,
) -> NlTextureAnswer {
    unsafe { (*renderer).find_texture(&*key) }
}

/// # Safety
/// The pointers must be readable for their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_check_texture(
    renderer: *mut Renderer,
    key: *const NlTextureKey,
    image: *const u8,
    image_length: usize,
    mips: *const u8,
    mips_length: usize,
) -> NlTextureAnswer {
    unsafe {
        (*renderer).check_texture(&*key, slice(image, image_length), slice(mips, mips_length))
    }
}

/// Zero when no texture could be made of the data.
///
/// # Safety
/// `data`, its levels and their bytes must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_upload_texture(
    renderer: *mut Renderer,
    key: *const NlTextureKey,
    data: *const NlTextureData,
) -> u64 {
    unsafe { (*renderer).upload_texture(&*key, &*data) }
}

/// Makes the texture of a surface from the bytes at its pointers. Zero when
/// that was not possible; `reason` is empty unless the surface is at fault.
///
/// # Safety
/// The pointers must be readable for their lengths and `reason` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_decode_texture(
    renderer: *mut Renderer,
    key: *const NlTextureKey,
    surface: *const NlSurface,
    image: *const u8,
    image_length: usize,
    mips: *const u8,
    mips_length: usize,
    reason: *mut NlReason,
) -> u64 {
    unsafe {
        let (image, mips) = (slice(image, image_length), slice(mips, mips_length));
        let (handle, result) = (*renderer).decode_texture(&*key, &*surface, image, mips);
        reason.write(result.err().unwrap_or_default().as_str().into());
        handle
    }
}

/// # Safety
/// `draw` and everything it points to must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_draw(
    renderer: *mut Renderer,
    draw: *const NlDraw,
    error: *mut u8,
    capacity: usize,
) -> bool {
    unsafe { outcome((*renderer).draw(&*draw), error, capacity) }
}

/// # Safety
/// The pointers must be valid; `color` holds four floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_clear_color(
    renderer: *mut Renderer,
    image: *const NlImage,
    color: *const f32,
    error: *mut u8,
    capacity: usize,
) -> bool {
    unsafe {
        let color = [*color, *color.add(1), *color.add(2), *color.add(3)];
        outcome((*renderer).clear_color(&*image, color), error, capacity)
    }
}

/// # Safety
/// The pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_clear_depth(
    renderer: *mut Renderer,
    image: *const NlImage,
    depth: f32,
    stencil: u8,
    clear_depth: bool,
    clear_stencil: bool,
    error: *mut u8,
    capacity: usize,
) -> bool {
    let flags = (clear_depth, clear_stencil);
    unsafe {
        let result = (*renderer).clear_depth(&*image, depth, stencil, flags);
        outcome(result, error, capacity)
    }
}

/// # Safety
/// The pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_copy_surface(
    renderer: *mut Renderer,
    source: *const NlImage,
    destination: *const NlImage,
    error: *mut u8,
    capacity: usize,
) -> bool {
    unsafe {
        let result = (*renderer).copy_surface(&*source, &*destination);
        outcome(result, error, capacity)
    }
}

/// Screen 0 is the TV, 1 the GamePad; the size is its scan buffer's.
///
/// # Safety
/// `renderer` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_scan_out(
    renderer: *mut Renderer,
    screen: u32,
    texture: u64,
    width: u32,
    height: u32,
    error: *mut u8,
    capacity: usize,
) -> bool {
    unsafe {
        let result = (*renderer).scan_out(screen as usize, texture, width, height);
        outcome(result, error, capacity)
    }
}

/// Presents both screens and ends the frame.
///
/// # Safety
/// `renderer` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_swap(renderer: *mut Renderer) {
    unsafe { (*renderer).swap() };
}

/// Runs everything recorded and waits for it.
///
/// # Safety
/// `renderer` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_finish(renderer: *mut Renderer) {
    unsafe { (*renderer).batch.submit(true) };
}

/// # Safety
/// The pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_screen_size(
    renderer: *mut Renderer,
    screen: u32,
    width: *mut u32,
    height: *mut u32,
) -> bool {
    let Some(size) = (unsafe { (*renderer).screen_size(screen as usize) }) else {
        return false;
    };
    unsafe {
        *width = size.0;
        *height = size.1;
    }
    true
}

/// RGBA rows from the top; `length` is at least width * height * 4.
///
/// # Safety
/// `out` must be writable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_read_screen(
    renderer: *mut Renderer,
    screen: u32,
    out: *mut u8,
    length: usize,
    error: *mut u8,
    capacity: usize,
) -> bool {
    unsafe {
        let out = std::slice::from_raw_parts_mut(out, length);
        let result = (*renderer).read_screen(screen as usize, out);
        outcome(result, error, capacity)
    }
}

/// The hand-written SDL layouts, for a test to compare with SDL's headers.
/// Returns how many values there are and writes those that fit.
///
/// # Safety
/// `out` must be writable for `capacity` words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_render_sdl_layout(out: *mut u32, capacity: usize) -> usize {
    let table = crate::layout::table();
    let count = table.len().min(capacity);
    if count != 0 {
        unsafe { std::ptr::copy_nonoverlapping(table.as_ptr(), out, count) };
    }
    table.len()
}
