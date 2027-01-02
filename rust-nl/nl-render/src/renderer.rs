//! The renderer's state and the textures it owns.

use crate::api::{NlRenderConfig, NlShader, NlSpirv};
use crate::arena::{ARENA_BYTES, Batch};
use crate::audio::Audio;
use crate::between::Between;
use crate::early::EarlyTextures;
use crate::gpu::{Gpu, TextureShape, View};
use crate::input::Input;
use crate::menu::{Menu, ToggleChord};
use crate::menu_assets::MenuAssetPaths;
use crate::pipelines::Pipelines;
use crate::screen::Screens;
use crate::sdl::{self, Handle};
use crate::targets::Targets;
use crate::textures::Cache;
use crate::title::window_title;
use crate::vertices::KeptVertices;
use nl_settings::Settings;
use std::path::Path;

/// Names a texture across the C boundary; zero is no texture.
pub type TextureId = u64;

#[derive(Clone, Copy)]
pub struct Texture {
    pub raw: Handle,
    pub format: i32,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub view: View,
    pub depth: bool,
}

#[derive(Default)]
pub struct Store {
    slots: Vec<Option<Texture>>,
    free: Vec<usize>,
}

impl Store {
    pub fn get(&self, id: TextureId) -> Option<Texture> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        self.slots.get(index).copied().flatten()
    }

    fn insert(&mut self, texture: Texture) -> TextureId {
        let index = self.free.pop().unwrap_or_else(|| {
            self.slots.push(None);
            self.slots.len() - 1
        });
        self.slots[index] = Some(texture);
        index as TextureId + 1
    }

    fn remove(&mut self, id: TextureId) -> Option<Texture> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        let texture = self.slots.get_mut(index)?.take();
        if texture.is_some() {
            self.free.push(index);
        }
        texture
    }
}

pub struct Renderer {
    pub gpu: Gpu,
    pub batch: Batch,
    pub kept_vertices: KeptVertices,
    /// None unless pictures are drawn between the game's frames.
    pub between: Option<Between>,
    pub store: Store,
    pub cache: Cache,
    pub early: EarlyTextures,
    pub targets: Targets,
    pub pipelines: Pipelines,
    pub screens: Screens,
    pub audio: Audio,
    pub input: Input,
    pub settings: Settings,
    pub(crate) title_root: std::path::PathBuf,
    pub(crate) menu_assets: MenuAssetPaths,
    pub(crate) menu: Option<Menu>,
    pub(crate) menu_chord: ToggleChord,
    pub frame: u64,
    pub has_d24: bool,
    /// The attachments of the open render pass.
    pub pass_key: Vec<Handle>,
    /// The registers each stage has in the open render pass.
    pub pushed: [Vec<u32>; 2],
}

/// # Safety
/// The words must be readable for the length given.
pub unsafe fn words<'a>(code: &NlSpirv) -> &'a [u32] {
    unsafe { slice(code.words, code.count) }
}

/// # Safety
/// A non-null pointer must be readable for `length` elements.
pub unsafe fn slice<'a, T>(data: *const T, length: usize) -> &'a [T] {
    if data.is_null() || length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data, length) }
    }
}

unsafe fn text(data: *const u8, length: usize) -> String {
    String::from_utf8_lossy(unsafe { slice(data, length) }).into_owned()
}

impl Renderer {
    /// # Safety
    /// Every pointer in `config` must be valid for its length.
    pub unsafe fn new(config: &NlRenderConfig) -> Result<Self, String> {
        let gpu = Gpu::new(config.debug)?;
        let title_root_str = unsafe { text(config.title_root, config.title_root_length) };
        let title = unsafe {
            window_title(
                &title_root_str,
                &text(config.program_name, config.program_name_length),
            )
        };
        let pipelines = unsafe {
            Pipelines::new(
                gpu,
                words(&config.swizzle_vertex),
                words(&config.swizzle_fragment),
                words(&config.block_fragment),
                words(&config.sharpen_fragment),
                words(&config.empty_fragment),
            )?
        };
        let has_d24 = gpu.supports(sdl::FORMAT_D24S8, sdl::USAGE_DEPTH_TARGET);
        let settings = load_settings();
        let screens = Screens::new(gpu, config.windows.then_some(title.as_str()))?;
        if config.windows {
            screens.apply_display(gpu, &settings.display);
        }
        let input = Input::default();
        let c = &settings.controls;
        let controls = nl_input::InputSettings {
            swap_a_b: c.swap_a_b,
            pointer_speed: c.pointer_speed,
            pointer_invert_y: c.pointer_invert_y,
            turn_to_point: c.turn_to_point,
            touchpad_pointer: c.touchpad_pointer,
            shake: c.shake,
            tilt_to_steer: c.tilt_to_steer,
            stick_deadzone_percent: c.stick_deadzone_percent,
            trigger_threshold_percent: c.trigger_threshold_percent,
        };
        let keyboard = c.keyboard_player.saturating_sub(1) as usize;
        input.host().apply_settings(
            controls,
            &settings.gamepad_bindings,
            &settings.remote_bindings,
            keyboard,
        );
        let mut renderer = Self {
            gpu,
            batch: Batch::new(gpu, ARENA_BYTES)?,
            kept_vertices: KeptVertices::new(gpu)?,
            between: None,
            store: Store::default(),
            cache: Cache::default(),
            early: EarlyTextures::new(),
            targets: Targets::default(),
            pipelines,
            screens,
            audio: Audio::silent(),
            input,
            settings,
            title_root: std::path::PathBuf::from(title_root_str),
            menu_assets: MenuAssetPaths::default(),
            menu: None,
            menu_chord: ToggleChord::default(),
            frame: 1,
            has_d24,
            pass_key: Vec::new(),
            pushed: Default::default(),
        };
        renderer.create_fallbacks()?;
        if config.windows {
            renderer.open_controls_and_sound();
            if renderer.settings.display.interpolation {
                renderer.between = Some(Between::new(gpu)?);
            }
        }
        Ok(renderer)
    }

    /// Makes the pipelines of former runs while the game starts. `find` gives
    /// a vertex shader or a pixel shader.
    ///
    /// # Safety
    /// The words of the shaders found must be readable.
    pub unsafe fn make_pipelines_ahead(
        &mut self,
        path: &Path,
        find: impl Fn(&[u8; 16], bool) -> Option<NlShader>,
    ) {
        unsafe { self.pipelines.make_ahead(self.gpu, path, find) };
    }

    /// A PC without a gamepad or a sound device still plays.
    fn open_controls_and_sound(&mut self) {
        unsafe { sdl::SDL_InitSubSystem(sdl::INIT_GAMEPAD) };
        self.audio = Audio::open_device(&self.settings.audio.output_device);
        self.audio.set_volume(self.settings.audio.master_volume);
    }

    pub fn set_menu_assets(&mut self, paths: MenuAssetPaths) {
        self.menu_assets = paths;
    }

    pub fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| m.open)
    }

    pub fn open_menu(&mut self) {
        self.input.host().release_all();
        self.menu_chord.reset();
        let current = self.settings.graphics.clone();
        let menu = self.menu.get_or_insert_with(|| {
            Menu::load(self.gpu, &self.title_root, &self.menu_assets, &current)
        });
        menu.open_with(&current);
        self.audio.set_muted(true);
    }

    pub(crate) fn save_settings(&self) {
        let _ = self.settings.save(&settings_path());
    }

    pub fn create_texture(&mut self, shape: &TextureShape) -> Result<TextureId, String> {
        let raw = self.gpu.texture(shape)?;
        Ok(self.store.insert(Texture {
            raw,
            format: shape.format,
            width: shape.width,
            height: shape.height,
            levels: shape.levels,
            view: shape.view,
            depth: shape.usage & sdl::USAGE_DEPTH_TARGET != 0,
        }))
    }

    pub fn release_texture(&mut self, id: TextureId) {
        if let Some(recording) = self.recorder() {
            recording.released.push(id);
        } else {
            self.free_texture(id);
        }
    }

    pub(crate) fn free_texture(&mut self, id: TextureId) {
        if let Some(texture) = self.store.remove(id) {
            unsafe { sdl::SDL_ReleaseGPUTexture(self.gpu.device, texture.raw) };
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.input.release();
        self.audio.release();
        self.batch.release();
        if let Some(between) = &mut self.between {
            between.release();
        }
        if let Some(menu) = &mut self.menu {
            menu.release(self.gpu);
        }
        self.kept_vertices.release(self.gpu);
        self.screens.release(self.gpu);
        self.pipelines.release(self.gpu);
        for texture in std::mem::take(&mut self.store).textures() {
            unsafe { sdl::SDL_ReleaseGPUTexture(self.gpu.device, texture.raw) };
        }
        unsafe { sdl::SDL_DestroyGPUDevice(self.gpu.device) };
    }
}

impl Store {
    fn textures(self) -> impl Iterator<Item = Texture> {
        self.slots.into_iter().flatten()
    }
}

fn settings_path() -> std::path::PathBuf {
    if let Some(path) = std::env::var_os("NL_SETTINGS_PATH") {
        return std::path::PathBuf::from(path);
    }
    std::path::PathBuf::from("settings.toml")
}

fn load_settings() -> Settings {
    Settings::load(&settings_path()).unwrap_or_default()
}
