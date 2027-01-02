//! Interactive state and GPU texture for the Graphics settings overlay.
//! Allocated lazily on the first open so the closed menu costs nothing.

use std::path::Path;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use crate::gpu::Gpu;
use crate::input::Event;
use crate::menu_assets::{MenuAssetPaths, MenuAssets};
use crate::menu_draw::{
    APPLY_CX, APPLY_CY, APPLY_H, APPLY_W, BACK_TAB_H, BACK_TAB_W, BACK_TAB_Y0, CTRL_CX, CTRL_H,
    CTRL_W, FOCUS_APPLY, FOCUS_COUNT, MENU_H, MENU_W, MenuCanvas, ROW_COUNT, ROW_START_Y, ROW_STEP,
    SLIDER_X0, SLIDER_X1,
};
use crate::sdl::{self, Handle};
use nl_settings::GraphicsSettings;

const SCALES: [u32; 7] = [50, 75, 100, 125, 150, 175, 200];
const ANISO_LEVELS: [u32; 5] = [1, 2, 4, 8, 16];
const CHORD_HOLD: Duration = Duration::from_millis(500);
const STICK_DEADZONE: i16 = 16_000;
const STICK_REPEAT: Duration = Duration::from_millis(220);

/// What the renderer should do after handling a menu event.
pub enum MenuAction {
    None,
    Apply(GraphicsSettings),
    Cancel,
}

/// Tracks the controller L3+R3 hold chord without allocating the menu.
#[derive(Default)]
pub struct ToggleChord {
    l3: bool,
    r3: bool,
    held_since: Option<Instant>,
    fired: bool,
}

impl ToggleChord {
    pub fn button(&mut self, button: u8, down: bool, now: Instant) -> bool {
        match button {
            7 => self.l3 = down,
            8 => self.r3 = down,
            _ => return false,
        }
        if self.l3 && self.r3 {
            if self.held_since.is_none() {
                self.held_since = Some(now);
            }
            return self.poll(now);
        }
        self.held_since = None;
        self.fired = false;
        false
    }

    pub fn poll(&mut self, now: Instant) -> bool {
        if let Some(since) = self.held_since
            && !self.fired
            && now.duration_since(since) >= CHORD_HOLD
        {
            self.fired = true;
            return true;
        }
        false
    }

    pub fn reset(&mut self) {
        self.l3 = false;
        self.r3 = false;
        self.held_since = None;
        self.fired = false;
    }
}

pub struct Menu {
    pub open: bool,
    pub dirty: bool,
    assets: MenuAssets,
    canvas: MenuCanvas,
    pub saved: GraphicsSettings,
    pub draft: GraphicsSettings,
    pub focus: usize,
    dragging_slider: bool,
    stick_dir: (i8, i8),
    stick_next_at: Instant,
    texture: Handle,
    transfer: Handle,
}

impl Menu {
    pub fn load(
        gpu: Gpu,
        title_root: &Path,
        paths: &MenuAssetPaths,
        current: &GraphicsSettings,
    ) -> Self {
        let assets = MenuAssets::load(title_root, paths);
        let mut canvas = MenuCanvas::build(&assets);
        canvas.redraw(&assets, current, 0);
        let (texture, transfer) = create_gpu_surface(gpu);
        Self {
            open: false,
            dirty: true,
            assets,
            canvas,
            saved: current.clone(),
            draft: current.clone(),
            focus: 0,
            dragging_slider: false,
            stick_dir: (0, 0),
            stick_next_at: Instant::now(),
            texture,
            transfer,
        }
    }

    pub fn open_with(&mut self, current: &GraphicsSettings) {
        self.saved = current.clone();
        self.draft = current.clone();
        self.focus = 0;
        self.dragging_slider = false;
        self.stick_dir = (0, 0);
        self.open = true;
        self.dirty = true;
    }

    pub fn gpu_texture(&self) -> Handle {
        self.texture
    }

    /// Re-renders and uploads the RGBA8 canvas only when state changed.
    pub fn sync_gpu(&mut self, gpu: Gpu, commands: Handle) {
        if !self.dirty || self.texture.is_null() || self.transfer.is_null() {
            return;
        }
        self.canvas.redraw(&self.assets, &self.draft, self.focus);
        self.dirty = false;
        let bytes = self.canvas.frame.len();
        unsafe {
            let mapped = sdl::SDL_MapGPUTransferBuffer(gpu.device, self.transfer, true);
            if mapped.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(self.canvas.frame.as_ptr(), mapped.cast::<u8>(), bytes);
            sdl::SDL_UnmapGPUTransferBuffer(gpu.device, self.transfer);
            let copy = sdl::SDL_BeginGPUCopyPass(commands);
            if copy.is_null() {
                return;
            }
            let src = sdl::TextureTransferInfo {
                transfer_buffer: self.transfer,
                offset: 0,
                pixels_per_row: MENU_W,
                rows_per_layer: MENU_H,
            };
            let dst = sdl::TextureRegion {
                texture: self.texture,
                mip_level: 0,
                layer: 0,
                x: 0,
                y: 0,
                z: 0,
                w: MENU_W,
                h: MENU_H,
                d: 1,
            };
            sdl::SDL_UploadToGPUTexture(copy, &src, &dst, true);
            sdl::SDL_EndGPUCopyPass(copy);
        }
    }

    pub fn release(&mut self, gpu: Gpu) {
        if !self.texture.is_null() {
            unsafe { sdl::SDL_ReleaseGPUTexture(gpu.device, self.texture) };
            self.texture = null_mut();
        }
        if !self.transfer.is_null() {
            unsafe { sdl::SDL_ReleaseGPUTransferBuffer(gpu.device, self.transfer) };
            self.transfer = null_mut();
        }
    }

    /// Processes a single event while open; `point` is normalized `(0..=1, 0..=1)`.
    pub fn handle_event(&mut self, event: &Event, point: Option<(f32, f32)>) -> MenuAction {
        let head: sdl::EventHead = event.read();
        match head.kind {
            sdl::EVENT_KEY_DOWN => {
                let key: sdl::KeyboardEvent = event.read();
                if !key.down {
                    return MenuAction::None;
                }
                match key.scancode {
                    sdl::SCANCODE_F1 | sdl::SCANCODE_ESCAPE | sdl::SCANCODE_BACKSPACE => {
                        return self.cancel();
                    }
                    sdl::SCANCODE_UP | sdl::SCANCODE_W => self.move_focus(-1),
                    sdl::SCANCODE_DOWN | sdl::SCANCODE_S => self.move_focus(1),
                    sdl::SCANCODE_LEFT | sdl::SCANCODE_A => self.adjust(-1),
                    sdl::SCANCODE_RIGHT | sdl::SCANCODE_D => self.adjust(1),
                    sdl::SCANCODE_RETURN | sdl::SCANCODE_SPACE => {
                        if self.focus == FOCUS_APPLY {
                            return self.apply();
                        }
                        self.adjust(1);
                    }
                    _ => {}
                }
            }
            sdl::EVENT_GAMEPAD_BUTTON_DOWN => {
                let btn: sdl::GamepadButtonEvent = event.read();
                if !btn.down {
                    return MenuAction::None;
                }
                match btn.button {
                    11 => self.move_focus(-1), // D-pad Up
                    12 => self.move_focus(1),  // D-pad Down
                    13 => self.adjust(-1),     // D-pad Left
                    14 => self.adjust(1),      // D-pad Right
                    0 => return self.cancel(), // B (south in Nintendo layout)
                    1 => {
                        if self.focus == FOCUS_APPLY {
                            return self.apply();
                        }
                        self.adjust(1);
                    }
                    6 => return self.apply(), // Plus
                    _ => {}
                }
            }
            sdl::EVENT_GAMEPAD_AXIS_MOTION => {
                let axis: sdl::GamepadAxisEvent = event.read();
                let dir = if axis.value < -STICK_DEADZONE {
                    -1
                } else if axis.value > STICK_DEADZONE {
                    1
                } else {
                    0
                };
                match axis.axis {
                    0 if dir != self.stick_dir.0 => {
                        self.stick_dir.0 = dir;
                        if dir != 0 {
                            self.adjust(dir);
                            self.stick_next_at = Instant::now() + STICK_REPEAT;
                        }
                    }
                    1 if dir != self.stick_dir.1 => {
                        self.stick_dir.1 = dir;
                        if dir != 0 {
                            self.move_focus(dir);
                            self.stick_next_at = Instant::now() + STICK_REPEAT;
                        }
                    }
                    _ => {}
                }
            }
            sdl::EVENT_MOUSE_BUTTON_DOWN => {
                let click: sdl::MouseButtonEvent = event.read();
                if click.button == sdl::MOUSE_BUTTON_RIGHT {
                    return self.cancel();
                }
                if click.button == sdl::MOUSE_BUTTON_LEFT
                    && let Some((mx, my)) = point.map(to_menu_xy)
                {
                    return self.click(mx, my);
                }
            }
            sdl::EVENT_MOUSE_BUTTON_UP => {
                self.dragging_slider = false;
            }
            sdl::EVENT_MOUSE_MOTION => {
                if let Some((mx, my)) = point.map(to_menu_xy) {
                    if self.dragging_slider {
                        self.set_slider_at(mx);
                    } else if let Some(slot) = hit_focus(mx, my)
                        && slot != self.focus
                    {
                        self.focus = slot;
                        self.dirty = true;
                    }
                }
            }
            _ => {}
        }
        MenuAction::None
    }

    pub fn repeat_stick(&mut self, now: Instant) {
        if (self.stick_dir.0 != 0 || self.stick_dir.1 != 0) && now >= self.stick_next_at {
            if self.stick_dir.1 != 0 {
                self.move_focus(self.stick_dir.1);
            }
            if self.stick_dir.0 != 0 {
                self.adjust(self.stick_dir.0);
            }
            self.stick_next_at = now + STICK_REPEAT;
        }
    }

    fn move_focus(&mut self, delta: i8) {
        let next = (self.focus as i32 + i32::from(delta)).rem_euclid(FOCUS_COUNT as i32) as usize;
        if next != self.focus {
            self.focus = next;
            self.dirty = true;
        }
    }

    fn adjust(&mut self, delta: i8) {
        let changed = match self.focus {
            0 => step_list(&mut self.draft.render_scale_percent, &SCALES, delta),
            1 => step_list(&mut self.draft.gamepad_render_scale_percent, &SCALES, delta),
            2 => {
                let next = (self.draft.sharpening_percent as i32 + i32::from(delta) * 5)
                    .clamp(0, 100) as u32;
                let diff = next != self.draft.sharpening_percent;
                self.draft.sharpening_percent = next;
                diff
            }
            3 => step_list(&mut self.draft.anisotropy, &ANISO_LEVELS, delta),
            _ => false,
        };
        if changed {
            self.dirty = true;
        }
    }

    fn click(&mut self, mx: i32, my: i32) -> MenuAction {
        if (0..BACK_TAB_W).contains(&mx) && (BACK_TAB_Y0..BACK_TAB_Y0 + BACK_TAB_H).contains(&my) {
            return self.cancel();
        }
        if (APPLY_CX - APPLY_W / 2..=APPLY_CX + APPLY_W / 2).contains(&mx)
            && (APPLY_CY - APPLY_H / 2..=APPLY_CY + APPLY_H / 2).contains(&my)
        {
            return self.apply();
        }
        for i in 0..ROW_COUNT {
            let ry = ROW_START_Y + i as i32 * ROW_STEP;
            if (ry - 26..=ry + 26).contains(&my) {
                self.focus = i;
                self.dirty = true;
                if i == 2 && (SLIDER_X0..=SLIDER_X1).contains(&mx) {
                    self.dragging_slider = true;
                    self.set_slider_at(mx);
                    return MenuAction::None;
                }
                let left_end = CTRL_CX - CTRL_W / 2 + CTRL_H;
                let right_start = CTRL_CX + CTRL_W / 2 - CTRL_H;
                if (CTRL_CX - CTRL_W / 2..=left_end).contains(&mx) {
                    self.adjust(-1);
                } else if (right_start..=CTRL_CX + CTRL_W / 2).contains(&mx) {
                    self.adjust(1);
                }
                return MenuAction::None;
            }
        }
        MenuAction::None
    }

    fn set_slider_at(&mut self, mx: i32) {
        let frac =
            ((mx - SLIDER_X0) as f32 / (SLIDER_X1 - SLIDER_X0).max(1) as f32).clamp(0.0, 1.0);
        let pct = (frac * 100.0).round() as u32;
        if pct != self.draft.sharpening_percent {
            self.draft.sharpening_percent = pct;
            self.dirty = true;
        }
    }

    fn apply(&mut self) -> MenuAction {
        self.open = false;
        self.dragging_slider = false;
        self.stick_dir = (0, 0);
        self.saved = self.draft.clone();
        MenuAction::Apply(self.draft.clone())
    }

    fn cancel(&mut self) -> MenuAction {
        self.open = false;
        self.dragging_slider = false;
        self.stick_dir = (0, 0);
        self.draft = self.saved.clone();
        MenuAction::Cancel
    }
}

fn to_menu_xy((u, v): (f32, f32)) -> (i32, i32) {
    (
        (u * MENU_W as f32).round() as i32,
        (v * MENU_H as f32).round() as i32,
    )
}

fn hit_focus(mx: i32, my: i32) -> Option<usize> {
    if (APPLY_CX - APPLY_W / 2..=APPLY_CX + APPLY_W / 2).contains(&mx)
        && (APPLY_CY - APPLY_H / 2..=APPLY_CY + APPLY_H / 2).contains(&my)
    {
        return Some(FOCUS_APPLY);
    }
    for i in 0..ROW_COUNT {
        let ry = ROW_START_Y + i as i32 * ROW_STEP;
        if (148..1130).contains(&mx) && (ry - 26..=ry + 26).contains(&my) {
            return Some(i);
        }
    }
    None
}

fn step_list(value: &mut u32, choices: &[u32], delta: i8) -> bool {
    let idx = choices
        .iter()
        .position(|&c| c >= *value)
        .unwrap_or(choices.len() - 1);
    let next = (idx as i32 + i32::from(delta)).clamp(0, choices.len() as i32 - 1) as usize;
    let diff = choices[next] != *value;
    *value = choices[next];
    diff
}

fn create_gpu_surface(gpu: Gpu) -> (Handle, Handle) {
    let tex_info = sdl::TextureCreateInfo {
        kind: sdl::TEXTURE_2D,
        format: sdl::FORMAT_RGBA8,
        usage: sdl::USAGE_SAMPLER,
        width: MENU_W,
        height: MENU_H,
        layer_count_or_depth: 1,
        num_levels: 1,
        sample_count: 0,
        props: 0,
    };
    let transfer_info = sdl::TransferBufferCreateInfo {
        usage: sdl::TRANSFER_UPLOAD,
        size: MENU_W * MENU_H * 4,
        props: 0,
    };
    unsafe {
        let texture = sdl::SDL_CreateGPUTexture(gpu.device, &tex_info);
        let transfer = sdl::SDL_CreateGPUTransferBuffer(gpu.device, &transfer_info);
        (texture, transfer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_needs_both_sticks_for_half_second() {
        let t0 = Instant::now();
        let mut chord = ToggleChord::default();
        assert!(!chord.button(7, true, t0));
        assert!(!chord.button(8, true, t0));
        assert!(!chord.poll(t0 + Duration::from_millis(499)));
        assert!(chord.poll(t0 + Duration::from_millis(500)));
        assert!(!chord.poll(t0 + Duration::from_millis(700)));
        assert!(!chord.button(7, false, t0 + Duration::from_millis(800)));
        assert!(!chord.button(7, true, t0 + Duration::from_millis(900)));
        assert!(chord.poll(t0 + Duration::from_millis(1400)));
    }

    #[test]
    fn step_list_clamps_to_bounds() {
        let mut v = 50;
        assert!(!step_list(&mut v, &SCALES, -1));
        assert_eq!(v, 50);
        assert!(step_list(&mut v, &SCALES, 1));
        assert_eq!(v, 75);
        v = 200;
        assert!(!step_list(&mut v, &SCALES, 1));
        assert_eq!(v, 200);
    }
}
