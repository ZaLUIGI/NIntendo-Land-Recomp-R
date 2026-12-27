//! Keeps the display told of the graphics library's events, and fed with sound.

use std::cell::RefCell;
use std::ffi::c_void;

use nl_guest::{Memory, NlText};
use nl_gx2::{Event, Listener, Shared};

use crate::display::Display;
use crate::events::{Action, Snapshot, action};

/// Where the sound of the title comes from. The runtime makes its frames, so
/// they are asked for through it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlSoundSource {
    pub context: *mut c_void,
    /// Makes one more frame. False leaves why in `reason`.
    pub queue_frame: unsafe extern "C" fn(context: *mut c_void, reason: *mut NlText) -> bool,
    /// Writes the oldest frame not yet taken to `samples`, if there is one.
    pub take_frame: unsafe extern "C" fn(context: *mut c_void, samples: *mut i16) -> bool,
    pub frame_samples: usize,
    /// Sample pairs a second.
    pub rate: u32,
}

pub struct Host {
    pub display: RefCell<Display>,
    snapshot: RefCell<Snapshot>,
    sound: Option<NlSoundSource>,
}

impl Host {
    /// # Safety
    /// The functions of `sound` must be safe to call with its context for as
    /// long as the host lives.
    pub unsafe fn new(display: Display, sound: Option<NlSoundSource>) -> Self {
        Self {
            display: RefCell::new(display),
            snapshot: RefCell::default(),
            sound,
        }
    }

    /// Makes the frames due by now and plays all that are ready. A failure
    /// gives the reason and leaves the rest for later.
    pub fn play_sound(&self) -> Result<(), String> {
        let Some(source) = self.sound else {
            return Ok(());
        };
        let due = self.display.borrow_mut().sound.frames_due();
        // SAFETY: `new` was promised that the source may be called.
        unsafe {
            frames(&source, due, |samples| {
                self.display
                    .borrow_mut()
                    .renderer
                    .audio
                    .play(samples, source.rate);
            })
        }
    }

    fn swap(&self, gx2: &Shared) {
        self.display.borrow_mut().swap();
        // Textures are hashed afresh each frame, so the list is not needed.
        gx2.borrow_mut().invalidates.clear();
        if let Err(reason) = self.play_sound() {
            self.display.borrow_mut().skip(&reason);
        }
    }
}

/// Has `due` frames made and hands every ready one to `play`.
///
/// # Safety
/// The functions of `source` must be safe to call with its context.
unsafe fn frames(
    source: &NlSoundSource,
    due: u32,
    mut play: impl FnMut(&[i16]),
) -> Result<(), String> {
    for _ in 0..due {
        let mut reason = NlText::from("");
        // SAFETY: the caller vouches for the source.
        if !unsafe { (source.queue_frame)(source.context, &mut reason) } {
            // SAFETY: the source leaves a readable text behind.
            let reason = unsafe { reason.as_str() };
            return Err(reason.unwrap_or("sound frame failed").to_owned());
        }
    }
    let mut samples = vec![0; source.frame_samples];
    // SAFETY: as above; the buffer holds one frame.
    while unsafe { (source.take_frame)(source.context, samples.as_mut_ptr()) } {
        play(&samples);
    }
    Ok(())
}

impl Listener for Host {
    fn event(&self, gx2: &Shared, memory: &dyn Memory, event: Event) {
        let Some(action) = action(&gx2.borrow().state, event) else {
            return;
        };
        match action {
            Action::Draw {
                vertex_shader,
                pixel_shader,
            } => {
                let mut snapshot = self.snapshot.borrow_mut();
                snapshot.take(&gx2.borrow());
                let state = snapshot.draw_state();
                let shaders = (vertex_shader, pixel_shader);
                // SAFETY: the pointers lead into the snapshot, held until the
                // draw is done.
                unsafe { self.display.borrow_mut().draw(memory, &state, shaders) };
            }
            Action::ClearColor(args) => self.display.borrow_mut().clear_color(memory, args),
            Action::ClearDepth(args) => self.display.borrow_mut().clear_depth(memory, args),
            Action::CopySurface(args) => self.display.borrow_mut().copy_surface(memory, args),
            Action::ScanOut {
                color_buffer,
                screen,
                size,
            } => self
                .display
                .borrow_mut()
                .scan_out(memory, color_buffer, screen, size),
            Action::Swap => self.swap(gx2),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn fail(_: *mut c_void, reason: *mut NlText) -> bool {
        // SAFETY: the caller passes a place for the text.
        unsafe { reason.write("no frame".into()) };
        false
    }

    unsafe extern "C" fn take(taken: *mut c_void, _: *mut i16) -> bool {
        // SAFETY: the context is the test's counter.
        unsafe { *taken.cast::<u32>() += 1 };
        false
    }

    #[test]
    fn a_failed_sound_frame_takes_none() {
        let mut taken = 0u32;
        let source = NlSoundSource {
            context: (&raw mut taken).cast(),
            queue_frame: fail,
            take_frame: take,
            frame_samples: 2,
            rate: 48_000,
        };
        // SAFETY: both functions fit the context.
        let made = unsafe { frames(&source, 3, |_| {}) };
        assert_eq!(made, Err("no frame".to_owned()));
        assert_eq!(taken, 0);
    }
}
