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
pub const FRAMES_IN_FLIGHT: usize = 3;

struct Slot {
    staging: Handle,
    buffer: Handle,
    fence: Handle,
}

struct Copy {
    offset: u32,
    size: u32,
    buffer: Handle,
    place: u32,
}

pub struct Batch {
    gpu: Gpu,
    slots: Vec<Slot>,
    current: usize,
    capacity: usize,
    bytes: Vec<u8>,
    /// What the last submit sent, and how many there were.
    pub sent: Vec<u8>,
    pub submits: usize,
    /// Parts of the arena that go on to buffers of their own.
    copies: Vec<Copy>,
    draws: Handle,
    uploads: Handle,
    pass: Handle,
}

pub fn word_bytes(words: &[u32]) -> &[u8] {
    // Words have no padding and any alignment serves bytes.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
}

impl Batch {
    pub fn new(gpu: Gpu, capacity: usize) -> Result<Self, String> {
        let usage = sdl::BUFFER_VERTEX | sdl::BUFFER_INDEX | sdl::BUFFER_STORAGE_READ;
        let slots = (0..FRAMES_IN_FLIGHT)
            .map(|_| {
                Ok(Slot {
                    staging: gpu.transfer_buffer(sdl::TRANSFER_UPLOAD, capacity as u32)?,
                    buffer: gpu.buffer(usage, capacity as u32)?,
                    fence: null_mut(),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            gpu,
            slots,
            current: 0,
            capacity,
            bytes: Vec::new(),
            sent: Vec::new(),
            submits: 0,
            copies: Vec::new(),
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
        self.bytes.len() + bytes + ALIGNMENT <= self.capacity
    }

    /// Appends to the arena; the caller has checked `room_for` the lot.
    pub fn push(&mut self, data: &[u8]) -> u32 {
        let offset = self.bytes.len().next_multiple_of(ALIGNMENT);
        self.bytes.resize(offset, 0);
        self.bytes.extend_from_slice(data);
        offset as u32
    }

    /// Puts `words` at `place` in `buffer` ahead of the draws. The caller has
    /// checked `room_for` them.
    pub fn push_copy(&mut self, words: &[u32], buffer: Handle, place: u32) {
        let bytes = word_bytes(words);
        let offset = self.push(bytes);
        self.copies.push(Copy {
            offset,
            size: bytes.len() as u32,
            buffer,
            place,
        });
    }

    pub fn has_copies(&self) -> bool {
        !self.copies.is_empty()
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
            std::mem::swap(&mut self.bytes, &mut self.sent);
            self.bytes.clear();
            self.submits += 1;
            self.copies.clear();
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
        let whole = Copy {
            offset: 0,
            size: self.bytes.len() as u32,
            buffer: slot.buffer,
            place: 0,
        };
        unsafe {
            let pass = sdl::SDL_BeginGPUCopyPass(self.uploads);
            for copy in std::iter::once(&whole).chain(&self.copies) {
                let source = sdl::TransferBufferLocation {
                    transfer_buffer: slot.staging,
                    offset: copy.offset,
                };
                let destination = sdl::BufferRegion {
                    buffer: copy.buffer,
                    offset: copy.place,
                    size: copy.size,
                };
                sdl::SDL_UploadToGPUBuffer(pass, &source, &destination, false);
            }
            sdl::SDL_EndGPUCopyPass(pass);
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
