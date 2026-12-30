//! The console's sound library: it mixes the title's voices into short frames
//! for the host to play.

mod calls;
mod sound;
#[cfg(test)]
mod tests;
mod voice;

use std::cell::RefCell;
use std::rc::Rc;

use nl_guest::{Fault, Memory, NlConsole, NlLibrary};

use calls::SoundCalls;
use sound::Sound;

/// Samples in one frame, left and right in turn.
pub const NL_SOUND_FRAME_SAMPLES: usize = 288;
/// How many of them a second each side has.
pub const SOUND_RATE: u32 = 48_000;

/// The mixer, shared by the title's calls and the host.
#[derive(Default)]
pub struct NlSound(Rc<RefCell<Sound>>);

impl NlSound {
    pub fn library(&self) -> Box<dyn nl_guest::Library> {
        Box::new(SoundCalls(Rc::clone(&self.0)))
    }

    /// Mixes the next frame and asks the title for its changes.
    pub fn start_frame<C: Memory + nl_guest::Console>(&self, console: &mut C) -> Result<(), Fault> {
        self.0.borrow_mut().start_frame(console)
    }

    /// The oldest frame that the host has not played.
    pub fn take_frame(&self) -> Option<[i16; NL_SOUND_FRAME_SAMPLES]> {
        self.0.borrow_mut().take_frame()
    }

    /// True while the title is inside `AXUserBegin` .. `AXUserEnd`.
    pub fn is_protected(&self) -> bool {
        self.0.borrow().protection > 0
    }

    /// Mixes the voices for the final mix callback that gets `data`.
    pub fn before_callback(&self, memory: &mut dyn Memory, data: u32) -> Result<(), Fault> {
        self.0.borrow_mut().before_callback(memory, data)
    }

    /// Keeps the samples that the final mix callback for `data` has left.
    pub fn after_callback(&self, memory: &mut dyn Memory, data: u32) -> Result<(), Fault> {
        self.0.borrow_mut().after_callback(memory, data)
    }
}

/// Must be given back to `nl_sound_free`.
#[unsafe(no_mangle)]
pub extern "C" fn nl_sound_new() -> *mut NlSound {
    Box::into_raw(Box::new(NlSound(Rc::default())))
}

/// # Safety
/// `sound` must come from `nl_sound_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_free(sound: *mut NlSound) {
    if !sound.is_null() {
        // SAFETY: the caller hands back what `nl_sound_new` boxed.
        drop(unsafe { Box::from_raw(sound) });
    }
}

/// The calls of `snd_core`. They stay usable after `sound` is freed.
///
/// # Safety
/// `sound` must come from `nl_sound_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_library(sound: *const NlSound) -> *mut NlLibrary {
    // SAFETY: the caller vouches for the pointer.
    let shared = unsafe { &(*sound).0 };
    NlLibrary::export(vec![Box::new(SoundCalls(Rc::clone(shared)))])
}

/// Starts a frame: queues the title's callbacks for it. Like the functions
/// below, returns false if the title has to stop.
///
/// # Safety
/// `sound` must come from `nl_sound_new`, and the callbacks of `console` must
/// accept its `context`. The call must be on the thread the title runs on.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_start_frame(
    sound: *const NlSound,
    console: *const NlConsole,
) -> bool {
    // SAFETY: the caller vouches for both.
    unsafe { with(sound, console, Sound::start_frame) }
}

/// Mixes the voices for the final mix callback that gets `data`.
///
/// # Safety
/// As for `nl_sound_start_frame`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_before_callback(
    sound: *const NlSound,
    console: *const NlConsole,
    data: u32,
) -> bool {
    // SAFETY: the caller vouches for both.
    unsafe {
        with(sound, console, |sound, console| {
            sound.before_callback(console, data)
        })
    }
}

/// Keeps the samples that the final mix callback for `data` has left.
///
/// # Safety
/// As for `nl_sound_start_frame`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_after_callback(
    sound: *const NlSound,
    console: *const NlConsole,
    data: u32,
) -> bool {
    // SAFETY: the caller vouches for both.
    unsafe {
        with(sound, console, |sound, console| {
            sound.after_callback(console, data)
        })
    }
}

/// Adds the sound frames of one video frame to those that are due.
///
/// # Safety
/// `sound` must come from `nl_sound_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_video_frame(sound: *const NlSound) {
    // SAFETY: the caller vouches for the pointer.
    (unsafe { &(*sound).0 }).borrow_mut().video_frame();
}

/// Takes one due sound frame. Returns false if none is.
///
/// # Safety
/// `sound` must come from `nl_sound_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_take_due_frame(sound: *const NlSound) -> bool {
    // SAFETY: the caller vouches for the pointer.
    (unsafe { &(*sound).0 }).borrow_mut().take_due_frame()
}

/// Takes the oldest finished frame. Returns false if there is none.
///
/// # Safety
/// `sound` must come from `nl_sound_new` and `samples` must have room for
/// `NL_SOUND_FRAME_SAMPLES`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_sound_take_frame(sound: *const NlSound, samples: *mut i16) -> bool {
    // SAFETY: the caller vouches for the pointer.
    let Some(frame) = (unsafe { &(*sound).0 }).borrow_mut().take_frame() else {
        return false;
    };
    // SAFETY: the caller vouches for the room.
    unsafe { samples.cast::<[i16; NL_SOUND_FRAME_SAMPLES]>().write(frame) };
    true
}

/// # Safety
/// As for `nl_sound_start_frame`.
unsafe fn with(
    sound: *const NlSound,
    console: *const NlConsole,
    run: impl FnOnce(&mut Sound, &mut NlConsole) -> Result<(), Fault>,
) -> bool {
    // SAFETY: the caller vouches for both pointers.
    let (sound, mut console) = unsafe { (&(*sound).0, *console) };
    run(&mut sound.borrow_mut(), &mut console).is_ok()
}
