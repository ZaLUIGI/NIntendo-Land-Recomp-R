//! The display of a title, taking over its GX2 events while it lives.

use std::rc::Rc;
use std::sync::{MutexGuard, PoisonError};

use nl_gx2::{Shared, Subscriber};
use nl_input::{Hold, Players, View};
use nl_render::api::{NlRenderConfig, NlSpirv};
use nl_shader::{ShaderStage, compile_renderer_shader};

use crate::display::Display;
use crate::helper_shaders::HelperShaders;
use crate::host::{Host, SoundSource};
use crate::worker::{SharedMemory, Worker};

pub struct DisplayOptions {
    /// The path of the translated shaders.
    pub shader_pack: Vec<u8>,
    /// The folder of the title, whose metadata names the windows.
    pub title_root: Vec<u8>,
    pub program_name: Vec<u8>,
    pub windows: bool,
    pub debug: bool,
}

pub struct Bridge {
    host: Rc<Host>,
    gx2: Shared,
}

fn create_display(options: &DisplayOptions, shaders: &HelperShaders) -> Result<Display, String> {
    let compile = |source: &[u8], stage| {
        compile_renderer_shader(source, stage).map_err(|message| {
            let message = String::from_utf8_lossy(&message);
            format!("cannot compile a renderer shader: {message}")
        })
    };
    let vertex = compile(shaders.swizzle_vertex, ShaderStage::Vertex)?;
    let fragment = compile(shaders.swizzle_fragment, ShaderStage::Fragment)?;
    let block = compile(shaders.block_fragment, ShaderStage::Fragment)?;
    let sharpen = compile(shaders.sharpen_fragment, ShaderStage::Fragment)?;
    let empty = compile(shaders.empty_fragment, ShaderStage::Fragment)?;
    let spirv = |words: &[u32]| NlSpirv {
        words: words.as_ptr(),
        count: words.len(),
    };
    let render = NlRenderConfig {
        title_root: options.title_root.as_ptr(),
        title_root_length: options.title_root.len(),
        program_name: options.program_name.as_ptr(),
        program_name_length: options.program_name.len(),
        windows: options.windows,
        debug: options.debug,
        swizzle_vertex: spirv(&vertex),
        swizzle_fragment: spirv(&fragment),
        block_fragment: spirv(&block),
        sharpen_fragment: spirv(&sharpen),
        empty_fragment: spirv(&empty),
    };
    let path = std::str::from_utf8(&options.shader_pack)
        .map_err(|_| "cannot load the shader pack: its path is not UTF-8")?;
    // SAFETY: every pointer of the config is into a live slice or vector.
    unsafe { Display::new(path, &render) }
}

impl Bridge {
    /// `sound` is played only with windows.
    pub fn new(
        gx2: &Shared,
        options: DisplayOptions,
        shaders: &'static HelperShaders,
        memory: SharedMemory,
        sound: Option<Box<dyn SoundSource>>,
    ) -> Result<Self, String> {
        let sound = sound.filter(|_| options.windows);
        let worker = Worker::start(move || create_display(&options, shaders), memory)?;
        let host = Rc::new(Host::new(worker, sound)?);
        let mut state = gx2.borrow_mut();
        state.events = Some(Subscriber::Listener(host.clone()));
        state.gpu_surfaces = true;
        drop(state);
        Ok(Self {
            host,
            gx2: gx2.clone(),
        })
    }

    /// Plays the sound that is due and takes the windows' events. False once a
    /// window was closed.
    pub fn pump_events(&self) -> bool {
        if self.host.menu_open() {
            return self.host.pump_events();
        }
        self.host.play_sound().is_err() || self.host.pump_events()
    }

    pub fn menu_open(&self) -> bool {
        self.host.menu_open()
    }

    pub fn set_menu_assets(&self, paths: nl_render::menu_assets::MenuAssetPaths) {
        self.host
            .worker
            .run(move |display, _| display.renderer.set_menu_assets(paths));
    }

    fn players(&self) -> MutexGuard<'_, Players> {
        let players = self.host.input.lock();
        players.unwrap_or_else(PoisonError::into_inner)
    }

    pub fn read_gamepad(&self, view: View, sample: &mut [u8]) {
        sample.copy_from_slice(&self.players().read_gamepad(view).0);
    }

    pub fn has_remote(&self, remote: usize) -> bool {
        self.players().has_remote(remote)
    }

    /// False if nobody holds this remote.
    pub fn read_remote(&self, remote: usize, hold: Hold, sample: &mut [u8]) -> bool {
        let held = self.players().read_remote(remote, hold);
        held.inspect(|held| sample.copy_from_slice(&held.0))
            .is_some()
    }

    pub fn set_gamepad_motor(&self, pattern: &[u8], bits: u8) {
        self.players()
            .set_gamepad_motor(pattern, bits, std::time::Instant::now());
    }

    pub fn stop_gamepad_motor(&self) {
        self.players().stop_gamepad_motor();
    }

    pub fn set_remote_motor(&self, remote: usize, on: bool) {
        self.players().set_remote_motor(remote, on);
    }

    pub fn screen_size(&self, screen: usize) -> Option<(u32, u32)> {
        let size = move |display: &mut Display| display.renderer.screen_size(screen);
        self.host.worker.ask(size).flatten()
    }

    pub fn read_screen(&self, screen: usize, out: &mut [u8]) -> bool {
        let mut pixels = vec![0; out.len()];
        let read = self.host.worker.ask(move |display| {
            let read = display.renderer.read_screen(screen, &mut pixels);
            read.is_ok().then_some(pixels)
        });
        match read.flatten() {
            Some(pixels) => {
                out.copy_from_slice(&pixels);
                true
            }
            None => false,
        }
    }

    pub fn frame_count(&self) -> u64 {
        self.host.frames.get()
    }

    pub fn summary(&self) -> String {
        let summary = self.host.worker.ask(|display| display.summary());
        summary.unwrap_or_default()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let mut gx2 = self.gx2.borrow_mut();
        gx2.events = None;
        gx2.gpu_surfaces = false;
    }
}
