//! The display of a title, taking over its GX2 events while it lives.

use std::rc::Rc;

use nl_gx2::{Shared, Subscriber};
use nl_render::api::{NlRenderConfig, NlSpirv};
use nl_shader::{ShaderStage, compile_renderer_shader};

use crate::display::Display;
use crate::helper_shaders::HelperShaders;
use crate::host::{Host, SoundSource};

pub struct DisplayOptions<'a> {
    /// The path of the translated shaders.
    pub shader_pack: &'a [u8],
    /// The folder of the title, whose metadata names the windows.
    pub title_root: &'a [u8],
    pub program_name: &'a [u8],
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
        empty_fragment: spirv(&empty),
    };
    let path = std::str::from_utf8(options.shader_pack)
        .map_err(|_| "cannot load the shader pack: its path is not UTF-8")?;
    // SAFETY: every pointer of the config is into a live slice or vector.
    unsafe { Display::new(path, &render) }
}

impl Bridge {
    /// `sound` is played only with windows.
    pub fn new(
        gx2: &Shared,
        options: &DisplayOptions,
        shaders: &HelperShaders,
        sound: Option<Box<dyn SoundSource>>,
    ) -> Result<Self, String> {
        let display = create_display(options, shaders)?;
        let sound = sound.filter(|_| options.windows);
        let host = Rc::new(Host::new(display, sound));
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
        self.host.play_sound().is_err() || self.host.display.borrow_mut().renderer.pump_events()
    }

    pub fn read_gamepad(&self, sample: &mut [u8]) {
        let held = self.host.display.borrow_mut().renderer.input.host.sample();
        sample.copy_from_slice(&held.0);
    }

    pub fn screen_size(&self, screen: usize) -> Option<(u32, u32)> {
        self.host.display.borrow().renderer.screen_size(screen)
    }

    pub fn read_screen(&self, screen: usize, out: &mut [u8]) -> bool {
        let mut display = self.host.display.borrow_mut();
        display.renderer.read_screen(screen, out).is_ok()
    }

    pub fn frame_count(&self) -> u64 {
        self.host.display.borrow().frame_count()
    }

    pub fn summary(&self) -> String {
        self.host.display.borrow().summary()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let mut gx2 = self.gx2.borrow_mut();
        gx2.events = None;
        gx2.gpu_surfaces = false;
    }
}
