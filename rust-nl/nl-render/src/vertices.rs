//! Vertices that stay on the GPU from one frame to the next.

use crate::gpu::Gpu;
use crate::renderer::Renderer;
use crate::sdl::{self, Handle};

const KEPT_BYTES: usize = 64 << 20;
/// Past this the next frame starts with an empty buffer.
const FULL_BYTES: usize = KEPT_BYTES / 4 * 3;

pub struct KeptVertices {
    pub buffer: Handle,
    used: usize,
    /// Counts the buffers there have been. Places in an older one are void.
    pub generation: u64,
}

impl KeptVertices {
    pub fn new(gpu: Gpu) -> Result<Self, String> {
        Ok(Self {
            buffer: gpu.buffer(sdl::BUFFER_VERTEX, KEPT_BYTES as u32)?,
            used: 0,
            generation: 1,
        })
    }

    pub fn release(&self, gpu: Gpu) {
        unsafe { sdl::SDL_ReleaseGPUBuffer(gpu.device, self.buffer) };
    }
}

impl Renderer {
    /// Keeps `words` on the GPU and returns their place there, or nothing if
    /// there is no room in this frame.
    pub fn keep_vertices(&mut self, words: &[u32]) -> Option<u32> {
        let bytes = std::mem::size_of_val(words);
        let kept = &mut self.kept_vertices;
        if bytes == 0 || kept.used + bytes > KEPT_BYTES || !self.batch.room_for(bytes) {
            return None;
        }
        let place = kept.used as u32;
        self.batch.push_copy(words, kept.buffer, place);
        kept.used += bytes;
        Some(place)
    }

    pub fn kept_generation(&self) -> u64 {
        self.kept_vertices.generation
    }

    /// Between frames only: a draw's places must not change under it.
    pub(crate) fn renew_kept_vertices(&mut self) {
        if self.kept_vertices.used < FULL_BYTES || self.batch.has_copies() {
            return;
        }
        // With no memory for another, the draws bring their own vertices.
        if let Ok(mut fresh) = KeptVertices::new(self.gpu) {
            fresh.generation = self.kept_vertices.generation + 1;
            self.kept_vertices.release(self.gpu);
            self.kept_vertices = fresh;
        }
    }
}
