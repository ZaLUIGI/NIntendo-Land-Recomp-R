//! What the C++ side calls. A bridge belongs to the thread that made it.

use std::rc::Rc;

use nl_guest::NlText;
use nl_gx2::{NlGx2, Shared, Subscriber};
use nl_render::api::{NlRenderConfig, NlSpirv};
use nl_shader::{ShaderStage, compile_renderer_shader};

use crate::display::Display;
use crate::host::{Host, NlSoundSource};
use crate::state::items;

#[repr(C)]
pub struct NlBridgeConfig {
    /// UTF-8 path of the translated shaders.
    pub shader_pack: NlText,
    /// UTF-8 folder of the title, whose metadata names the windows.
    pub title_root: NlText,
    pub program_name: NlText,
    pub windows: bool,
    pub debug: bool,
    /// The GLSL of the renderer's own shaders.
    pub swizzle_vertex: NlText,
    pub swizzle_fragment: NlText,
    pub block_fragment: NlText,
    pub empty_fragment: NlText,
    /// Used only with windows.
    pub sound: NlSoundSource,
}

struct Running {
    host: Rc<Host>,
    gx2: Shared,
    /// Holds the text C++ reads the summary from.
    summary: String,
}

/// The display of a title, or why it could not be had.
pub struct NlBridge(Result<Running, String>);

/// # Safety
/// `text` must be readable for its length.
unsafe fn bytes<'a>(text: NlText) -> &'a [u8] {
    // SAFETY: the caller vouches for the text.
    unsafe { items(text.bytes, text.length) }
}

/// # Safety
/// The texts of `config` must be readable for their lengths.
unsafe fn create_display(config: &NlBridgeConfig) -> Result<Display, String> {
    let compile = |source: NlText, stage| {
        // SAFETY: the caller vouches for the texts.
        compile_renderer_shader(unsafe { bytes(source) }, stage).map_err(|message| {
            let message = String::from_utf8_lossy(&message);
            format!("cannot compile a renderer shader: {message}")
        })
    };
    let vertex = compile(config.swizzle_vertex, ShaderStage::Vertex)?;
    let fragment = compile(config.swizzle_fragment, ShaderStage::Fragment)?;
    let block = compile(config.block_fragment, ShaderStage::Fragment)?;
    let empty = compile(config.empty_fragment, ShaderStage::Fragment)?;
    let spirv = |words: &[u32]| NlSpirv {
        words: words.as_ptr(),
        count: words.len(),
    };
    let render = NlRenderConfig {
        title_root: config.title_root.bytes,
        title_root_length: config.title_root.length,
        program_name: config.program_name.bytes,
        program_name_length: config.program_name.length,
        windows: config.windows,
        debug: config.debug,
        swizzle_vertex: spirv(&vertex),
        swizzle_fragment: spirv(&fragment),
        block_fragment: spirv(&block),
        empty_fragment: spirv(&empty),
    };
    // SAFETY: the caller vouches for the texts.
    let path = std::str::from_utf8(unsafe { bytes(config.shader_pack) })
        .map_err(|_| "cannot load the shader pack: its path is not UTF-8")?;
    // SAFETY: the pointers lead to the texts and the shaders above.
    unsafe { Display::new(path, &render) }
}

/// Makes the display and has it told of the events of `gx2`, in place of
/// whoever was. Check `nl_bridge_failure` before anything else.
///
/// # Safety
/// `gx2` must come from `nl_gx2_new`, and `config` and what it points to be
/// valid. The sound functions must be callable until the bridge is destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_create(
    gx2: *const NlGx2,
    config: *const NlBridgeConfig,
) -> *mut NlBridge {
    // SAFETY: the caller vouches for both pointers.
    let (gx2, config) = unsafe { ((*gx2).shared().clone(), &*config) };
    // SAFETY: the caller vouches for the texts.
    let running = unsafe { create_display(config) }.map(|display| {
        let sound = config.windows.then_some(config.sound);
        // SAFETY: the caller vouches for the sound functions.
        let host = Rc::new(unsafe { Host::new(display, sound) });
        let mut state = gx2.borrow_mut();
        state.events = Some(Subscriber::Listener(host.clone()));
        state.gpu_surfaces = true;
        drop(state);
        Running {
            host,
            gx2,
            summary: String::new(),
        }
    });
    Box::into_raw(Box::new(NlBridge(running)))
}

/// Empty text if the bridge was made.
///
/// # Safety
/// `bridge` must come from `nl_bridge_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_failure(bridge: *const NlBridge) -> NlText {
    // SAFETY: the caller vouches for the pointer.
    match unsafe { &(*bridge).0 } {
        Ok(_) => "".into(),
        Err(why) => why.as_str().into(),
    }
}

/// Whoever is told of the events then, nobody is afterwards.
///
/// # Safety
/// `bridge` must come from `nl_bridge_create` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_destroy(bridge: *mut NlBridge) {
    if bridge.is_null() {
        return;
    }
    // SAFETY: the caller hands back what was boxed.
    let bridge = unsafe { Box::from_raw(bridge) };
    if let Ok(running) = &bridge.0 {
        let mut gx2 = running.gx2.borrow_mut();
        gx2.events = None;
        gx2.gpu_surfaces = false;
    }
}

/// # Safety
/// `bridge` must come from `nl_bridge_create` and have no failure.
unsafe fn running<'a>(bridge: *mut NlBridge) -> &'a mut Running {
    // SAFETY: the caller vouches for the pointer.
    match unsafe { &mut (*bridge).0 } {
        Ok(running) => running,
        Err(why) => panic!("used a display that was not made: {why}"),
    }
}

/// Plays the sound that is due and handles the windows. False once a window
/// has been asked to close. After a failed sound frame the windows are left
/// for the next call.
///
/// # Safety
/// `bridge` must come from `nl_bridge_create` and have no failure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_pump_events(bridge: *mut NlBridge) -> bool {
    // SAFETY: the caller vouches for the bridge.
    let host = &unsafe { running(bridge) }.host;
    host.play_sound().is_err() || host.display.borrow_mut().renderer.pump_events()
}

/// Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
/// console's own layout.
///
/// # Safety
/// As for `nl_bridge_pump_events`; `sample` must be writable for 0xAC bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_read_gamepad(bridge: *mut NlBridge, sample: *mut u8) {
    // SAFETY: the caller vouches for the bridge.
    let host = &unsafe { running(bridge) }.host;
    let held = host.display.borrow_mut().renderer.input.host.sample();
    // SAFETY: the caller vouches for the room.
    unsafe { std::ptr::copy_nonoverlapping(held.0.as_ptr(), sample, held.0.len()) };
}

/// Screen 0 is the TV, 1 the GamePad. False while nothing has been shown there.
///
/// # Safety
/// As for `nl_bridge_pump_events`; `width` and `height` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_screen_size(
    bridge: *mut NlBridge,
    screen: u32,
    width: *mut u32,
    height: *mut u32,
) -> bool {
    // SAFETY: the caller vouches for the bridge.
    let host = &unsafe { running(bridge) }.host;
    let Some(size) = host.display.borrow().renderer.screen_size(screen as usize) else {
        return false;
    };
    // SAFETY: the caller vouches for both outputs.
    unsafe {
        *width = size.0;
        *height = size.1;
    }
    true
}

/// RGBA rows from the top; `length` is at least width * height * 4.
///
/// # Safety
/// As for `nl_bridge_pump_events`; `out` must be writable for `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_read_screen(
    bridge: *mut NlBridge,
    screen: u32,
    out: *mut u8,
    length: usize,
) -> bool {
    // SAFETY: the caller vouches for the bridge and the room.
    let (host, out) = unsafe {
        let out = std::slice::from_raw_parts_mut(out, length);
        (&running(bridge).host, out)
    };
    let mut display = host.display.borrow_mut();
    display.renderer.read_screen(screen as usize, out).is_ok()
}

/// Frames shown so far.
///
/// # Safety
/// As for `nl_bridge_pump_events`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_frame_count(bridge: *mut NlBridge) -> u64 {
    // SAFETY: the caller vouches for the bridge.
    unsafe { running(bridge) }
        .host
        .display
        .borrow()
        .frame_count()
}

/// Frames, draws and what was skipped, one line each. The text lasts until
/// the next call.
///
/// # Safety
/// As for `nl_bridge_pump_events`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_summary(bridge: *mut NlBridge) -> NlText {
    // SAFETY: the caller vouches for the bridge.
    let running = unsafe { running(bridge) };
    running.summary = running.host.display.borrow().summary();
    running.summary.as_str().into()
}
