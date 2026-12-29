//! Makes the pipelines of former runs on threads of their own, so that the
//! first draw with one does not wait for the graphics driver.

use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};

use crate::fast_hash::FastMap;
use crate::gpu::Gpu;
use crate::pipelines::{PipelineKey, build};
use crate::sdl::{self, Handle};

/// Few, so that the game keeps its share of the processor.
const THREADS: usize = 2;

pub struct Wanted {
    pub key: PipelineKey,
    pub vertex: Handle,
    pub pixel: Handle,
}

struct Made {
    key: PipelineKey,
    pipeline: Handle,
}

struct SharedGpu(Gpu);

// SAFETY: SDL makes pipelines on any thread, and the shaders and the device
// stay until the threads have ended.
unsafe impl Send for Wanted {}
unsafe impl Send for Made {}
unsafe impl Send for SharedGpu {}

type Queue = Arc<Mutex<VecDeque<Wanted>>>;

pub struct MadeAhead {
    queue: Queue,
    made: Receiver<Made>,
    threads: Vec<JoinHandle<()>>,
}

impl MadeAhead {
    pub fn start(gpu: Gpu, wanted: VecDeque<Wanted>) -> Self {
        let queue = Arc::new(Mutex::new(wanted));
        let (done, made) = channel();
        let threads = (0..THREADS).filter_map(|_| {
            let (gpu, queue, done) = (SharedGpu(gpu), queue.clone(), done.clone());
            let thread = Builder::new().name("pipelines".to_owned());
            thread.spawn(move || work(&gpu, &queue, &done)).ok()
        });
        Self {
            threads: threads.collect(),
            queue,
            made,
        }
    }

    /// Adds what is done by now. The draw may have made some itself.
    pub fn collect(&self, gpu: Gpu, pipelines: &mut FastMap<PipelineKey, Handle>) {
        for Made { key, pipeline } in self.made.try_iter() {
            match pipelines.entry(key) {
                Entry::Vacant(free) => {
                    free.insert(pipeline);
                }
                Entry::Occupied(_) => unsafe {
                    sdl::SDL_ReleaseGPUGraphicsPipeline(gpu.device, pipeline);
                },
            }
        }
    }

    /// Leaves the rest undone and waits for the threads.
    pub fn stop(&mut self) {
        lock(&self.queue).clear();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn lock(queue: &Queue) -> std::sync::MutexGuard<'_, VecDeque<Wanted>> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(gpu: &SharedGpu, queue: &Queue, done: &Sender<Made>) {
    unsafe { sdl::SDL_SetCurrentThreadPriority(sdl::THREAD_PRIORITY_LOW) };
    loop {
        let Some(wanted) = lock(queue).pop_front() else {
            return;
        };
        // One that the driver refuses is refused again when it is drawn with.
        if let Ok(pipeline) = build(gpu.0, &wanted.key, wanted.vertex, wanted.pixel) {
            let key = wanted.key;
            let _ = done.send(Made { key, pipeline });
        }
    }
}
