//! The TV and GamePad pictures: scan-out into them, presenting them in their
//! windows and reading them back.

use crate::gpu::{Gpu, TextureShape, View, last_error};
use crate::input::{Event, PictureWindow};
use crate::renderer::{Renderer, TextureId};
use crate::sdl::{self, Handle};
use crate::state::is_srgb;
use crate::targets::ViewKey;
use nl_settings::{
    BackgroundMode, DisplaySettings, FpsCounter, GamepadLayout, VsyncMode, WindowMode,
};
use std::ffi::CString;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const TV_SIZE: (i32, i32) = (1280, 720);
const GAMEPAD_SIZE: (i32, i32) = (854, 480);
const SDL_WINDOW_HIDDEN: u64 = 0x8;

fn hide_window() -> bool {
    matches!(
        std::env::var("NL_HIDE_WINDOW").as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE")
    )
}

#[derive(Clone, Copy)]
struct Screen {
    window: Handle,
    picture: TextureId,
}

pub struct Screens {
    screens: [Screen; 2],
    hidden: bool,
    focused_windows: u32,
    base_title: String,
    fps_started: Instant,
    fps_frames: u32,
    next_frame_at: Option<Instant>,
}

fn open_window(
    gpu: Gpu,
    title: &str,
    (width, height): (i32, i32),
    hidden: bool,
) -> Result<Handle, String> {
    let title = CString::new(title.replace('\0', "")).map_err(|error| error.to_string())?;
    let flags = if hidden { SDL_WINDOW_HIDDEN } else { 0 };
    unsafe {
        let window = sdl::SDL_CreateWindow(title.as_ptr(), width, height, flags);
        if window.is_null() || !sdl::SDL_ClaimWindowForGPUDevice(gpu.device, window) {
            return Err(last_error());
        }
        Ok(window)
    }
}

impl Screens {
    /// No title means no windows.
    pub fn new(gpu: Gpu, title: Option<&str>) -> Result<Self, String> {
        let hidden = hide_window();
        let mut screens = [Screen {
            window: null_mut(),
            picture: 0,
        }; 2];
        if let Some(title) = title {
            screens[0].window = open_window(gpu, title, TV_SIZE, hidden)?;
            screens[1].window =
                open_window(gpu, &format!("{title} - GamePad"), GAMEPAD_SIZE, hidden)?;
        }
        Ok(Self {
            screens,
            hidden,
            focused_windows: 0b11,
            base_title: title.unwrap_or_default().to_owned(),
            fps_started: Instant::now(),
            fps_frames: 0,
            next_frame_at: None,
        })
    }

    pub(crate) fn pictures(&self) -> [TextureId; 2] {
        self.screens.map(|screen| screen.picture)
    }

    pub(crate) fn set_pictures(&mut self, pictures: [TextureId; 2]) {
        for (screen, picture) in self.screens.iter_mut().zip(pictures) {
            screen.picture = picture;
        }
    }

    /// How often the screen that the TV's window is on shows a picture.
    pub(crate) fn refresh_rate(&self) -> f32 {
        const COMMON_RATE: f32 = 60.0;
        // SAFETY: SDL gives null for a window or a display it does not know.
        let mode = unsafe {
            let display = sdl::SDL_GetDisplayForWindow(self.screens[0].window);
            sdl::SDL_GetCurrentDisplayMode(display).as_ref()
        };
        mode.map(|mode| mode.refresh_rate)
            .filter(|rate| *rate > 1.0)
            .unwrap_or(COMMON_RATE)
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn set_title(&self, title: &str) {
        if self.hidden || self.screens[0].window.is_null() {
            return;
        }
        if let Ok(cstr) = CString::new(title.replace('\0', "")) {
            unsafe {
                sdl::SDL_SetWindowTitle(self.screens[0].window, cstr.as_ptr());
            }
        }
    }

    pub fn apply_display(&self, gpu: Gpu, display: &DisplaySettings) {
        if self.hidden {
            return;
        }
        let tv = self.screens[0].window;
        if tv.is_null() {
            return;
        }
        let fullscreen = matches!(
            display.window_mode,
            WindowMode::Borderless | WindowMode::Fullscreen
        );
        unsafe {
            sdl::SDL_SetWindowFullscreen(tv, fullscreen);
        }
        let desired_mode = match display.vsync {
            VsyncMode::Off => {
                if unsafe {
                    sdl::SDL_WindowSupportsGPUPresentMode(gpu.device, tv, sdl::PRESENT_IMMEDIATE)
                } {
                    sdl::PRESENT_IMMEDIATE
                } else if unsafe {
                    sdl::SDL_WindowSupportsGPUPresentMode(gpu.device, tv, sdl::PRESENT_MAILBOX)
                } {
                    sdl::PRESENT_MAILBOX
                } else {
                    sdl::PRESENT_VSYNC
                }
            }
            VsyncMode::On | VsyncMode::Half => sdl::PRESENT_VSYNC,
        };
        unsafe {
            sdl::SDL_SetGPUSwapchainParameters(gpu.device, tv, sdl::SWAPCHAIN_SDR, desired_mode);
        }
        self.apply_layout(display.gamepad_layout);
    }

    pub fn apply_layout(&self, layout: GamepadLayout) {
        if self.hidden {
            return;
        }
        let pad = self.screens[1].window;
        if pad.is_null() {
            return;
        }
        unsafe {
            if layout == GamepadLayout::Corner {
                sdl::SDL_HideWindow(pad);
            } else {
                sdl::SDL_ShowWindow(pad);
            }
        }
    }

    pub fn release(&mut self, gpu: Gpu) {
        for screen in &self.screens {
            if !screen.window.is_null() {
                unsafe {
                    sdl::SDL_ReleaseWindowFromGPUDevice(gpu.device, screen.window);
                    sdl::SDL_DestroyWindow(screen.window);
                }
            }
        }
    }
}

/// The largest rectangle of the picture's shape inside the window.
pub(crate) fn letterbox(picture: (u32, u32), window: (u32, u32)) -> (u32, u32, u32, u32) {
    let (pw, ph) = (u64::from(picture.0.max(1)), u64::from(picture.1.max(1)));
    let (ww, wh) = (u64::from(window.0), u64::from(window.1));
    let (w, h) = if ww * ph > wh * pw {
        (wh * pw / ph, wh)
    } else {
        (ww, ww * ph / pw)
    };
    (
        ((ww - w) / 2) as u32,
        ((wh - h) / 2) as u32,
        w as u32,
        h as u32,
    )
}

/// Bottom-right inset rectangle for the GamePad screen inside the TV window.
pub(crate) fn pip_rect(picture: (u32, u32), window: (u32, u32)) -> (u32, u32, u32, u32) {
    let (pw, ph) = (u64::from(picture.0.max(1)), u64::from(picture.1.max(1)));
    let (ww, wh) = (u64::from(window.0.max(1)), u64::from(window.1.max(1)));
    let mut w = (ww * 28 / 100).max(1);
    let mut h = (w * ph / pw).max(1);
    let max_h = (wh * 40 / 100).max(1);
    if h > max_h {
        h = max_h;
        w = (h * pw / ph).max(1);
    }
    w = w.min(ww);
    h = h.min(wh);
    let margin = 16u64;
    let mx = margin.min(ww - w);
    let my = margin.min(wh - h);
    (
        (ww - w - mx) as u32,
        (wh - h - my) as u32,
        w as u32,
        h as u32,
    )
}

impl Renderer {
    /// False once a window has been asked to close.
    pub fn pump_events(&mut self) -> bool {
        let pad_screen = self.screens.screens[1];
        let tv_id = if self.screens.screens[0].window.is_null() {
            0
        } else {
            unsafe { sdl::SDL_GetWindowID(self.screens.screens[0].window) }
        };
        let pad_id = if pad_screen.window.is_null() {
            0
        } else {
            unsafe { sdl::SDL_GetWindowID(pad_screen.window) }
        };
        let size_of_picture = |screen: usize, usual: (i32, i32)| {
            let picture = self.store.get(self.screens.screens[screen].picture);
            picture.map_or((usual.0 as u32, usual.1 as u32), |p| (p.width, p.height))
        };
        let sizes = [
            size_of_picture(0, TV_SIZE),
            size_of_picture(1, GAMEPAD_SIZE),
        ];
        let windows = [0, 1].map(|screen: usize| self.screens.screens[screen].window);
        let shown_in = |layout: GamepadLayout| {
            let [tv, pad] = match layout {
                GamepadLayout::Window => windows,
                GamepadLayout::Swap => [windows[1], windows[0]],
                GamepadLayout::Corner => [windows[0]; 2],
            };
            let corner = layout == GamepadLayout::Corner;
            let shown = |window, picture, corner| PictureWindow {
                window,
                picture,
                corner,
            };
            [shown(tv, sizes[0], false), shown(pad, sizes[1], corner)]
        };
        let mut event: Event = unsafe { std::mem::zeroed() };
        let mut open = true;
        loop {
            while unsafe { sdl::SDL_PollEvent((&raw mut event).cast()) } {
                let head: sdl::EventHead = event.read();
                let bit = if head.id == tv_id && tv_id != 0 {
                    0b01
                } else if head.id == pad_id && pad_id != 0 {
                    0b10
                } else {
                    0
                };
                if bit != 0 {
                    match head.kind {
                        sdl::EVENT_WINDOW_FOCUS_GAINED => self.screens.focused_windows |= bit,
                        sdl::EVENT_WINDOW_FOCUS_LOST => self.screens.focused_windows &= !bit,
                        _ => {}
                    }
                }
                if head.kind == sdl::EVENT_KEY_DOWN {
                    let key: sdl::KeyboardEvent = event.read();
                    if key.down && !key.repeat {
                        match key.scancode {
                            sdl::SCANCODE_F3 => {
                                let next = self.settings.display.fps_counter.next();
                                self.settings.display.fps_counter = next;
                                self.screens.fps_started = Instant::now();
                                self.screens.fps_frames = 0;
                                if next == FpsCounter::Off {
                                    self.screens.set_title(&self.screens.base_title);
                                }
                            }
                            sdl::SCANCODE_F4 => {
                                let next = self.settings.display.gamepad_layout.next();
                                self.settings.display.gamepad_layout = next;
                                self.screens.apply_layout(next);
                            }
                            _ => {}
                        }
                    }
                }
                let shown = shown_in(self.settings.display.gamepad_layout);
                open &= self.input.handle(&event, shown);
            }
            let bg = !self.screens.hidden && self.screens.focused_windows == 0;
            let mode = self.settings.game.background_mode;
            self.audio.set_muted(bg && mode == BackgroundMode::Mute);
            if open && bg && mode == BackgroundMode::Pause {
                std::thread::sleep(Duration::from_millis(16));
                continue;
            }
            break;
        }
        self.lend_mouse();
        open
    }

    /// Gives the mouse to the focused window while the player looks around with
    /// it.
    fn lend_mouse(&mut self) {
        let windows = self.screens.screens.map(|screen| screen.window);
        let focused = unsafe { sdl::SDL_GetKeyboardFocus() };
        let mut players = self.input.host();
        let looks = !focused.is_null() && windows.contains(&focused) && players.wants_mouse();
        for window in windows.into_iter().filter(|window| !window.is_null()) {
            let lent = looks && window == focused;
            unsafe {
                if sdl::SDL_GetWindowRelativeMouseMode(window) != lent {
                    sdl::SDL_SetWindowRelativeMouseMode(window, lent);
                }
            }
        }
        players.let_mouse_look(looks);
    }

    /// Scales a colour buffer into the picture of screen `index`, whose size
    /// is the scan buffer's.
    pub fn scan_out(
        &mut self,
        index: usize,
        source: TextureId,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let mut shown = source;
        let from = self.store.get(source).ok_or("no colour buffer to show")?;
        let screen = *self.screens.screens.get(index).ok_or("no such screen")?;
        let current = self.store.get(screen.picture);
        if current.is_none_or(|p| p.width != width || p.height != height) {
            let picture = self.create_texture(&TextureShape {
                format: sdl::FORMAT_RGBA8,
                usage: sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET,
                width,
                height,
                levels: 1,
                view: View::Flat,
            })?;
            self.release_texture(screen.picture);
            self.screens.screens[index].picture = picture;
        }
        // A blit would linearise an sRGB source; the screen wants its bytes.
        if is_srgb(from.format) {
            let raw = ViewKey {
                source,
                format: sdl::FORMAT_RGBA8,
                width: from.width,
                height: from.height,
                select: [0, 1, 2, 3],
                blocks: None,
            };
            let written = self.targets.tick();
            shown = self.view(raw, written)?;
        }
        let picture = self.screens.screens[index].picture;
        self.convert(shown, picture, [0, 1, 2, 3])
    }

    /// Ends a frame that the game shows for `length`.
    pub fn swap(&mut self, length: Duration) {
        self.batch.end_pass();
        let fills = self.fills_between(length);
        if !fills {
            self.present_screens();
        }
        self.batch.submit(false);
        self.renew_kept_vertices();
        self.finish_recording(length, fills);
        self.frame += 1;
        if self.between.is_none() {
            self.hold_to_cap();
        }
    }

    pub(crate) fn present_screens(&mut self) {
        // The TV's swapchain sets the pace; the GamePad never holds it back.
        match self.settings.display.gamepad_layout {
            GamepadLayout::Window => {
                self.present(0, 0, true, None);
                self.present(1, 1, false, None);
            }
            GamepadLayout::Swap => {
                self.present(0, 1, true, None);
                self.present(1, 0, false, None);
            }
            GamepadLayout::Corner => {
                self.present(0, 0, true, Some(1));
            }
        }
        self.count_picture();
    }

    fn hold_to_cap(&mut self) {
        let cap = self.settings.display.frame_cap;
        if cap > 0 && !self.screens.is_hidden() {
            let interval = Duration::from_secs_f64(1.0 / f64::from(cap));
            let now = Instant::now();
            let target = self
                .screens
                .next_frame_at
                .map_or(now + interval, |next| next + interval);
            if target > now {
                std::thread::sleep(target - now);
                self.screens.next_frame_at = Some(target);
            } else {
                self.screens.next_frame_at = Some(now);
            }
        }
    }

    fn count_picture(&mut self) {
        if self.settings.display.fps_counter != FpsCounter::Off && !self.screens.is_hidden() {
            self.screens.fps_frames += 1;
            let elapsed = self.screens.fps_started.elapsed();
            if elapsed >= Duration::from_millis(500) {
                let fps = f64::from(self.screens.fps_frames) / elapsed.as_secs_f64();
                let label = match self.settings.display.fps_counter {
                    FpsCounter::Dev => format!(
                        "{} — {:.1} FPS (frame {})",
                        self.screens.base_title, fps, self.frame
                    ),
                    _ => format!("{} — {:.0} FPS", self.screens.base_title, fps),
                };
                self.screens.set_title(&label);
                self.screens.fps_started = Instant::now();
                self.screens.fps_frames = 0;
            }
        }
    }

    fn present(
        &mut self,
        window_index: usize,
        picture_index: usize,
        wait: bool,
        inset: Option<usize>,
    ) {
        let window = self.screens.screens[window_index].window;
        let Some(picture) = self.store.get(self.screens.screens[picture_index].picture) else {
            return;
        };
        if window.is_null() || self.screens.hidden {
            return;
        }
        let commands = self.batch.commands();
        let mut texture = null_mut();
        let (mut width, mut height) = (0, 0);
        let acquire = if wait {
            sdl::SDL_WaitAndAcquireGPUSwapchainTexture
        } else {
            sdl::SDL_AcquireGPUSwapchainTexture
        };
        let acquired = unsafe { acquire(commands, window, &mut texture, &mut width, &mut height) };
        // A minimised window has no texture to draw to.
        if !acquired || texture.is_null() {
            return;
        }
        let (x, y, w, h) = letterbox((picture.width, picture.height), (width, height));
        let info = sdl::BlitInfo {
            source: sdl::BlitRegion {
                texture: picture.raw,
                mip_level: 0,
                layer_or_depth_plane: 0,
                x: 0,
                y: 0,
                w: picture.width,
                h: picture.height,
            },
            destination: sdl::BlitRegion {
                texture,
                mip_level: 0,
                layer_or_depth_plane: 0,
                x,
                y,
                w,
                h,
            },
            load_op: sdl::CLEAR,
            clear_color: sdl::Color::default(),
            flip_mode: 0,
            filter: sdl::FILTER_LINEAR,
            cycle: false,
            padding1: 0,
            padding2: 0,
            padding3: 0,
        };
        unsafe { sdl::SDL_BlitGPUTexture(commands, &info) };
        if let Some(pip_index) = inset
            && let Some(pip) = self.store.get(self.screens.screens[pip_index].picture)
        {
            let (px, py, pw, ph) = pip_rect((pip.width, pip.height), (width, height));
            let overlay = sdl::BlitInfo {
                source: sdl::BlitRegion {
                    texture: pip.raw,
                    mip_level: 0,
                    layer_or_depth_plane: 0,
                    x: 0,
                    y: 0,
                    w: pip.width,
                    h: pip.height,
                },
                destination: sdl::BlitRegion {
                    texture,
                    mip_level: 0,
                    layer_or_depth_plane: 0,
                    x: px,
                    y: py,
                    w: pw,
                    h: ph,
                },
                load_op: sdl::LOAD,
                clear_color: sdl::Color::default(),
                flip_mode: 0,
                filter: sdl::FILTER_LINEAR,
                cycle: false,
                padding1: 0,
                padding2: 0,
                padding3: 0,
            };
            unsafe { sdl::SDL_BlitGPUTexture(commands, &overlay) };
        }
    }

    pub fn screen_size(&self, index: usize) -> Option<(u32, u32)> {
        let screen = self.screens.screens.get(index)?;
        let picture = self.store.get(screen.picture)?;
        Some((picture.width, picture.height))
    }

    /// The picture of a screen as RGBA rows from the top.
    pub fn read_screen(&mut self, index: usize, out: &mut [u8]) -> Result<(), String> {
        let screen = self.screens.screens.get(index).ok_or("no such screen")?;
        self.read_texture(screen.picture, out)
    }

    /// Level 0 of a four-byte-per-texel texture, as its bytes are.
    pub fn read_texture(&mut self, id: TextureId, out: &mut [u8]) -> Result<(), String> {
        let texture = self.store.get(id).ok_or("nothing to read")?;
        let size = texture.width as usize * texture.height as usize * 4;
        if out.len() < size {
            return Err("the buffer is too small".to_owned());
        }
        let download = self
            .gpu
            .transfer_buffer(sdl::TRANSFER_DOWNLOAD, size as u32)?;
        self.batch.end_pass();
        let commands = self.batch.commands();
        let source = sdl::TextureRegion {
            texture: texture.raw,
            mip_level: 0,
            layer: 0,
            x: 0,
            y: 0,
            z: 0,
            w: texture.width,
            h: texture.height,
            d: 1,
        };
        let destination = sdl::TextureTransferInfo {
            transfer_buffer: download,
            offset: 0,
            pixels_per_row: 0,
            rows_per_layer: 0,
        };
        unsafe {
            let pass = sdl::SDL_BeginGPUCopyPass(commands);
            sdl::SDL_DownloadFromGPUTexture(pass, &source, &destination);
            sdl::SDL_EndGPUCopyPass(pass);
        }
        self.batch.submit(true);
        unsafe {
            let mapped = sdl::SDL_MapGPUTransferBuffer(self.gpu.device, download, false);
            if !mapped.is_null() {
                std::ptr::copy_nonoverlapping(mapped.cast(), out.as_mut_ptr(), size);
                sdl::SDL_UnmapGPUTransferBuffer(self.gpu.device, download);
            }
            sdl::SDL_ReleaseGPUTransferBuffer(self.gpu.device, download);
            if mapped.is_null() {
                return Err(last_error());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{letterbox, pip_rect};

    #[test]
    fn pictures_keep_their_shape() {
        assert_eq!(letterbox((1280, 720), (1280, 720)), (0, 0, 1280, 720));
        assert_eq!(letterbox((1280, 720), (1280, 800)), (0, 40, 1280, 720));
        assert_eq!(letterbox((854, 480), (2000, 480)), (573, 0, 854, 480));
    }

    #[test]
    fn pip_sits_in_bottom_right_corner_and_fits_window() {
        let (x, y, w, h) = pip_rect((854, 480), (1280, 720));
        assert_eq!((x, y, w, h), (906, 503, 358, 201));
        assert_eq!(x + w + 16, 1280);
        assert_eq!(y + h + 16, 720);
        let (tx, ty, tw, th) = pip_rect((854, 480), (400, 200));
        assert!(tx + tw <= 400 && ty + th <= 200);
        assert!(th <= 80);
    }
}
