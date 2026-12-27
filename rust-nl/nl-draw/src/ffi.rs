//! What the C++ side calls. A display belongs to the thread that made it.

use crate::display::Display;
use crate::state::{NlDrawState, items};
use nl_guest::{NlConsole, NlText};
use nl_render::api::NlRenderConfig;

#[repr(C)]
pub struct NlDisplayConfig {
    /// UTF-8 path of the translated shaders.
    pub shader_pack: *const u8,
    pub shader_pack_length: usize,
    pub render: NlRenderConfig,
}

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

/// Null on failure, with the reason in `error`.
///
/// # Safety
/// `config` and everything it points to must be valid, and `error` writable
/// for `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_create(
    config: *const NlDisplayConfig,
    error: *mut u8,
    capacity: usize,
) -> *mut Display {
    let made = unsafe {
        let config = &*config;
        let path = items(config.shader_pack, config.shader_pack_length);
        match std::str::from_utf8(path) {
            Ok(path) => Display::new(path, &config.render),
            Err(_) => Err("cannot load the shader pack: its path is not UTF-8".into()),
        }
    };
    match made {
        Ok(display) => Box::into_raw(Box::new(display)),
        Err(message) => {
            unsafe { report(&message, error, capacity) };
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `display` must come from nl_display_create and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_destroy(display: *mut Display) {
    if !display.is_null() {
        drop(unsafe { Box::from_raw(display) });
    }
}

/// A shader address of zero means the game set none.
///
/// # Safety
/// `display` and `console` must be valid, and the pointers in `state` as its
/// fields say.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_draw(
    display: *mut Display,
    console: *const NlConsole,
    state: *const NlDrawState,
    vertex_shader: u32,
    pixel_shader: u32,
) {
    let shaders = (vertex_shader, pixel_shader);
    unsafe { (*display).draw(&*console, &*state, shaders) };
}

/// # Safety
/// `display` and `console` must be valid; `args` holds the five words of
/// GX2ClearColor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_clear_color(
    display: *mut Display,
    console: *const NlConsole,
    args: *const u32,
) {
    unsafe { (*display).clear_color(&*console, *args.cast()) };
}

/// # Safety
/// `display` and `console` must be valid; `args` holds the four words of
/// GX2ClearDepthStencilEx.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_clear_depth(
    display: *mut Display,
    console: *const NlConsole,
    args: *const u32,
) {
    unsafe { (*display).clear_depth(&*console, *args.cast()) };
}

/// # Safety
/// `display` and `console` must be valid; `args` holds the six words of
/// GX2CopySurface.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_copy_surface(
    display: *mut Display,
    console: *const NlConsole,
    args: *const u32,
) {
    unsafe { (*display).copy_surface(&*console, *args.cast()) };
}

/// Screen 0 is the TV, 1 the GamePad; the size is its scan buffer's.
///
/// # Safety
/// `display` and `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_scan_out(
    display: *mut Display,
    console: *const NlConsole,
    color_buffer: u32,
    screen: u32,
    width: u32,
    height: u32,
) {
    let size = (width, height);
    unsafe { (*display).scan_out(&*console, color_buffer, screen, size) };
}

/// # Safety
/// `display` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_swap(display: *mut Display) {
    unsafe { (*display).swap() };
}

/// Counts something the caller had to leave out.
///
/// # Safety
/// `display` must be valid and `reason` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_skip(display: *mut Display, reason: NlText) {
    let reason = unsafe { items(reason.bytes, reason.length) };
    unsafe { (*display).skip(&String::from_utf8_lossy(reason)) };
}

/// The sound frames to make for the time since the last call.
///
/// # Safety
/// `display` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_sound_frames_due(display: *mut Display) -> u32 {
    unsafe { (*display).sound.frames_due() }
}

/// Queues interleaved stereo taken at `rate` frames a second.
///
/// # Safety
/// `display` must be valid and `samples` readable for `count` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_play_audio(
    display: *mut Display,
    samples: *const i16,
    count: usize,
    rate: u32,
) {
    unsafe { (*display).renderer.audio.play(items(samples, count), rate) };
}

/// Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
/// console's own layout.
///
/// # Safety
/// `display` must be valid and `sample` writable for 0xAC bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_read_gamepad(display: *mut Display, sample: *mut u8) {
    let held = unsafe { (*display).renderer.input.host.sample() };
    unsafe { std::ptr::copy_nonoverlapping(held.0.as_ptr(), sample, held.0.len()) };
}

/// False once a window has been asked to close.
///
/// # Safety
/// `display` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_pump_events(display: *mut Display) -> bool {
    unsafe { (*display).renderer.pump_events() }
}

/// False while nothing has been shown on the screen.
///
/// # Safety
/// The pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_screen_size(
    display: *const Display,
    screen: u32,
    width: *mut u32,
    height: *mut u32,
) -> bool {
    let Some(size) = (unsafe { (*display).renderer.screen_size(screen as usize) }) else {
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
/// `display` must be valid and `out` writable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_read_screen(
    display: *mut Display,
    screen: u32,
    out: *mut u8,
    length: usize,
) -> bool {
    unsafe {
        let out = std::slice::from_raw_parts_mut(out, length);
        (*display)
            .renderer
            .read_screen(screen as usize, out)
            .is_ok()
    }
}

/// # Safety
/// `display` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_frame_count(display: *const Display) -> u64 {
    unsafe { (*display).frame_count() }
}

/// Frames, draws and what was skipped, one line each. The text lasts until
/// the next call.
///
/// # Safety
/// `display` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_display_summary(display: *mut Display) -> NlText {
    let display = unsafe { &mut *display };
    display.summary_text = display.summary();
    display.summary_text.as_str().into()
}
