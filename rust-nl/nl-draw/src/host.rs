//! Keeps the display told of the graphics library's events, and fed with sound.

use std::cell::RefCell;
use std::ffi::c_void;

use nl_guest::{Memory, NlText};
use nl_gx2::{Event, Listener, Shared};

use crate::display::Display;
use crate::events::{Action, Snapshot, action};

/// Where the TV's sound frames come from.
pub trait SoundSource {
    /// Mixes the next frame, or says why it could not.
    fn queue_frame(&self) -> Result<(), String>;
    /// Takes the oldest mixed frame into `samples`, if there is one.
    fn take_frame(&self, samples: &mut [i16]) -> bool;
    /// The samples of one frame.
    fn frame_samples(&self) -> usize;
    fn rate(&self) -> u32;
}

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

impl SoundSource for NlSoundSource {
    fn queue_frame(&self) -> Result<(), String> {
        let mut reason = NlText::from("");
        // SAFETY: the callbacks and their context outlive the bridge.
        if unsafe { (self.queue_frame)(self.context, &mut reason) } {
            return Ok(());
        }
        // SAFETY: the callback names a text that is still there.
        let reason = unsafe { reason.as_str() };
        Err(reason.unwrap_or("sound frame failed").to_owned())
    }

    fn take_frame(&self, samples: &mut [i16]) -> bool {
        // SAFETY: `samples` has room for a frame.
        unsafe { (self.take_frame)(self.context, samples.as_mut_ptr()) }
    }

    fn frame_samples(&self) -> usize {
        self.frame_samples
    }

    fn rate(&self) -> u32 {
        self.rate
    }
}

pub struct Host {
    pub display: RefCell<Display>,
    snapshot: RefCell<Snapshot>,
    sound: Option<Box<dyn SoundSource>>,
}

impl Host {
    pub fn new(display: Display, sound: Option<Box<dyn SoundSource>>) -> Self {
        Self {
            display: RefCell::new(display),
            snapshot: RefCell::default(),
            sound,
        }
    }

    /// Makes the frames due by now and plays all that are ready. A failure
    /// gives the reason and leaves the rest for later.
    pub fn play_sound(&self) -> Result<(), String> {
        let Some(source) = self.sound.as_deref() else {
            return Ok(());
        };
        let due = self.display.borrow_mut().sound.frames_due();
        frames(source, due, |samples| {
            self.display
                .borrow_mut()
                .renderer
                .audio
                .play(samples, source.rate());
        })
    }

    fn drain_invalidates(&self, gx2: &Shared) {
        let mut gx2 = gx2.borrow_mut();
        gx2.invalidates.clear();
        if gx2.texture_invalidates.is_empty() {
            return;
        }
        let mut display = self.display.borrow_mut();
        while let Some((address, size)) = gx2.texture_invalidates.pop_front() {
            display.renderer.invalidate_texture_range(address, size);
        }
    }

    fn swap(&self, gx2: &Shared) {
        self.drain_invalidates(gx2);
        self.display.borrow_mut().swap();
        if let Err(reason) = self.play_sound() {
            self.display.borrow_mut().skip(&reason);
        }
    }
}

/// Mixes the frames that are due and plays all that are mixed. A frame that
/// cannot be mixed ends it with nothing played.
fn frames(source: &dyn SoundSource, due: u32, mut play: impl FnMut(&[i16])) -> Result<(), String> {
    for _ in 0..due {
        source.queue_frame()?;
    }
    let mut samples = vec![0; source.frame_samples()];
    while source.take_frame(&mut samples) {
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
                self.drain_invalidates(gx2);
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
        let made = frames(&source, 3, |_| {});
        assert_eq!(made, Err("no frame".to_owned()));
        assert_eq!(taken, 0);
    }
}
