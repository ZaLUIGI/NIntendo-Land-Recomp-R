//! Turns the windows' events into the GamePad the game reads.

use crate::screen::{letterbox, pip_rect};
use crate::sdl::{self, Handle};
use nl_input::HostInput;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// An SDL event, read through whichever struct its kind names.
#[repr(C, align(8))]
pub struct Event([u8; 128]);

impl Event {
    pub(crate) fn read<T: Copy>(&self) -> T {
        const { assert!(size_of::<T>() <= size_of::<Event>()) };
        // Only the plain event structs are asked for, and all fit.
        unsafe { std::ptr::read((self as *const Self).cast()) }
    }
}

pub struct Input {
    /// Read by the game while the windows fill it.
    pub host: Arc<Mutex<HostInput>>,
    pad: Handle,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            host: Arc::default(),
            pad: null_mut(),
        }
    }
}

/// The window showing the GamePad picture and the picture's size.
#[derive(Clone, Copy)]
pub struct TouchScreen {
    pub window: Handle,
    pub picture: (u32, u32),
    pub corner: bool,
}

impl TouchScreen {
    /// A point of the window as fractions of the picture, when the event came
    /// from this window (and lies inside the inset when in corner mode).
    fn point(&self, window: u32, x: f32, y: f32) -> Option<(f32, f32)> {
        let (mut width, mut height) = (0, 0);
        unsafe {
            if self.window.is_null()
                || sdl::SDL_GetWindowID(self.window) != window
                || !sdl::SDL_GetWindowSize(self.window, &mut width, &mut height)
            {
                return None;
            }
        }
        let size = (width.max(1) as u32, height.max(1) as u32);
        let (left, top, w, h) = if self.corner {
            pip_rect(self.picture, size)
        } else {
            letterbox(self.picture, size)
        };
        let (u, v) = (
            (x - left as f32) / w.max(1) as f32,
            (y - top as f32) / h.max(1) as f32,
        );
        if self.corner && !(0.0..=1.0).contains(&u) || self.corner && !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some((u, v))
    }
}

impl Input {
    pub fn host(&self) -> MutexGuard<'_, HostInput> {
        self.host.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// False when the event asks for the game to close.
    pub fn handle(&mut self, event: &Event, screen: TouchScreen) -> bool {
        let head: sdl::EventHead = event.read();
        match head.kind {
            sdl::EVENT_QUIT | sdl::EVENT_WINDOW_CLOSE_REQUESTED => return false,
            sdl::EVENT_WINDOW_FOCUS_LOST => self.host().release_all(),
            sdl::EVENT_KEY_DOWN | sdl::EVENT_KEY_UP => {
                let key: sdl::KeyboardEvent = event.read();
                self.host().key(key.scancode, key.down);
            }
            sdl::EVENT_MOUSE_BUTTON_DOWN | sdl::EVENT_MOUSE_BUTTON_UP => {
                self.click(&event.read(), screen);
            }
            sdl::EVENT_MOUSE_MOTION => {
                let motion: sdl::MouseMotionEvent = event.read();
                self.host().motion.drag(motion.xrel, motion.yrel);
                if let Some((x, y)) = screen.point(head.id, motion.x, motion.y) {
                    self.host().touch_move(x, y);
                }
            }
            _ => self.handle_gamepad(head, event),
        }
        true
    }

    fn click(&mut self, click: &sdl::MouseButtonEvent, screen: TouchScreen) {
        if click.button == sdl::MOUSE_BUTTON_RIGHT {
            if click.down {
                self.host().motion.drag_start();
            } else {
                self.host().motion.drag_end();
            }
            return;
        }
        if click.button != sdl::MOUSE_BUTTON_LEFT {
            return;
        }
        if !click.down {
            self.host().touch_up();
        } else if let Some((x, y)) = screen.point(click.head.id, click.x, click.y) {
            self.host().touch_down(x, y);
        }
    }

    /// The first gamepad to appear is the one that plays.
    fn handle_gamepad(&mut self, head: sdl::EventHead, event: &Event) {
        let ours = !self.pad.is_null() && unsafe { sdl::SDL_GetGamepadID(self.pad) } == head.id;
        match head.kind {
            sdl::EVENT_GAMEPAD_ADDED if self.pad.is_null() => {
                self.pad = unsafe { sdl::SDL_OpenGamepad(head.id) };
                // A pad without them just refuses.
                for sensor in [sdl::SENSOR_ACCELEROMETER, sdl::SENSOR_GYROSCOPE] {
                    unsafe { sdl::SDL_SetGamepadSensorEnabled(self.pad, sensor, true) };
                }
            }
            sdl::EVENT_GAMEPAD_REMOVED if ours => {
                self.release();
                self.host().pad_removed();
            }
            sdl::EVENT_GAMEPAD_BUTTON_DOWN | sdl::EVENT_GAMEPAD_BUTTON_UP if ours => {
                let button: sdl::GamepadButtonEvent = event.read();
                self.host().pad_button(button.button, button.down);
            }
            sdl::EVENT_GAMEPAD_AXIS_MOTION if ours => {
                let axis: sdl::GamepadAxisEvent = event.read();
                self.host().pad_axis(axis.axis, axis.value);
            }
            sdl::EVENT_GAMEPAD_SENSOR_UPDATE if ours => {
                let reading: sdl::GamepadSensorEvent = event.read();
                let motion = &mut self.host().motion;
                match reading.sensor {
                    sdl::SENSOR_ACCELEROMETER => motion.pad_acceleration(reading.data),
                    sdl::SENSOR_GYROSCOPE => {
                        motion.pad_turning(reading.data, reading.sensor_timestamp);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn release(&mut self) {
        if !self.pad.is_null() {
            unsafe { sdl::SDL_CloseGamepad(self.pad) };
            self.pad = null_mut();
        }
    }
}
