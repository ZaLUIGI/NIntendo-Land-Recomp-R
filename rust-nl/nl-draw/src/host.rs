//! Keeps the display told of the graphics library's events, and fed with sound.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nl_guest::Memory;
use nl_gx2::{Event, Listener, Shared};
use nl_input::Players;
use nl_render::{EarlyQueue, SurfaceKey};
use nl_surface::{NlSurface, USE_COLOR_BUFFER, USE_DEPTH_BUFFER};

use crate::capture::{Capture, Captured};
use crate::display::Display;
use crate::events::{Action, action};
use crate::pace::Pace;
use crate::sound::SoundClock;
use crate::worker::Worker;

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

pub struct Host {
    pub worker: Worker,
    pub input: Arc<Mutex<Players>>,
    /// Frames the game has finished.
    pub frames: Cell<u64>,
    /// None when the game runs as fast as it can.
    pace: Option<RefCell<Pace>>,
    clock: RefCell<SoundClock>,
    sound: Option<Box<dyn SoundSource>>,
    windows: Arc<Windows>,
    early: EarlyQueue,
    pending_inits: RefCell<VecDeque<NlSurface>>,
}

const MAX_EARLY_COPY_PER_FRAME: usize = 4 << 20;
const MAX_EARLY_JOBS_PER_FRAME: usize = 8;

/// What the display's thread says of its windows.
#[derive(Default)]
struct Windows {
    closed: AtomicBool,
    /// Set while the thread has yet to take the last events asked for.
    asked: AtomicBool,
}

impl Host {
    pub fn new(worker: Worker, sound: Option<Box<dyn SoundSource>>) -> Result<Self, String> {
        let (input, paced, early) = worker
            .ask(|display| {
                let renderer = &display.renderer;
                (
                    renderer.input.host.clone(),
                    renderer.between.is_some(),
                    renderer.early.queue(),
                )
            })
            .ok_or("the display's thread ended")?;
        Ok(Self {
            worker,
            input,
            frames: Cell::new(0),
            pace: paced.then(RefCell::default),
            clock: RefCell::new(SoundClock::start()),
            sound,
            windows: Arc::default(),
            early,
            pending_inits: RefCell::new(VecDeque::new()),
        })
    }

    /// Has the windows' events taken. False once a window was closed.
    pub fn pump_events(&self) -> bool {
        let windows = &self.windows;
        if !windows.asked.swap(true, Ordering::Relaxed) {
            let told = windows.clone();
            let running = self.worker.run(move |display, _| {
                told.asked.store(false, Ordering::Relaxed);
                if !display.take_events() {
                    told.closed.store(true, Ordering::Relaxed);
                }
            });
            if !running {
                return false;
            }
        }
        !windows.closed.load(Ordering::Relaxed)
    }

    /// Makes the frames due by now and plays all that are ready. A failure
    /// gives the reason and leaves the rest for later.
    pub fn play_sound(&self) -> Result<(), String> {
        let Some(source) = self.sound.as_deref() else {
            return Ok(());
        };
        let due = self.clock.borrow_mut().frames_due();
        let rate = source.rate();
        frames(source, due, |samples| {
            let samples = samples.to_vec();
            self.worker
                .run(move |display, _| display.renderer.audio.play(&samples, rate));
        })
    }

    fn drain_invalidates(&self, gx2: &Shared) {
        let mut gx2 = gx2.borrow_mut();
        gx2.invalidates.clear();
        if gx2.texture_invalidates.is_empty() {
            return;
        }
        let ranges = std::mem::take(&mut gx2.texture_invalidates);
        self.worker.run(move |display, _| {
            for (address, size) in ranges {
                display.renderer.invalidate_texture_range(address, size);
            }
        });
    }

    fn drain_texture_inits(&self, gx2: &Shared, memory: &dyn Memory) {
        let mut pending = self.pending_inits.borrow_mut();
        for bytes in gx2.borrow_mut().texture_inits.drain(..) {
            let Ok(surface) = NlSurface::from_guest(&bytes) else {
                continue;
            };
            if surface.image_address == 0
                || surface.image_size == 0
                || surface.description.usage & (USE_COLOR_BUFFER | USE_DEPTH_BUFFER) != 0
            {
                continue;
            }
            pending.push_back(surface);
        }
        let mut copied = 0usize;
        let mut sent = 0usize;
        while sent < MAX_EARLY_JOBS_PER_FRAME && copied < MAX_EARLY_COPY_PER_FRAME {
            let Some(&surface) = pending.front() else {
                break;
            };
            let mip_size = if surface.mip_address == 0 {
                0
            } else {
                surface.mip_size as usize
            };
            let raw_bytes = surface.image_size as usize + mip_size;
            if raw_bytes == 0 || raw_bytes > self.early.max_raw_bytes() {
                pending.pop_front();
                self.early.note_skipped();
                continue;
            }
            if !self.early.can_fit(raw_bytes) {
                break;
            }
            pending.pop_front();
            let key = SurfaceKey::of(&surface);
            if self.early.has_key(&key) {
                continue;
            }
            let mut image = vec![0u8; surface.image_size as usize];
            if memory.read(surface.image_address, &mut image).is_err() {
                continue;
            }
            let mut mips = vec![0u8; mip_size];
            if mip_size != 0 && memory.read(surface.mip_start(), &mut mips).is_err() {
                continue;
            }
            if self.early.enqueue(surface, image, mips) {
                copied += raw_bytes;
                sent += 1;
            }
        }
    }

    fn swap(&self, gx2: &Shared, memory: &dyn Memory) {
        self.drain_invalidates(gx2);
        self.drain_texture_inits(gx2, memory);
        self.early.drop_stale();
        let refreshes = gx2.borrow().state.swap_interval;
        if let Some(pace) = &self.pace {
            pace.borrow_mut().wait(refreshes);
        }
        self.worker.run(move |display, _| display.swap(refreshes));
        self.frames.set(self.frames.get() + 1);
        if let Err(reason) = self.play_sound() {
            self.worker.run(move |display, _| display.skip(&reason));
        }
    }

    /// `targets` are the addresses of the descriptions `work` reads.
    fn with_targets<const N: usize>(
        &self,
        memory: &dyn Memory,
        targets: [u32; N],
        work: impl FnOnce(&mut Display, &dyn Memory) + Send + 'static,
    ) {
        let capture = Capture::of(memory, targets);
        self.worker.run(move |display, memory| {
            work(display, &Captured::new(&capture, memory));
        });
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
                let shaders = (vertex_shader, pixel_shader);
                self.worker.draw(&mut gx2.borrow_mut(), memory, shaders);
            }
            Action::ClearColor(args) => {
                self.with_targets(memory, [args[0]], move |display, memory| {
                    display.clear_color(memory, args);
                });
            }
            Action::ClearDepth(args) => {
                self.with_targets(memory, [args[0]], move |display, memory| {
                    display.clear_depth(memory, args);
                });
            }
            Action::CopySurface(args) => {
                self.with_targets(memory, [args[0], args[3]], move |display, memory| {
                    display.copy_surface(memory, args);
                });
            }
            Action::ScanOut {
                color_buffer,
                screen,
                size,
            } => self.with_targets(memory, [color_buffer], move |display, memory| {
                display.scan_out(memory, color_buffer, screen, size);
            }),
            Action::Swap => self.swap(gx2, memory),
        }
    }

    fn finish(&self) {
        self.worker.ask(|_| ());
    }

    fn stamp(&self, address: u32, cycle: u64) -> bool {
        self.worker.run(move |_, memory| {
            // The call wrote there, so it is writable.
            let _ = memory.write(address, &cycle.to_be_bytes());
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cannot mix a frame, and counts the frames asked of it.
    #[derive(Default)]
    struct Broken(Cell<u32>);

    impl SoundSource for Broken {
        fn queue_frame(&self) -> Result<(), String> {
            Err("no frame".to_owned())
        }

        fn take_frame(&self, _: &mut [i16]) -> bool {
            self.0.set(self.0.get() + 1);
            false
        }

        fn frame_samples(&self) -> usize {
            2
        }

        fn rate(&self) -> u32 {
            48_000
        }
    }

    #[test]
    fn a_failed_sound_frame_takes_none() {
        let source = Broken::default();
        let made = frames(&source, 3, |_| {});
        assert_eq!(made, Err("no frame".to_owned()));
        assert_eq!(source.0.get(), 0);
    }
}
