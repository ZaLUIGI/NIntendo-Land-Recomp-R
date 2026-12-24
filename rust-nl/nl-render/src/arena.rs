//! The frame's command buffers, and the memory its vertices, indices and
//! uniform blocks travel through.
//!
//! Uploads go to a command buffer of their own, submitted ahead of the draws,
//! so that nothing uploaded has to interrupt a render pass.

use crate::gpu::{Gpu, last_error};
use crate::sdl::{self, Handle};
use std::ptr::null_mut;

pub const ARENA_BYTES: usize = 32 << 20;
const ALIGNMENT: usize = 16;
const FRAMES_IN_FLIGHT: usize = 3;

struct Slot {
    staging: Handle,
    buffer: Handle,
    fence: Handle,
}

pub struct Batch {
    gpu: Gpu,
    slots: Vec<Slot>,
    current: usize,
    bytes: Vec<u8>,
    draws: Handle,
    uploads: Handle,
    pass: Handle,
}

impl Batch {
    pub fn new(gpu: Gpu) -> Result<Self, String> {
        let usage = sdl::BUFFER_VERTEX | sdl::BUFFER_INDEX | sdl::BUFFER_STORAGE_READ;
        let slots = (0..FRAMES_IN_FLIGHT)
            .map(|_| {
                Ok(Slot {
                    staging: gpu.transfer_buffer(sdl::TRANSFER_UPLOAD, ARENA_BYTES as u32)?,
                    buffer: gpu.buffer(usage, ARENA_BYTES as u32)?,
                    fence: null_mut(),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            gpu,
            slots,
            current: 0,
            bytes: Vec::new(),
            draws: null_mut(),
            uploads: null_mut(),
            pass: null_mut(),
        })
    }

    /// The buffer that `push` returns offsets into.
    pub fn buffer(&self) -> Handle {
        self.slots[self.current].buffer
    }

    pub fn room_for(&self, bytes: usize) -> bool {
        self.bytes.len() + bytes + ALIGNMENT <= ARENA_BYTES
    }

    /// Appends to the arena; the caller has checked `room_for` the lot.
    pub fn push(&mut self, data: &[u8]) -> u32 {
        let offset = self.bytes.len().next_multiple_of(ALIGNMENT);
        self.bytes.resize(offset, 0);
        self.bytes.extend_from_slice(data);
        offset as u32
    }

    fn begin(&mut self) {
        if !self.draws.is_null() {
            return;
        }
        let slot = &mut self.slots[self.current];
        unsafe {
            if !slot.fence.is_null() {
                sdl::SDL_WaitForGPUFences(self.gpu.device, true, &slot.fence, 1);
                sdl::SDL_ReleaseGPUFence(self.gpu.device, slot.fence);
                slot.fence = null_mut();
            }
            self.uploads = sdl::SDL_AcquireGPUCommandBuffer(self.gpu.device);
            self.draws = sdl::SDL_AcquireGPUCommandBuffer(self.gpu.device);
        }
    }

    /// The command buffer of passes and copies.
    pub fn commands(&mut self) -> Handle {
        self.begin();
        self.draws
    }

    /// The command buffer that runs before all of those.
    pub fn uploads(&mut self) -> Handle {
        self.begin();
        self.uploads
    }

    pub fn pass(&self) -> Handle {
        self.pass
    }

    pub fn set_pass(&mut self, pass: Handle) {
        self.pass = pass;
    }

    pub fn end_pass(&mut self) {
        if !self.pass.is_null() {
            unsafe { sdl::SDL_EndGPURenderPass(self.pass) };
            self.pass = null_mut();
        }
    }

    /// Sends everything recorded; with `wait` it has run on return.
    pub fn submit(&mut self, wait: bool) {
        self.end_pass();
        if !self.draws.is_null() {
            if let Err(error) = self.upload_arena() {
                eprintln!("renderer: upload failed: {error}");
            }
            let slot = &mut self.slots[self.current];
            unsafe {
                sdl::SDL_SubmitGPUCommandBuffer(self.uploads);
                slot.fence = sdl::SDL_SubmitGPUCommandBufferAndAcquireFence(self.draws);
                if slot.fence.is_null() {
                    eprintln!("renderer: submit failed: {}", last_error());
                }
            }
            self.draws = null_mut();
            self.uploads = null_mut();
            self.bytes.clear();
            self.current = (self.current + 1) % self.slots.len();
        }
        if wait {
            unsafe { sdl::SDL_WaitForGPUIdle(self.gpu.device) };
        }
    }

    fn upload_arena(&mut self) -> Result<(), String> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        let slot = &self.slots[self.current];
        self.gpu.write(slot.staging, &self.bytes)?;
        let source = sdl::TransferBufferLocation {
            transfer_buffer: slot.staging,
            offset: 0,
        };
        let destination = sdl::BufferRegion {
            buffer: slot.buffer,
            offset: 0,
            size: self.bytes.len() as u32,
        };
        unsafe {
            let copy = sdl::SDL_BeginGPUCopyPass(self.uploads);
            sdl::SDL_UploadToGPUBuffer(copy, &source, &destination, false);
            sdl::SDL_EndGPUCopyPass(copy);
        }
        Ok(())
    }

    pub fn release(&mut self) {
        self.submit(true);
        for slot in &self.slots {
            unsafe {
                if !slot.fence.is_null() {
                    sdl::SDL_ReleaseGPUFence(self.gpu.device, slot.fence);
                }
                sdl::SDL_ReleaseGPUTransferBuffer(self.gpu.device, slot.staging);
                sdl::SDL_ReleaseGPUBuffer(self.gpu.device, slot.buffer);
            }
        }
    }
}
