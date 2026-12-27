//! Snapshots of bound GX2 texture and sampler descriptors captured at bind
//! time, matching Latte register loads so later stack or heap reuse of the
//! caller's struct does not corrupt draws.

use crate::memory::{SAMPLER_BYTES, TEXTURE_BYTES};
use nl_guest::{Fault, Memory};

pub const TEXTURE_UNITS: usize = 32;
pub const SAMPLER_UNITS: usize = 18;
pub const TEXTURE_SNAPSHOT_BYTES: usize = TEXTURE_BYTES as usize;
pub const SAMPLER_SNAPSHOT_BYTES: usize = SAMPLER_BYTES as usize;

pub struct StageBindings {
    pixel_textures: [[u8; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
    vertex_textures: [[u8; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
    pixel_samplers: [[u8; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
    vertex_samplers: [[u8; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
}

impl Default for StageBindings {
    fn default() -> Self {
        Self::new()
    }
}

impl StageBindings {
    pub fn new() -> Self {
        Self {
            pixel_textures: [[0; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
            vertex_textures: [[0; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
            pixel_samplers: [[0; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
            vertex_samplers: [[0; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
        }
    }

    pub fn clear(&mut self) {
        self.pixel_textures.fill([0; TEXTURE_SNAPSHOT_BYTES]);
        self.vertex_textures.fill([0; TEXTURE_SNAPSHOT_BYTES]);
        self.pixel_samplers.fill([0; SAMPLER_SNAPSHOT_BYTES]);
        self.vertex_samplers.fill([0; SAMPLER_SNAPSHOT_BYTES]);
    }

    pub fn set_texture(
        &mut self,
        memory: &dyn Memory,
        pixel: bool,
        unit: usize,
        descriptor: u32,
    ) -> Result<(), Fault> {
        let slots = if pixel {
            &mut self.pixel_textures
        } else {
            &mut self.vertex_textures
        };
        if descriptor == 0 {
            slots[unit] = [0; TEXTURE_SNAPSHOT_BYTES];
            return Ok(());
        }
        memory.read(descriptor, &mut slots[unit])
    }

    pub fn set_sampler(
        &mut self,
        memory: &dyn Memory,
        pixel: bool,
        unit: usize,
        descriptor: u32,
    ) -> Result<(), Fault> {
        let slots = if pixel {
            &mut self.pixel_samplers
        } else {
            &mut self.vertex_samplers
        };
        if descriptor == 0 {
            slots[unit] = [0; SAMPLER_SNAPSHOT_BYTES];
            return Ok(());
        }
        memory.read(descriptor, &mut slots[unit])
    }

    pub fn texture_bytes(&self, pixel: bool) -> *const u8 {
        if pixel {
            self.pixel_textures.as_ptr().cast()
        } else {
            self.vertex_textures.as_ptr().cast()
        }
    }

    pub fn sampler_bytes(&self, pixel: bool) -> *const u8 {
        if pixel {
            self.pixel_samplers.as_ptr().cast()
        } else {
            self.vertex_samplers.as_ptr().cast()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn snapshots_survive_descriptor_overwrite() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut tex = [0u8; TEXTURE_SNAPSHOT_BYTES];
        tex[0..4].copy_from_slice(&1u32.to_be_bytes());
        tex[4..8].copy_from_slice(&64u32.to_be_bytes());
        ram.write(BASE, &tex).unwrap();

        let mut bindings = StageBindings::new();
        bindings.set_texture(&ram, true, 3, BASE).unwrap();

        let garbage = [0xAAu8; TEXTURE_SNAPSHOT_BYTES];
        ram.write(BASE, &garbage).unwrap();

        let snap = unsafe {
            std::slice::from_raw_parts(
                bindings.texture_bytes(true),
                TEXTURE_UNITS * TEXTURE_SNAPSHOT_BYTES,
            )
        };
        assert_eq!(
            &snap[3 * TEXTURE_SNAPSHOT_BYTES..4 * TEXTURE_SNAPSHOT_BYTES],
            &tex
        );

        bindings.set_texture(&ram, true, 3, 0).unwrap();
        let cleared = unsafe {
            std::slice::from_raw_parts(
                bindings.texture_bytes(true),
                TEXTURE_UNITS * TEXTURE_SNAPSHOT_BYTES,
            )
        };
        assert_eq!(
            &cleared[3 * TEXTURE_SNAPSHOT_BYTES..4 * TEXTURE_SNAPSHOT_BYTES],
            &[0u8; TEXTURE_SNAPSHOT_BYTES]
        );
    }
}
