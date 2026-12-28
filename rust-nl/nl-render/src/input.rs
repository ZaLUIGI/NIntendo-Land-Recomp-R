//! Turns the windows' events into the controllers the game reads.

use crate::screen::{letterbox, pip_rect};
use crate::sdl::{self, Handle};
use nl_input::Input::{Key, Mouse};
use nl_input::Players;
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

#[derive(Default)]
pub struct Input {
    /// Read by the game while the windows fill it.
    pub host: Arc<Mutex<Players>>,
    pads: Vec<Pad>,
}

/// A gamepad of the PC and the player who holds it.
struct Pad {
    handle: Handle,
    id: u32,
    player: usize,
}

/// A window showing one of the pictures and the picture's size.
#[derive(Clone, Copy)]
pub struct PictureWindow {
    pub window: Handle,
    pub picture: (u32, u32),
    pub corner: bool,
}

impl PictureWindow {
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
    pub fn host(&self) -> MutexGuard<'_, Players> {
        self.host.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// False when the event asks for the game to close.
    pub fn handle(&mut self, event: &Event, [tv, pad]: [PictureWindow; 2]) -> bool {
        let head: sdl::EventHead = event.read();
        match head.kind {
            sdl::EVENT_QUIT | sdl::EVENT_WINDOW_CLOSE_REQUESTED => return false,
            sdl::EVENT_WINDOW_FOCUS_LOST => self.host().release_all(),
            sdl::EVENT_KEY_DOWN | sdl::EVENT_KEY_UP => {
                let key: sdl::KeyboardEvent = event.read();
                self.host().key(Key(key.scancode), key.down);
            }
            sdl::EVENT_MOUSE_BUTTON_DOWN | sdl::EVENT_MOUSE_BUTTON_UP => {
                let click: sdl::MouseButtonEvent = event.read();
                let mut host = self.host();
                let places = [pad, tv].map(|screen| screen.point(head.id, click.x, click.y));
                host.mouse_moved((0.0, 0.0), places[0], places[1]);
                host.key(Mouse(click.button), click.down);
            }
            sdl::EVENT_MOUSE_MOTION => {
                let motion: sdl::MouseMotionEvent = event.read();
                let places = [pad, tv].map(|screen| screen.point(head.id, motion.x, motion.y));
                let by = (motion.xrel, motion.yrel);
                self.host().mouse_moved(by, places[0], places[1]);
            }
            _ => self.handle_gamepad(head, event),
        }
        true
    }

    fn handle_gamepad(&mut self, head: sdl::EventHead, event: &Event) {
        if head.kind == sdl::EVENT_GAMEPAD_ADDED {
            return self.add_gamepad(head.id);
        }
        let Some(at) = self.pads.iter().position(|pad| pad.id == head.id) else {
            return;
        };
        let player = self.pads[at].player;
        match head.kind {
            sdl::EVENT_GAMEPAD_REMOVED => {
                close(&self.pads.remove(at));
                self.host().leave(player);
            }
            sdl::EVENT_GAMEPAD_BUTTON_DOWN | sdl::EVENT_GAMEPAD_BUTTON_UP => {
                let button: sdl::GamepadButtonEvent = event.read();
                let mut host = self.host();
                host.player(player).pad_button(button.button, button.down);
            }
            sdl::EVENT_GAMEPAD_AXIS_MOTION => {
                let axis: sdl::GamepadAxisEvent = event.read();
                self.host().player(player).pad_axis(axis.axis, axis.value);
            }
            sdl::EVENT_GAMEPAD_SENSOR_UPDATE => {
                let reading: sdl::GamepadSensorEvent = event.read();
                let mut host = self.host();
                let motion = &mut host.player(player).motion;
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

    /// Leaves a gamepad alone when every player has one.
    fn add_gamepad(&mut self, id: u32) {
        if self.pads.iter().any(|pad| pad.id == id) {
            return;
        }
        let handle = unsafe { sdl::SDL_OpenGamepad(id) };
        if handle.is_null() {
            return;
        }
        let Some(player) = self.host().sit_down() else {
            unsafe { sdl::SDL_CloseGamepad(handle) };
            return;
        };
        // A pad without them just refuses.
        for sensor in [sdl::SENSOR_ACCELEROMETER, sdl::SENSOR_GYROSCOPE] {
            unsafe { sdl::SDL_SetGamepadSensorEnabled(handle, sensor, true) };
        }
        self.pads.push(Pad { handle, id, player });
    }

    pub fn release(&mut self) {
        self.pads.drain(..).for_each(|pad| close(&pad));
    }
}

fn close(pad: &Pad) {
    unsafe { sdl::SDL_CloseGamepad(pad.handle) };
}
