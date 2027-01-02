//! The title's windows, and what they give back: the TV's sound and the
//! GamePad's readings.

use std::ffi::c_void;
use std::path::Path;

use nl_draw::{Bridge, DisplayOptions, HELPER_SHADERS, MenuAssetPaths, SoundSource};
use nl_guest::{Fault, Library, Memory, NlAccess};
use nl_machine::MemoryState;
use nl_sound::{NL_SOUND_FRAME_SAMPLES, SOUND_RATE};
use nl_system::{NlControllers, NlMiiSource, system_libraries};

use crate::calls::access_of;
use crate::fault::Failure;
use crate::title::{Core, Title};

const GAMEPAD_SAMPLE_SIZE: usize = 0xAC;
const REMOTE_SAMPLE_SIZE: usize = 0xF0;
const BYTES_PER_PIXEL: usize = 4;

#[cfg(feature = "core-hooks")]
const ACCOUNT_MII: NlMiiSource = Some(nl_core::nl_account_mii);
#[cfg(not(feature = "core-hooks"))]
const ACCOUNT_MII: NlMiiSource = None;

/// Fills in what the windows' GamePad holds. Without windows there is none.
unsafe extern "C" fn read_gamepad(core: *mut c_void, sample: *mut u8) -> bool {
    // SAFETY: the libraries hand back the title they belong to, and room for a
    // sample.
    let (core, sample) = unsafe {
        let sample = std::slice::from_raw_parts_mut(sample, GAMEPAD_SAMPLE_SIZE);
        (&*core.cast::<Core>(), sample)
    };
    match core.display.borrow().as_ref() {
        Some(display) => {
            display.read_gamepad(core.wanted_view(), sample);
            true
        }
        None => false,
    }
}

/// What `ask` finds out from the open display, or false without one.
///
/// # Safety
/// `core` must be the title that the libraries belong to.
unsafe fn ask_display(core: *mut c_void, ask: impl FnOnce(&Bridge) -> bool) -> bool {
    // SAFETY: the caller vouches for the title.
    let core = unsafe { &*core.cast::<Core>() };
    core.display.borrow().as_ref().is_some_and(ask)
}

unsafe extern "C" fn has_remote(core: *mut c_void, remote: u32) -> bool {
    // SAFETY: the libraries hand back the title they belong to.
    unsafe { ask_display(core, |display| display.has_remote(remote as usize)) }
}

unsafe extern "C" fn read_remote(core: *mut c_void, remote: u32, sample: *mut u8) -> bool {
    // SAFETY: the libraries hand back the title they belong to, and room for a
    // sample.
    unsafe {
        let sample = std::slice::from_raw_parts_mut(sample, REMOTE_SAMPLE_SIZE);
        let hold = (*core.cast::<Core>()).wanted_hold();
        ask_display(core, |display| {
            display.read_remote(remote as usize, hold, sample)
        })
    }
}

unsafe extern "C" fn set_gamepad_motor(core: *mut c_void, pattern: *const u8, bits: u8) {
    // SAFETY: the libraries hand back the title they belong to.
    let core = unsafe { &*core.cast::<Core>() };
    let borrowed = core.display.borrow();
    let Some(display) = borrowed.as_ref() else {
        return;
    };
    if bits == 0 || pattern.is_null() {
        display.stop_gamepad_motor();
    } else {
        let len = usize::from(bits).div_ceil(8);
        let bytes = unsafe { std::slice::from_raw_parts(pattern, len) };
        display.set_gamepad_motor(bytes, bits);
    }
}

unsafe extern "C" fn set_remote_motor(core: *mut c_void, remote: u32, on: bool) {
    // SAFETY: the libraries hand back the title they belong to.
    let core = unsafe { &*core.cast::<Core>() };
    if let Some(display) = core.display.borrow().as_ref() {
        display.set_remote_motor(remote as usize, on);
    }
}

/// The game's memory for the display's thread. The game may write to it
/// meanwhile, as it may while the console's graphics chip reads.
struct DisplayMemory(*const MemoryState);

// SAFETY: the memory's mappings are complete before the display opens, and the
// title drops the display, which ends its thread, before the memory.
unsafe impl Send for DisplayMemory {}

impl DisplayMemory {
    fn state(&self) -> &MemoryState {
        // SAFETY: as above.
        unsafe { &*self.0 }
    }
}

impl Memory for DisplayMemory {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        let read = self.state().read_bytes(address, bytes, 0);
        read.map_err(|_| Fault)
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        let written = self.state().write_bytes(address, bytes, 0);
        written.map_err(|_| Fault)
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let checked = self
            .state()
            .validate_range(address, length, 0, access_of(access));
        checked.map_err(|_| Fault)
    }

    fn refuse(&mut self, _: &str, _: u32, _: NlAccess) -> Fault {
        Fault
    }

    fn slice(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.state().read_slice(address, length, 0)
    }
}

/// The sound frames of the title the display belongs to.
struct TitleSound(*const Core);

impl TitleSound {
    fn core(&self) -> &Core {
        // SAFETY: the display is part of the title and is dropped first.
        unsafe { &*self.0 }
    }
}

impl SoundSource for TitleSound {
    fn queue_frame(&self) -> Result<(), String> {
        let core = self.core();
        // SAFETY: the call gets no context.
        let mixed = unsafe {
            core.with_console(std::ptr::null_mut(), 0, |mut caller| {
                core.sound.start_frame(&mut caller)
            })
        };
        mixed.map(|_| ()).map_err(|failure| {
            *core.sound_failure.borrow_mut() = Some(failure.clone());
            failure.message()
        })
    }

    fn take_frame(&self, samples: &mut [i16]) -> bool {
        let Some(frame) = self.core().sound.take_frame() else {
            return false;
        };
        samples.copy_from_slice(&frame);
        true
    }

    fn frame_samples(&self) -> usize {
        NL_SOUND_FRAME_SAMPLES
    }

    fn rate(&self) -> u32 {
        SOUND_RATE
    }
}

impl Title {
    pub(crate) fn system_libraries(&self) -> Vec<Box<dyn Library>> {
        let controllers = NlControllers {
            context: self.core_pointer().cast_mut().cast(),
            read_gamepad,
            has_remote,
            read_remote,
            set_gamepad_motor,
            set_remote_motor,
        };
        // SAFETY: the functions may be called as long as the title lives,
        // which holds the libraries.
        unsafe { system_libraries(ACCOUNT_MII, controllers) }
    }

    /// Opens the title's windows. They take over its graphics events, its
    /// GamePad and the TV's sound.
    pub fn open_display(
        &self,
        shader_pack: &Path,
        title_root: &Path,
        program_name: &[u8],
    ) -> Result<(), Failure> {
        let options = DisplayOptions {
            shader_pack: shader_pack.as_os_str().as_encoded_bytes().to_owned(),
            title_root: title_root.as_os_str().as_encoded_bytes().to_owned(),
            program_name: program_name.to_owned(),
            windows: true,
            debug: false,
        };
        let sound = Box::new(TitleSound(self.core_pointer()));
        let core = self.core();
        let memory = Box::new(DisplayMemory(core.memory()));
        let display = Bridge::new(&core.gx2, options, &HELPER_SHADERS, memory, Some(sound))
            .map_err(Failure::Error)?;
        if let Some(paths) = load_menu_assets(title_root, program_name) {
            display.set_menu_assets(paths);
        }
        *core.display.borrow_mut() = Some(display);
        Ok(())
    }

    /// Plays the sound that is due and takes the windows' events. False once a
    /// window was closed.
    pub fn pump_events(&self) -> Result<bool, Failure> {
        let core = self.core();
        *core.sound_failure.borrow_mut() = None;
        let display = core.display.borrow();
        let open = display.as_ref().is_none_or(Bridge::pump_events);
        match core.sound_failure.borrow_mut().take() {
            Some(failure) => Err(failure),
            None => Ok(open),
        }
    }

    /// The picture a screen shows as RGBA rows, with its width and height.
    pub fn read_screen(&self, screen: usize) -> Option<(u32, u32, Vec<u8>)> {
        let display = self.core().display.borrow();
        let display = display.as_ref()?;
        let (width, height) = display.screen_size(screen)?;
        let mut pixels = vec![0; width as usize * height as usize * BYTES_PER_PIXEL];
        display
            .read_screen(screen, &mut pixels)
            .then_some((width, height, pixels))
    }

    pub fn frame_count(&self) -> u64 {
        let display = self.core().display.borrow();
        display.as_ref().map_or(0, Bridge::frame_count)
    }

    pub fn menu_open(&self) -> bool {
        let display = self.core().display.borrow();
        display.as_ref().is_some_and(Bridge::menu_open)
    }

    /// What the display drew and had to leave out.
    pub fn summary(&self) -> String {
        let display = self.core().display.borrow();
        display.as_ref().map_or_else(String::new, Bridge::summary)
    }
}

fn load_menu_assets(title_root: &Path, program_name: &[u8]) -> Option<MenuAssetPaths> {
    let stem = std::str::from_utf8(program_name).ok()?.to_ascii_lowercase();
    let mut dirs = vec![
        std::path::PathBuf::from("configs"),
        std::path::PathBuf::from("nWiiURecomp").join("configs"),
    ];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.join("configs"));
    }
    let meta = std::fs::read_to_string(title_root.join("meta").join("meta.xml")).ok();
    for dir in dirs {
        let exact = dir.join(format!("{stem}.toml"));
        if let Ok(cfg) = nl_analyzer::load_game_config(&exact)
            && !cfg.menu_assets.is_empty()
        {
            return Some(MenuAssetPaths::from_map(&cfg.menu_assets));
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Ok(cfg) = nl_analyzer::load_game_config(&path) else {
                continue;
            };
            if cfg.menu_assets.is_empty() {
                continue;
            }
            let code = std::str::from_utf8(&cfg.target.product_code).unwrap_or("");
            if !code.is_empty() && meta.as_deref().is_some_and(|m| m.contains(code)) {
                return Some(MenuAssetPaths::from_map(&cfg.menu_assets));
            }
        }
    }
    None
}
