//! What a shader reads apart from vertices: textures and uniform blocks.

use crate::state::{BLOCKS, NlStageState, SAMPLER_UNITS, StageShader, TEXTURE_UNITS, items};
use crate::textures::{
    SAMPLER_BYTES, TEXTURE_BYTES, View, parse_sampler, parse_view, read_sampler, read_view,
};
use nl_guest::Memory;
use nl_render::api::{NlSampler, NlShader, NlSpirv};
use nl_shader::pack::Interface;
use nl_shader::{NlSamplerEntry, ProgramId};

const LARGEST_BLOCK: u32 = 64 * 1024;
const VECTOR_BYTES: usize = 16;

pub struct Unit {
    /// Nothing when the game set no texture on the unit.
    pub view: Option<View>,
    pub kind: u8,
    pub sampler: NlSampler,
}

pub struct Stage {
    pub shader: NlShader,
    /// In the order of the shader's list, which is the binding order.
    pub units: Vec<Unit>,
    /// The blocks as they are in memory, each starting on a vector.
    pub blocks: Vec<u8>,
    /// Where each block starts, in vectors.
    pub block_base: [i32; BLOCKS],
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            shader: NlShader {
                code: NlSpirv {
                    words: std::ptr::null(),
                    count: 0,
                },
                id: [0; 16],
                sampler_count: 0,
                storage_count: 0,
            },
            units: Vec::new(),
            blocks: Vec::new(),
            block_base: [0; BLOCKS],
        }
    }
}

/// # Safety
/// The pointers in `state` must be as its fields say.
#[cfg(test)]
pub unsafe fn read(
    memory: &dyn Memory,
    state: &NlStageState,
    shader: &StageShader,
) -> Result<Stage, String> {
    let mut stage = Stage::default();
    unsafe { read_into(memory, state, shader, &mut stage) }?;
    Ok(stage)
}

/// Fills `out`, reusing its unit and block buffers.
///
/// # Safety
/// The pointers in `state` must be as its fields say.
pub unsafe fn read_into(
    memory: &dyn Memory,
    state: &NlStageState,
    shader: &StageShader,
    out: &mut Stage,
) -> Result<(), String> {
    let (samplers, blocks) = (&shader.interface.samplers, &shader.interface.blocks);
    out.units.clear();
    out.units.reserve(samplers.len());
    for used in samplers {
        let unit = unsafe { read_unit(memory, state, used) }
            .map_err(|why| format!("texture unit {}: {why}", used.unit))?;
        out.units.push(unit);
    }
    read_blocks_into(memory, state, blocks, &mut out.blocks, &mut out.block_base)?;
    out.shader = renderer_shader(shader.id, shader.code, shader.interface);
    Ok(())
}

/// The shader as the renderer takes it, which reads `code` later.
pub fn renderer_shader(id: ProgramId, code: &[u32], interface: &Interface) -> NlShader {
    NlShader {
        code: NlSpirv {
            words: code.as_ptr(),
            count: code.len(),
        },
        id,
        sampler_count: interface.samplers.len() as u32,
        storage_count: u32::from(!interface.blocks.is_empty()),
    }
}

unsafe fn read_unit(
    memory: &dyn Memory,
    state: &NlStageState,
    used: &NlSamplerEntry,
) -> Result<Unit, String> {
    let (textures, samplers) = unsafe {
        (
            items(state.textures, TEXTURE_UNITS),
            items(state.samplers, SAMPLER_UNITS),
        )
    };
    let unit = used.unit as usize;
    let texture = *textures.get(unit).ok_or("does not exist")?;
    let slot = used.sampler as usize;
    let sampler = samplers.get(slot).copied().unwrap_or(0);
    let view = match texture {
        0 => None,
        _ if !state.texture_bytes.is_null() => {
            let bytes = unsafe {
                &*state
                    .texture_bytes
                    .add(unit * TEXTURE_BYTES)
                    .cast::<[u8; TEXTURE_BYTES]>()
            };
            Some(parse_view(bytes, used.kind as u8)?)
        }
        address => Some(read_view(memory, address, used.kind as u8)?),
    };
    let sampler = if sampler != 0 && !state.sampler_bytes.is_null() && slot < SAMPLER_UNITS {
        let bytes = unsafe {
            &*state
                .sampler_bytes
                .add(slot * SAMPLER_BYTES)
                .cast::<[u8; SAMPLER_BYTES]>()
        };
        parse_sampler(bytes)
    } else {
        read_sampler(memory, sampler)?
    };
    Ok(Unit {
        view,
        kind: used.kind as u8,
        sampler,
    })
}

fn read_blocks_into(
    memory: &dyn Memory,
    state: &NlStageState,
    used: &[u32],
    bytes: &mut Vec<u8>,
    base: &mut [i32; BLOCKS],
) -> Result<(), String> {
    let total: usize = used
        .iter()
        .filter_map(|&id| state.blocks.get(id as usize).filter(|b| b.valid))
        .filter(|b| b.size <= LARGEST_BLOCK)
        .map(|b| (b.size as usize).next_multiple_of(VECTOR_BYTES))
        .sum();
    bytes.clear();
    bytes.reserve(total);
    *base = [0; BLOCKS];
    for &id in used {
        let block = state
            .blocks
            .get(id as usize)
            .filter(|block| block.valid)
            .ok_or_else(|| format!("uniform block {id} is not bound"))?;
        if block.size > LARGEST_BLOCK {
            return Err(format!("uniform block {id} is too large"));
        }
        base[id as usize] = (bytes.len() / VECTOR_BYTES) as i32;
        let len = block.size as usize;
        if let Some(slice) = memory.slice(block.address, len) {
            bytes.extend_from_slice(slice);
        } else {
            let start = bytes.len();
            bytes.resize(start + len, 0);
            if len != 0 && memory.read(block.address, &mut bytes[start..]).is_err() {
                return Err(format!("uniform block {id} is not readable"));
            }
        }
        bytes.resize(bytes.len().next_multiple_of(VECTOR_BYTES), 0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::NlUniformBlock;
    use crate::test_game::{DATA, TEXTURE, TestGame, UNMAPPED, shader};
    use nl_shader::NlSamplerKind;
    use nl_shader::pack::Interface;

    fn stage(
        game: &TestGame,
        samplers: &[NlSamplerEntry],
        blocks: &[u32],
    ) -> Result<Stage, String> {
        let interface = Interface {
            samplers: samplers.to_vec(),
            blocks: blocks.to_vec(),
            ..Default::default()
        };
        unsafe { read(&game.ram, &game.state.pixel, &shader(&interface)) }
    }

    fn block(address: u32, size: u32) -> NlUniformBlock {
        NlUniformBlock {
            valid: true,
            address,
            size,
        }
    }

    #[test]
    fn blocks_start_on_vectors_and_keep_their_bytes() {
        let mut game = TestGame::new();
        game.write_words(DATA, &[0x1122_3344]);
        game.write_words(DATA + 0x100, &[0x5566_7788]);
        game.state.pixel.blocks[1] = block(DATA, 20);
        game.state.pixel.blocks[6] = block(DATA + 0x100, 16);
        let read = stage(&game, &[], &[1, 6]).unwrap();
        assert_eq!((read.block_base[1], read.block_base[6]), (0, 2));
        assert_eq!(
            (read.blocks.len(), read.blocks[0], read.blocks[32]),
            (48, 0x11, 0x55)
        );
        assert_eq!(read.shader.storage_count, 1);
        let error = stage(&game, &[], &[2]).err().unwrap();
        assert_eq!(error, "uniform block 2 is not bound");
        game.state.pixel.blocks[1].address = UNMAPPED;
        let error = stage(&game, &[], &[1]).err().unwrap();
        assert_eq!(error, "uniform block 1 is not readable");
    }

    #[test]
    fn units_follow_the_order_of_the_shader() {
        let mut game = TestGame::new();
        game.surface(TEXTURE, 0x1A);
        let mut textures = [0; TEXTURE_UNITS];
        textures[2] = TEXTURE;
        game.state.pixel.textures = textures.as_ptr();
        let uses = [(3, NlSamplerKind::Cube), (2, NlSamplerKind::Plain2D)].map(|(unit, kind)| {
            NlSamplerEntry {
                unit,
                sampler: unit,
                kind,
            }
        });
        let read = stage(&game, &uses, &[]).unwrap();
        assert!(read.units[0].view.is_none() && read.units[1].view.is_some());
        assert_eq!((read.units[0].kind, read.shader.sampler_count), (2, 2));
        textures[2] = UNMAPPED;
        game.state.pixel.textures = textures.as_ptr();
        let error = stage(&game, &uses, &[]).err().unwrap();
        assert_eq!(error, "texture unit 2: surface structure is not readable");
        let missing = [NlSamplerEntry {
            unit: 40,
            sampler: 40,
            kind: NlSamplerKind::Plain2D,
        }];
        let error = stage(&game, &missing, &[]).err().unwrap();
        assert_eq!(error, "texture unit 40: does not exist");
    }

    #[test]
    fn snapshots_ignore_later_guest_memory_overwrites() {
        let mut game = TestGame::new();
        game.surface(TEXTURE, 0x1A);
        let mut tex_snap = [0u8; TEXTURE_BYTES * TEXTURE_UNITS];
        game.ram
            .read(TEXTURE, &mut tex_snap[2 * TEXTURE_BYTES..3 * TEXTURE_BYTES])
            .unwrap();
        // Overwrite guest RAM with garbage after snapshot.
        game.write_words(TEXTURE, &[0x40000, 0x46AC_1800, 0x15000]);
        let mut textures = [0; TEXTURE_UNITS];
        textures[2] = TEXTURE;
        game.state.pixel.textures = textures.as_ptr();
        game.state.pixel.texture_bytes = tex_snap.as_ptr();

        let mut samp_snap = [0u8; SAMPLER_BYTES * SAMPLER_UNITS];
        let filters: u32 = 1 | 2 << 3 | 1 << 9;
        samp_snap[2 * SAMPLER_BYTES..2 * SAMPLER_BYTES + 4].copy_from_slice(&filters.to_be_bytes());
        let mut samplers = [0; SAMPLER_UNITS];
        samplers[2] = UNMAPPED;
        game.state.pixel.samplers = samplers.as_ptr();
        game.state.pixel.sampler_bytes = samp_snap.as_ptr();

        let uses = [NlSamplerEntry {
            unit: 2,
            sampler: 2,
            kind: NlSamplerKind::Plain2D,
        }];
        let read = stage(&game, &uses, &[]).unwrap();
        let view = read.units[0].view.as_ref().unwrap();
        assert_eq!((view.key.width, view.key.height), (64, 32));
        assert!(read.units[0].sampler.mag_linear);
        assert_eq!(read.units[0].sampler.clamp, [1, 2, 0]);

        let other_slot = [NlSamplerEntry {
            sampler: 3,
            ..uses[0]
        }];
        let read = stage(&game, &other_slot, &[]).unwrap();
        assert!(read.units[0].view.is_some() && !read.units[0].sampler.mag_linear);
    }
}
