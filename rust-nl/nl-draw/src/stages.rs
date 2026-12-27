//! What a shader reads apart from vertices: textures and uniform blocks.

use crate::guest::read_bytes;
use crate::state::{BLOCKS, NlStageState, SAMPLER_UNITS, StageShader, TEXTURE_UNITS, items};
use crate::textures::{View, read_sampler, read_view};
use nl_guest::Memory;
use nl_render::api::{NlSampler, NlShader, NlSpirv};
use nl_shader::NlSamplerEntry;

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

/// # Safety
/// The pointers in `state` must be as its fields say.
pub unsafe fn read(
    memory: &dyn Memory,
    state: &NlStageState,
    shader: &StageShader,
) -> Result<Stage, String> {
    let (samplers, blocks) = (&shader.interface.samplers, &shader.interface.blocks);
    let units = samplers.iter().map(|used| {
        unsafe { read_unit(memory, state, used) }
            .map_err(|why| format!("texture unit {}: {why}", used.unit))
    });
    let units = units.collect::<Result<_, _>>()?;
    let (bytes, block_base) = read_blocks(memory, state, blocks)?;
    Ok(Stage {
        shader: NlShader {
            code: NlSpirv {
                words: shader.code.as_ptr(),
                count: shader.code.len(),
            },
            id: shader.id,
            sampler_count: samplers.len() as u32,
            storage_count: u32::from(!blocks.is_empty()),
        },
        units,
        blocks: bytes,
        block_base,
    })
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
    let sampler = samplers.get(unit).copied().unwrap_or(0);
    Ok(Unit {
        view: match texture {
            0 => None,
            address => Some(read_view(memory, address, used.kind as u8)?),
        },
        kind: used.kind as u8,
        sampler: read_sampler(memory, sampler)?,
    })
}

fn read_blocks(
    memory: &dyn Memory,
    state: &NlStageState,
    used: &[u32],
) -> Result<(Vec<u8>, [i32; BLOCKS]), String> {
    let mut bytes = Vec::new();
    let mut base = [0; BLOCKS];
    for &id in used {
        let name = format!("uniform block {id}");
        let block = state.blocks.get(id as usize).filter(|block| block.valid);
        let block = block.ok_or_else(|| format!("{name} is not bound"))?;
        if block.size > LARGEST_BLOCK {
            return Err(format!("{name} is too large"));
        }
        base[id as usize] = (bytes.len() / VECTOR_BYTES) as i32;
        bytes.extend(read_bytes(
            memory,
            block.address,
            block.size as usize,
            &name,
        )?);
        bytes.resize(bytes.len().next_multiple_of(VECTOR_BYTES), 0);
    }
    Ok((bytes, base))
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
        let uses = [(3, NlSamplerKind::Cube), (2, NlSamplerKind::Plain2D)]
            .map(|(unit, kind)| NlSamplerEntry { unit, kind });
        let read = stage(&game, &uses, &[]).unwrap();
        assert!(read.units[0].view.is_none() && read.units[1].view.is_some());
        assert_eq!((read.units[0].kind, read.shader.sampler_count), (2, 2));
        textures[2] = UNMAPPED;
        game.state.pixel.textures = textures.as_ptr();
        let error = stage(&game, &uses, &[]).err().unwrap();
        assert_eq!(error, "texture unit 2: surface structure is not readable");
        let missing = [NlSamplerEntry {
            unit: 40,
            kind: NlSamplerKind::Plain2D,
        }];
        let error = stage(&game, &missing, &[]).err().unwrap();
        assert_eq!(error, "texture unit 40: does not exist");
    }
}
