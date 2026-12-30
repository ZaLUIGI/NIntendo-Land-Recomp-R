//! The registers and bindings of the shader stages on the display's thread,
//! which follow the game's by what it writes between draws.

use nl_gx2::{
    BindingState, Gx2, SAMPLER_SNAPSHOT_BYTES, StageWritten, TEXTURE_SNAPSHOT_BYTES, Written,
};

use crate::state::{SAMPLER_UNITS, TEXTURE_UNITS};

const REGISTERS: usize = 1024;

/// One stage as the last draw left it.
pub struct StageCopy {
    pub registers: Box<[u32]>,
    pub textures: Box<[u8]>,
    pub samplers: Box<[u8]>,
}

impl Default for StageCopy {
    fn default() -> Self {
        Self {
            registers: vec![0; REGISTERS].into(),
            textures: vec![0; TEXTURE_UNITS * TEXTURE_SNAPSHOT_BYTES].into(),
            samplers: vec![0; SAMPLER_UNITS * SAMPLER_SNAPSHOT_BYTES].into(),
        }
    }
}

#[derive(Default)]
pub struct StageCopies {
    pub vertex: StageCopy,
    pub pixel: StageCopy,
}

/// What the game wrote for one stage since the draw before.
struct StageChanges {
    written: StageWritten,
    registers: Vec<u32>,
    /// The descriptors of the written units, one after another.
    textures: Vec<u8>,
    samplers: Vec<u8>,
}

impl Default for StageChanges {
    fn default() -> Self {
        Self {
            written: StageWritten::NOTHING,
            registers: Vec::new(),
            textures: Vec::new(),
            samplers: Vec::new(),
        }
    }
}

fn units(mut written: u32) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let unit = written.trailing_zeros();
        written &= written.wrapping_sub(1);
        (unit < u32::BITS).then_some(unit as usize)
    })
}

fn gather(from: &[u8], size: usize, written: u32, into: &mut Vec<u8>) {
    into.clear();
    for unit in units(written) {
        into.extend_from_slice(&from[unit * size..][..size]);
    }
}

fn scatter(from: &[u8], size: usize, written: u32, into: &mut [u8]) {
    for (unit, descriptor) in units(written).zip(from.chunks_exact(size)) {
        into[unit * size..][..size].copy_from_slice(descriptor);
    }
}

impl StageChanges {
    fn set(
        &mut self,
        written: StageWritten,
        registers: &[u32],
        bindings: &BindingState,
        pixel: bool,
    ) {
        self.registers.clear();
        self.registers
            .extend_from_slice(&registers[written.registers.clone()]);
        gather(
            bindings.texture_bytes(pixel),
            TEXTURE_SNAPSHOT_BYTES,
            written.textures,
            &mut self.textures,
        );
        gather(
            bindings.sampler_bytes(pixel),
            SAMPLER_SNAPSHOT_BYTES,
            written.samplers,
            &mut self.samplers,
        );
        self.written = written;
    }

    fn apply(&self, copy: &mut StageCopy) {
        let written = &self.written;
        copy.registers[written.registers.clone()].copy_from_slice(&self.registers);
        scatter(
            &self.textures,
            TEXTURE_SNAPSHOT_BYTES,
            written.textures,
            &mut copy.textures,
        );
        scatter(
            &self.samplers,
            SAMPLER_SNAPSHOT_BYTES,
            written.samplers,
            &mut copy.samplers,
        );
    }
}

#[derive(Default)]
pub struct Changes {
    vertex: StageChanges,
    pixel: StageChanges,
}

impl Changes {
    /// Takes over what the game wrote since the last call. Each one has to
    /// reach the copies, in order.
    pub fn take(&mut self, gx2: &mut Gx2) {
        let Written { vertex, pixel } = gx2.written.take();
        let bindings = gx2.bindings.current();
        let state = &gx2.state;
        self.vertex
            .set(vertex, &state.vertex_uniform_registers, bindings, false);
        self.pixel
            .set(pixel, &state.pixel_uniform_registers, bindings, true);
    }

    pub fn apply(&self, copies: &mut StageCopies) {
        self.vertex.apply(&mut copies.vertex);
        self.pixel.apply(&mut copies.pixel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::Memory;
    use nl_guest::testing::{BASE, Ram};

    fn assert_same(copies: &StageCopies, gx2: &Gx2) {
        let bindings = gx2.bindings.current();
        for (copy, registers, pixel) in [
            (&copies.vertex, &gx2.state.vertex_uniform_registers, false),
            (&copies.pixel, &gx2.state.pixel_uniform_registers, true),
        ] {
            assert_eq!(*copy.registers, registers[..]);
            assert_eq!(*copy.textures, *bindings.texture_bytes(pixel));
            assert_eq!(*copy.samplers, *bindings.sampler_bytes(pixel));
        }
    }

    #[test]
    fn the_copies_follow_the_game_from_draw_to_draw() {
        let mut ram = Ram(vec![0; 0x400]);
        ram.write(BASE, &[7; 0x200]).unwrap();
        let mut gx2 = Gx2::default();
        let mut copies = StageCopies::default();
        let mut changes = Changes::default();

        gx2.state.vertex_uniform_registers[1023] = 5;
        gx2.set_texture(&ram, true, 31, BASE).unwrap();
        changes.take(&mut gx2);
        changes.apply(&mut copies);
        assert_same(&copies, &gx2);

        gx2.set_texture(&ram, false, 2, BASE).unwrap();
        gx2.set_texture(&ram, true, 31, 0).unwrap();
        gx2.set_texture(&ram, true, 4, BASE + 4).unwrap();
        gx2.set_sampler(&ram, true, 17, BASE).unwrap();
        gx2.set_uniforms(&mut ram, true, (16, 8, BASE)).unwrap();
        gx2.set_uniforms(&mut ram, true, (64, 4, BASE)).unwrap();
        changes.take(&mut gx2);
        assert_eq!(changes.pixel.registers.len(), 52);
        assert_eq!(changes.pixel.textures.len(), 2 * TEXTURE_SNAPSHOT_BYTES);
        changes.apply(&mut copies);
        assert_same(&copies, &gx2);
    }
}
