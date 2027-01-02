//! Keeps the display told of the graphics library's events, and fed with sound.

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nl_guest::Memory;
use nl_gx2::{Event, Listener, Shared};
use nl_input::Players;
use nl_render::{EarlyQueue, Slot, SurfaceKey};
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
    pending_inits: RefCell<PendingInits>,
}

const MAX_EARLY_COPY_PER_FRAME: usize = 1 << 20;
const MAX_EARLY_JOBS_PER_FRAME: usize = 4;
const MAX_PENDING_INITS: usize = 1024;

#[derive(Default)]
struct PendingInits {
    queue: VecDeque<NlSurface>,
    keys: HashSet<SurfaceKey>,
}

impl PendingInits {
    fn push(&mut self, surface: NlSurface) {
        if self.keys.len() >= MAX_PENDING_INITS {
            return;
        }
        let key = SurfaceKey::of(&surface);
        if self.keys.insert(key) {
            self.queue.push_back(surface);
        }
    }

    fn front(&self) -> Option<&NlSurface> {
        self.queue.front()
    }

    fn pop_front(&mut self) -> Option<NlSurface> {
        let surface = self.queue.pop_front()?;
        self.keys.remove(&SurfaceKey::of(&surface));
        Some(surface)
    }

    fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

/// What the display's thread says of its windows.
#[derive(Default)]
struct Windows {
    closed: AtomicBool,
    menu_open: AtomicBool,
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
            pending_inits: RefCell::new(PendingInits::default()),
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
                told.menu_open
                    .store(display.renderer.menu_open(), Ordering::Relaxed);
            });
            if !running {
                return false;
            }
        }
        !windows.closed.load(Ordering::Relaxed)
    }

    pub fn menu_open(&self) -> bool {
        self.windows.menu_open.load(Ordering::Relaxed)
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
        {
            let mut gx2 = gx2.borrow_mut();
            if gx2.texture_inits.is_empty() && pending.is_empty() {
                return;
            }
            for bytes in gx2.texture_inits.drain(..) {
                let Ok(surface) = NlSurface::from_guest(&bytes) else {
                    continue;
                };
                if surface.image_address == 0
                    || surface.image_size == 0
                    || surface.description.usage & (USE_COLOR_BUFFER | USE_DEPTH_BUFFER) != 0
                {
                    continue;
                }
                pending.push(surface);
            }
        }
        if pending.is_empty() {
            return;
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
            let key = SurfaceKey::of(&surface);
            match self.early.slot_for(&key, raw_bytes) {
                Slot::Known => {
                    pending.pop_front();
                    continue;
                }
                Slot::Wait => break,
                Slot::Ready => {}
            }
            pending.pop_front();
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

    #[test]
    fn pending_inits_deduplicates_and_is_bounded() {
        let mut pending = PendingInits::default();
        let make = |addr| NlSurface {
            description: nl_surface::NlSurfaceShape {
                dim: 1,
                width: 64,
                height: 64,
                depth: 1,
                mip_levels: 1,
                format: 0x1A,
                aa: 0,
                usage: 1,
                tile_mode: 1,
                swizzle: 0,
            },
            pitch: 64,
            image_size: 16_384,
            image_address: addr,
            mip_size: 0,
            mip_address: 0,
        };
        pending.push(make(0x1000));
        pending.push(make(0x1000));
        assert_eq!(pending.queue.len(), 1);
        for i in 1..=(MAX_PENDING_INITS as u32 + 20) {
            pending.push(make(0x1000 + i * 0x1000));
        }
        assert_eq!(pending.queue.len(), MAX_PENDING_INITS);
        assert_eq!(pending.keys.len(), MAX_PENDING_INITS);
        let first = pending.pop_front().unwrap();
        assert_eq!(first.image_address, 0x1000);
        assert_eq!(pending.keys.len(), MAX_PENDING_INITS - 1);
    }
}
