//! What the C++ side calls. A bridge belongs to the thread that made it.

use nl_guest::NlText;
use nl_gx2::NlGx2;

use crate::bridge::{Bridge, DisplayOptions};
use crate::helper_shaders::HelperShaders;
use crate::host::{NlSoundSource, SoundSource};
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
    bridge: Bridge,
    /// Holds the text C++ reads the summary from.
    summary: String,
}

/// The display of a title, or why it could not be had.
pub struct NlBridge(Result<Running, String>);

/// # Safety
/// The text must be valid.
unsafe fn bytes<'a>(text: NlText) -> &'a [u8] {
    // SAFETY: the caller vouches for the text.
    unsafe { items(text.bytes, text.length) }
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
    // SAFETY: the caller vouches for both pointers and the config's texts.
    let (gx2, config, options, shaders) = unsafe {
        let config = &*config;
        let options = DisplayOptions {
            shader_pack: bytes(config.shader_pack),
            title_root: bytes(config.title_root),
            program_name: bytes(config.program_name),
            windows: config.windows,
            debug: config.debug,
        };
        let shaders = HelperShaders {
            swizzle_vertex: bytes(config.swizzle_vertex),
            swizzle_fragment: bytes(config.swizzle_fragment),
            block_fragment: bytes(config.block_fragment),
            empty_fragment: bytes(config.empty_fragment),
        };
        ((*gx2).shared(), config, options, shaders)
    };
    let sound: Box<dyn SoundSource> = Box::new(config.sound);
    let running = Bridge::new(gx2, &options, &shaders, Some(sound)).map(|bridge| Running {
        bridge,
        summary: String::new(),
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
    if !bridge.is_null() {
        // SAFETY: the caller hands back what `nl_bridge_create` boxed.
        drop(unsafe { Box::from_raw(bridge) });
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
    unsafe { running(bridge) }.bridge.pump_events()
}

/// Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
/// console's own layout.
///
/// # Safety
/// As for `nl_bridge_pump_events`; `sample` must be writable for 0xAC bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_read_gamepad(bridge: *mut NlBridge, sample: *mut u8) {
    // SAFETY: the caller vouches for the bridge and the sample's room.
    let (bridge, sample) = unsafe {
        let sample = std::slice::from_raw_parts_mut(sample, nl_input::SAMPLE_SIZE);
        (&running(bridge).bridge, sample)
    };
    bridge.read_gamepad(sample);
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
    let size = unsafe { running(bridge) }
        .bridge
        .screen_size(screen as usize);
    let Some(size) = size else {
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
    let (bridge, out) = unsafe {
        let out = std::slice::from_raw_parts_mut(out, length);
        (&running(bridge).bridge, out)
    };
    bridge.read_screen(screen as usize, out)
}

/// Frames shown so far.
///
/// # Safety
/// As for `nl_bridge_pump_events`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_bridge_frame_count(bridge: *mut NlBridge) -> u64 {
    // SAFETY: the caller vouches for the bridge.
    unsafe { running(bridge) }.bridge.frame_count()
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
    running.summary = running.bridge.summary();
    running.summary.as_str().into()
}
