//! Snapshots of bound GX2 texture and sampler descriptors captured at bind
//! time, matching Latte register loads so later stack or heap reuse of the
//! caller's struct does not corrupt draws.

use std::collections::HashMap;

use crate::memory::{SAMPLER_BYTES, TEXTURE_BYTES};
use crate::state::RENDER_TARGET_COUNT;
use nl_guest::{Fault, Memory};
use nl_surface::SURFACE_BYTES;

pub const TEXTURE_UNITS: usize = 32;
pub const SAMPLER_UNITS: usize = 18;
pub const TEXTURE_SNAPSHOT_BYTES: usize = TEXTURE_BYTES as usize;
pub const SAMPLER_SNAPSHOT_BYTES: usize = SAMPLER_BYTES as usize;
/// A surface and the three view fields of a colour or depth buffer.
pub const TARGET_SNAPSHOT_BYTES: usize = SURFACE_BYTES + 12;

/// What is bound now.
#[derive(Clone)]
pub struct BindingState {
    pixel_textures: [[u8; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
    vertex_textures: [[u8; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
    pixel_samplers: [[u8; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
    vertex_samplers: [[u8; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
    color_targets: [Option<(u32, [u8; TARGET_SNAPSHOT_BYTES])>; RENDER_TARGET_COUNT],
    depth_target: Option<(u32, [u8; TARGET_SNAPSHOT_BYTES])>,
}

impl BindingState {
    fn new() -> Self {
        Self {
            pixel_textures: [[0; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
            vertex_textures: [[0; TEXTURE_SNAPSHOT_BYTES]; TEXTURE_UNITS],
            pixel_samplers: [[0; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
            vertex_samplers: [[0; SAMPLER_SNAPSHOT_BYTES]; SAMPLER_UNITS],
            color_targets: [None; RENDER_TARGET_COUNT],
            depth_target: None,
        }
    }

    fn clear(&mut self) {
        self.pixel_textures.fill([0; TEXTURE_SNAPSHOT_BYTES]);
        self.vertex_textures.fill([0; TEXTURE_SNAPSHOT_BYTES]);
        self.pixel_samplers.fill([0; SAMPLER_SNAPSHOT_BYTES]);
        self.vertex_samplers.fill([0; SAMPLER_SNAPSHOT_BYTES]);
        self.color_targets.fill(None);
        self.depth_target = None;
    }

    /// Snapshot of a colour buffer captured when it was set, if still bound at `address`.
    pub fn color_target_bytes(
        &self,
        target: usize,
        address: u32,
    ) -> Option<&[u8; TARGET_SNAPSHOT_BYTES]> {
        self.color_targets
            .get(target)?
            .as_ref()
            .filter(|(bound, _)| *bound == address)
            .map(|(_, bytes)| bytes)
    }

    /// Snapshot of the depth buffer captured when it was set, if still bound at `address`.
    pub fn depth_target_bytes(&self, address: u32) -> Option<&[u8; TARGET_SNAPSHOT_BYTES]> {
        self.depth_target
            .as_ref()
            .filter(|(bound, _)| *bound == address)
            .map(|(_, bytes)| bytes)
    }

    /// The texture descriptors bound to a stage, one after another.
    pub fn texture_bytes(&self, pixel: bool) -> &[u8] {
        if pixel {
            self.pixel_textures.as_flattened()
        } else {
            self.vertex_textures.as_flattened()
        }
    }

    /// The sampler descriptors bound to a stage, one after another.
    pub fn sampler_bytes(&self, pixel: bool) -> &[u8] {
        if pixel {
            self.pixel_samplers.as_flattened()
        } else {
            self.vertex_samplers.as_flattened()
        }
    }
}

pub struct StageBindings {
    current: BindingState,
    saved: HashMap<u32, BindingState>,
}

impl Default for StageBindings {
    fn default() -> Self {
        Self::new()
    }
}

impl StageBindings {
    pub fn new() -> Self {
        Self {
            current: BindingState::new(),
            saved: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.current.clear();
        self.saved.clear();
    }

    pub fn reset_current(&mut self) {
        self.current.clear();
    }

    pub fn save_context(&mut self, context: u32) {
        self.saved.insert(context, self.current.clone());
    }

    pub fn load_context(&mut self, context: u32) -> bool {
        if let Some(snapshot) = self.saved.get(&context) {
            self.current = snapshot.clone();
            true
        } else {
            false
        }
    }

    pub fn set_texture(
        &mut self,
        memory: &dyn Memory,
        pixel: bool,
        unit: usize,
        descriptor: u32,
    ) -> Result<(), Fault> {
        let slots = if pixel {
            &mut self.current.pixel_textures
        } else {
            &mut self.current.vertex_textures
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
            &mut self.current.pixel_samplers
        } else {
            &mut self.current.vertex_samplers
        };
        if descriptor == 0 {
            slots[unit] = [0; SAMPLER_SNAPSHOT_BYTES];
            return Ok(());
        }
        memory.read(descriptor, &mut slots[unit])
    }

    pub fn set_color_target(
        &mut self,
        memory: &dyn Memory,
        target: usize,
        address: u32,
    ) -> Result<(), Fault> {
        let slot = &mut self.current.color_targets[target];
        if address == 0 {
            *slot = None;
            return Ok(());
        }
        let mut bytes = [0; TARGET_SNAPSHOT_BYTES];
        memory.read(address, &mut bytes)?;
        *slot = Some((address, bytes));
        Ok(())
    }

    pub fn set_depth_target(&mut self, memory: &dyn Memory, address: u32) -> Result<(), Fault> {
        if address == 0 {
            self.current.depth_target = None;
            return Ok(());
        }
        let mut bytes = [0; TARGET_SNAPSHOT_BYTES];
        memory.read(address, &mut bytes)?;
        self.current.depth_target = Some((address, bytes));
        Ok(())
    }

    pub fn refresh_target(&mut self, memory: &dyn Memory, address: u32) {
        if address == 0 {
            return;
        }
        for (bound, bytes) in self.current.color_targets.iter_mut().flatten() {
            if *bound == address {
                let _ = memory.read(address, bytes);
            }
        }
        if let Some((bound, bytes)) = self.current.depth_target.as_mut()
            && *bound == address
        {
            let _ = memory.read(address, bytes);
        }
    }

    pub fn current(&self) -> &BindingState {
        &self.current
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

        let snap = &bindings.current.texture_bytes(true)[..TEXTURE_UNITS * TEXTURE_SNAPSHOT_BYTES];
        assert_eq!(
            &snap[3 * TEXTURE_SNAPSHOT_BYTES..4 * TEXTURE_SNAPSHOT_BYTES],
            &tex
        );

        bindings.set_texture(&ram, true, 3, 0).unwrap();
        let cleared =
            &bindings.current.texture_bytes(true)[..TEXTURE_UNITS * TEXTURE_SNAPSHOT_BYTES];
        assert_eq!(
            &cleared[3 * TEXTURE_SNAPSHOT_BYTES..4 * TEXTURE_SNAPSHOT_BYTES],
            &[0u8; TEXTURE_SNAPSHOT_BYTES]
        );
    }

    #[test]
    fn context_snapshots_save_reset_and_restore_bindings() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut tex_a = [0u8; TEXTURE_SNAPSHOT_BYTES];
        tex_a[0] = 0xAA;
        let mut tex_b = [0u8; TEXTURE_SNAPSHOT_BYTES];
        tex_b[0] = 0xBB;
        ram.write(BASE, &tex_a).unwrap();
        ram.write(BASE + 0x100, &tex_b).unwrap();

        let mut bindings = StageBindings::new();
        bindings.set_texture(&ram, true, 0, BASE).unwrap();
        bindings.save_context(1);

        bindings.reset_current();
        bindings.set_texture(&ram, true, 0, BASE + 0x100).unwrap();
        bindings.save_context(2);

        assert!(bindings.load_context(1));
        let snap1 = &bindings.current.texture_bytes(true)[..TEXTURE_SNAPSHOT_BYTES];
        assert_eq!(snap1[0], 0xAA);

        assert!(bindings.load_context(2));
        let snap2 = &bindings.current.texture_bytes(true)[..TEXTURE_SNAPSHOT_BYTES];
        assert_eq!(snap2[0], 0xBB);

        assert!(!bindings.load_context(99));
    }

    #[test]
    fn target_snapshots_survive_descriptor_overwrite() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut color = [0u8; TARGET_SNAPSHOT_BYTES];
        color[0..4].copy_from_slice(&1u32.to_be_bytes());
        color[4..8].copy_from_slice(&1280u32.to_be_bytes());
        let mut depth = [0u8; TARGET_SNAPSHOT_BYTES];
        depth[0..4].copy_from_slice(&1u32.to_be_bytes());
        depth[4..8].copy_from_slice(&720u32.to_be_bytes());
        ram.write(BASE, &color).unwrap();
        ram.write(BASE + 0x100, &depth).unwrap();

        let mut bindings = StageBindings::new();
        bindings.set_color_target(&ram, 2, BASE).unwrap();
        bindings.set_depth_target(&ram, BASE + 0x100).unwrap();

        ram.write(BASE, &[0xCC; TARGET_SNAPSHOT_BYTES]).unwrap();
        ram.write(BASE + 0x100, &[0xDD; TARGET_SNAPSHOT_BYTES])
            .unwrap();

        assert_eq!(bindings.current().color_target_bytes(2, BASE), Some(&color));
        assert_eq!(bindings.current().color_target_bytes(2, BASE + 4), None);
        assert_eq!(
            bindings.current().depth_target_bytes(BASE + 0x100),
            Some(&depth)
        );
        assert_eq!(bindings.current().depth_target_bytes(BASE), None);
    }
}
