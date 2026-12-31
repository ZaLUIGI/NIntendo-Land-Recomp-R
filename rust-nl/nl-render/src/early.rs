//! Decodes textures ahead of their first draw on one low-priority thread.

use crate::signed_blocks::unpack_texture;
use crate::textures::hash_bytes;
use nl_surface::{NlSurface, Texture, decode};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

pub const MAX_FINISHED_BYTES: usize = 32 << 20;
pub const MAX_TOTAL_BYTES: usize = 40 << 20;
pub const MAX_RAW_BYTES: usize = MAX_TOTAL_BYTES - MAX_FINISHED_BYTES;
const STALE_AFTER: Duration = Duration::from_secs(20);

/// Every surface field that decoding and unpacking depend on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SurfaceKey {
    pub image: u32,
    pub mips: u32,
    pub image_size: u32,
    pub mip_size: u32,
    pub dim: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_levels: u32,
    pub format: u32,
    pub aa: u32,
    pub usage: u32,
    pub tile_mode: u32,
    pub swizzle: u32,
    pub pitch: u32,
}

impl SurfaceKey {
    pub fn of(surface: &NlSurface) -> Self {
        let shape = &surface.description;
        Self {
            image: surface.image_address,
            mips: surface.mip_address,
            image_size: surface.image_size,
            mip_size: surface.mip_size,
            dim: shape.dim,
            width: shape.width,
            height: shape.height,
            depth: shape.depth,
            mip_levels: shape.mip_levels,
            format: shape.format,
            aa: shape.aa,
            usage: shape.usage,
            tile_mode: shape.tile_mode,
            swizzle: shape.swizzle,
            pitch: surface.pitch,
        }
    }

    fn overlaps(&self, start: u64, end: u64) -> bool {
        let img = u64::from(self.image);
        let img_hit = img < end && img + u64::from(self.image_size) > start;
        let mips = u64::from(self.mips);
        let mip_hit = mips != 0 && mips < end && mips + u64::from(self.mip_size) > start;
        img_hit || mip_hit
    }
}

pub struct DecodedTexture {
    pub texture: Texture,
    /// Set when signed BC4/BC5 levels were already unpacked on the worker thread.
    pub gpu_format: Option<i32>,
}

struct Job {
    key: SurfaceKey,
    surface: NlSurface,
    image: Vec<u8>,
    mips: Vec<u8>,
    raw_bytes: usize,
}

struct Ready {
    hash: u64,
    decoded: DecodedTexture,
    bytes: usize,
    created: Instant,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    pub used: u64,
    pub wrong: u64,
    pub dropped: u64,
    pub skipped: u64,
}

#[derive(Default)]
struct Shared {
    pending: VecDeque<Job>,
    ready: HashMap<SurfaceKey, Ready>,
    already_cached: HashSet<SurfaceKey>,
    target_addrs: HashSet<u32>,
    pending_bytes: usize,
    finished_bytes: usize,
    stats: Stats,
    shutdown: bool,
}

impl Shared {
    fn drop_stale(&mut self, now: Instant) {
        let mut dropped = 0u64;
        let mut freed = 0usize;
        self.ready.retain(|_, entry| {
            let stale = now.saturating_duration_since(entry.created) >= STALE_AFTER;
            if stale {
                dropped += 1;
                freed += entry.bytes;
            }
            !stale
        });
        self.finished_bytes -= freed;
        self.stats.dropped += dropped;
    }

    fn remove_overlapping(&mut self, start: u64, end: u64) {
        let mut dropped = 0u64;
        let mut freed = 0usize;
        self.pending.retain(|job| {
            if job.key.overlaps(start, end) {
                self.pending_bytes -= job.raw_bytes;
                dropped += 1;
                false
            } else {
                true
            }
        });
        self.ready.retain(|key, entry| {
            if key.overlaps(start, end) {
                freed += entry.bytes;
                dropped += 1;
                false
            } else {
                true
            }
        });
        self.already_cached.retain(|key| !key.overlaps(start, end));
        self.finished_bytes -= freed;
        self.stats.dropped += dropped;
    }

    fn has_key(&self, key: &SurfaceKey) -> bool {
        self.target_addrs.contains(&key.image)
            || self.already_cached.contains(key)
            || self.ready.contains_key(key)
            || self.pending.iter().any(|job| &job.key == key)
    }
}

struct State {
    lock: Mutex<Shared>,
    wake: Condvar,
}

/// Producer handle kept by the game thread.
#[derive(Clone)]
pub struct EarlyQueue {
    state: Arc<State>,
}

impl EarlyQueue {
    pub fn max_raw_bytes(&self) -> usize {
        MAX_RAW_BYTES
    }

    pub fn can_fit(&self, raw_bytes: usize) -> bool {
        let state = self.state.lock.lock().unwrap();
        raw_bytes > 0
            && raw_bytes <= MAX_RAW_BYTES
            && state.pending_bytes + raw_bytes <= MAX_RAW_BYTES
            && state.pending_bytes + state.finished_bytes + raw_bytes <= MAX_TOTAL_BYTES
    }

    pub fn has_key(&self, key: &SurfaceKey) -> bool {
        self.state.lock.lock().unwrap().has_key(key)
    }

    pub fn note_skipped(&self) {
        self.state.lock.lock().unwrap().stats.skipped += 1;
    }

    pub fn drop_stale(&self) {
        let mut state = self.state.lock.lock().unwrap();
        state.drop_stale(Instant::now());
        self.state.wake.notify_all();
    }

    /// Queues a private copy of a surface's raw bytes if within budget.
    pub fn enqueue(&self, surface: NlSurface, image: Vec<u8>, mips: Vec<u8>) -> bool {
        let raw_bytes = image.len() + mips.len();
        let key = SurfaceKey::of(&surface);
        let mut state = self.state.lock.lock().unwrap();
        state.drop_stale(Instant::now());
        if state.shutdown
            || raw_bytes == 0
            || raw_bytes > MAX_RAW_BYTES
            || state.pending_bytes + raw_bytes > MAX_RAW_BYTES
            || state.pending_bytes + state.finished_bytes + raw_bytes > MAX_TOTAL_BYTES
        {
            return false;
        }
        if state.has_key(&key) {
            return true;
        }
        state.pending_bytes += raw_bytes;
        state.pending.push_back(Job {
            key,
            surface,
            image,
            mips,
            raw_bytes,
        });
        self.state.wake.notify_all();
        true
    }
}

/// Owns the single low-priority decode thread and joins it on drop.
pub struct EarlyTextures {
    state: Arc<State>,
    thread: Option<JoinHandle<()>>,
}

impl Default for EarlyTextures {
    fn default() -> Self {
        Self::new()
    }
}

impl EarlyTextures {
    pub fn new() -> Self {
        let state = Arc::new(State {
            lock: Mutex::new(Shared::default()),
            wake: Condvar::new(),
        });
        let worker_state = state.clone();
        let thread = Builder::new()
            .name("early-tex".to_owned())
            .spawn(move || run(worker_state))
            .ok();
        Self { state, thread }
    }

    pub fn queue(&self) -> EarlyQueue {
        EarlyQueue {
            state: self.state.clone(),
        }
    }

    pub fn take(&self, key: &SurfaceKey, live_hash: u64) -> Option<DecodedTexture> {
        let mut state = self.state.lock.lock().unwrap();
        let entry = state.ready.remove(key)?;
        state.finished_bytes -= entry.bytes;
        self.state.wake.notify_all();
        if entry.hash == live_hash {
            state.stats.used += 1;
            Some(entry.decoded)
        } else {
            state.stats.wrong += 1;
            None
        }
    }

    pub fn pop_ready(&self) -> Option<(SurfaceKey, u64, DecodedTexture, usize)> {
        let mut state = self.state.lock.lock().unwrap();
        let key = *state.ready.keys().next()?;
        let entry = state.ready.remove(&key)?;
        state.finished_bytes -= entry.bytes;
        self.state.wake.notify_all();
        Some((key, entry.hash, entry.decoded, entry.bytes))
    }

    pub fn record_used(&self) {
        self.state.lock.lock().unwrap().stats.used += 1;
    }

    pub fn record_wrong(&self) {
        self.state.lock.lock().unwrap().stats.wrong += 1;
    }

    pub fn record_dropped(&self) {
        self.state.lock.lock().unwrap().stats.dropped += 1;
    }

    pub fn mark_cached(&self, key: SurfaceKey) {
        self.state.lock.lock().unwrap().already_cached.insert(key);
    }

    pub fn mark_target(&self, address: u32) {
        self.state.lock.lock().unwrap().target_addrs.insert(address);
    }

    pub fn unmark_target(&self, address: u32) {
        self.state
            .lock
            .lock()
            .unwrap()
            .target_addrs
            .remove(&address);
    }

    pub fn invalidate_range(&self, address: u32, size: u32) {
        if size == 0 {
            return;
        }
        let start = u64::from(address);
        let end = start + u64::from(size);
        let mut state = self.state.lock.lock().unwrap();
        state.remove_overlapping(start, end);
        self.state.wake.notify_all();
    }

    #[cfg(test)]
    fn wait_idle(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let done = {
                let state = self.state.lock.lock().unwrap();
                state.pending.is_empty() && state.pending_bytes == 0
            };
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[cfg(test)]
    fn stats(&self) -> Stats {
        self.state.lock.lock().unwrap().stats
    }

    #[cfg(test)]
    fn usage(&self) -> (usize, usize) {
        let state = self.state.lock.lock().unwrap();
        (state.pending_bytes, state.finished_bytes)
    }
}

impl Drop for EarlyTextures {
    fn drop(&mut self) {
        let stats = {
            let mut state = self.state.lock.lock().unwrap();
            state.shutdown = true;
            self.state.wake.notify_all();
            state.stats
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if stats.used + stats.wrong + stats.dropped + stats.skipped > 0 {
            eprintln!(
                "early textures: used={} wrong={} dropped={} skipped={}",
                stats.used, stats.wrong, stats.dropped, stats.skipped
            );
        }
    }
}

fn texture_bytes(texture: &Texture) -> usize {
    texture.levels.iter().map(|level| level.data.len()).sum()
}

#[cfg(windows)]
fn lower_thread_priority() {
    unsafe extern "system" {
        fn GetCurrentThread() -> usize;
        fn SetThreadPriority(thread: usize, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
fn lower_thread_priority() {}

fn run(shared: Arc<State>) {
    lower_thread_priority();
    loop {
        let job = {
            let mut state = shared.lock.lock().unwrap();
            loop {
                state.drop_stale(Instant::now());
                if state.shutdown {
                    return;
                }
                if let Some(job) = state.pending.pop_front() {
                    break job;
                }
                let (next, _) = shared
                    .wake
                    .wait_timeout(state, Duration::from_secs(5))
                    .unwrap();
                state = next;
            }
        };

        let hash = hash_bytes(hash_bytes(0, &job.image), &job.mips);
        let decoded = decode(&job.surface, &job.image, &job.mips).map(|mut texture| {
            let gpu_format = unpack_texture(&mut texture);
            let bytes = texture_bytes(&texture);
            (
                DecodedTexture {
                    texture,
                    gpu_format,
                },
                bytes,
            )
        });
        // Drop the raw copy before waiting for room in the finished cache.
        let (key, raw_bytes) = (job.key, job.raw_bytes);
        drop(job);

        let mut state = shared.lock.lock().unwrap();
        state.pending_bytes -= raw_bytes;
        let Ok((decoded, entry_bytes)) = decoded else {
            state.stats.skipped += 1;
            shared.wake.notify_all();
            continue;
        };
        if entry_bytes > MAX_FINISHED_BYTES {
            state.stats.skipped += 1;
            shared.wake.notify_all();
            continue;
        }
        while !state.shutdown && state.finished_bytes + entry_bytes > MAX_FINISHED_BYTES {
            state.drop_stale(Instant::now());
            if state.finished_bytes + entry_bytes <= MAX_FINISHED_BYTES {
                break;
            }
            shared.wake.notify_all();
            let (next, _) = shared
                .wake
                .wait_timeout(state, Duration::from_secs(5))
                .unwrap();
            state = next;
        }
        if state.shutdown {
            return;
        }
        if let Some(old) = state.ready.remove(&key) {
            state.finished_bytes -= old.bytes;
            state.stats.dropped += 1;
        }
        state.finished_bytes += entry_bytes;
        state.ready.insert(
            key,
            Ready {
                hash,
                decoded,
                bytes: entry_bytes,
                created: Instant::now(),
            },
        );
        shared.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_surface::NlSurfaceShape;

    fn linear_surface(addr: u32, width: u32, height: u32) -> (NlSurface, Vec<u8>) {
        let pitch = width.max(64);
        let image_size = pitch * height * 4;
        let surface = NlSurface {
            description: NlSurfaceShape {
                dim: 1,
                width,
                height,
                depth: 1,
                mip_levels: 1,
                format: 0x1A,
                aa: 0,
                usage: 1,
                tile_mode: 1,
                swizzle: 0,
            },
            pitch,
            image_size,
            image_address: addr,
            mip_size: 0,
            mip_address: 0,
        };
        let bytes = vec![0x5Au8; image_size as usize];
        (surface, bytes)
    }

    #[test]
    fn a_result_that_fits_is_used() {
        let early = EarlyTextures::new();
        let (surface, bytes) = linear_surface(0x1000, 64, 64);
        let key = SurfaceKey::of(&surface);
        let expected_hash = hash_bytes(hash_bytes(0, &bytes), &[]);
        assert!(early.queue().enqueue(surface, bytes, Vec::new()));
        early.wait_idle();

        let decoded = early.take(&key, expected_hash).expect("ready texture");
        assert_eq!(decoded.texture.levels[0].width, 64);
        assert_eq!(decoded.gpu_format, None);
        assert_eq!(early.stats().used, 1);
    }

    #[test]
    fn a_changed_texture_is_decoded_again() {
        let early = EarlyTextures::new();
        let (surface, bytes) = linear_surface(0x2000, 64, 64);
        let key = SurfaceKey::of(&surface);
        let mut changed = bytes.clone();
        changed[10] ^= 1;
        let changed_hash = hash_bytes(hash_bytes(0, &changed), &[]);
        assert!(early.queue().enqueue(surface, bytes, Vec::new()));
        early.wait_idle();

        assert!(early.take(&key, changed_hash).is_none());
        assert_eq!(early.stats().wrong, 1);
        assert_eq!(early.stats().used, 0);
    }

    #[test]
    fn the_memory_limit_holds() {
        let early = EarlyTextures::new();
        let queue = early.queue();
        // Each 1024x1024 RGBA8 surface is 4 MiB raw and 4 MiB decoded.
        for i in 0..12u32 {
            let (surface, bytes) = linear_surface(0x1000_0000 + i * 0x0100_0000, 1024, 1024);
            let deadline = Instant::now() + Duration::from_secs(2);
            while !queue.enqueue(surface, bytes.clone(), Vec::new()) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            let (pending, finished) = early.usage();
            assert!(finished <= MAX_FINISHED_BYTES);
            assert!(pending + finished <= MAX_TOTAL_BYTES);
        }
        let (pending, finished) = early.usage();
        assert!(finished <= MAX_FINISHED_BYTES);
        assert!(pending + finished <= MAX_TOTAL_BYTES);
    }

    #[test]
    fn closing_with_work_left_does_not_hang() {
        let early = EarlyTextures::new();
        let queue = early.queue();
        for i in 0..11u32 {
            let (surface, bytes) = linear_surface(0x2000_0000 + i * 0x0100_0000, 1024, 1024);
            let _ = queue.enqueue(surface, bytes, Vec::new());
        }
        let start = Instant::now();
        drop(early);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
