//! The shaders of the pack, found by the address of the game's structure.

use crate::guest_shader::GuestShader;
use crate::state::StageShader;
use crate::tally::Tally;
use nl_guest::Memory;
use nl_render::FastMap;
use nl_shader::ProgramId;
use nl_shader::pack::{STAGE_VERTEX, ShaderPack};

type CachedShader = Option<(ProgramId, Option<usize>)>;

/// By address and stage, with the frame they were read in; read again once a
/// frame. Also caches the pack index so steady-state draws avoid searching.
#[derive(Default)]
pub struct ShaderCache(FastMap<(u32, u8), (u64, CachedShader)>);

impl ShaderCache {
    pub fn find<'a>(
        &mut self,
        pack: &'a ShaderPack,
        frame: u64,
        memory: &dyn Memory,
        (stage, address): (u8, u32),
        tally: &mut Tally,
    ) -> Option<StageShader<'a>> {
        let entry = match self.0.get(&(address, stage)) {
            Some(&(read, entry)) if read == frame => entry,
            _ => {
                let read = GuestShader::read(memory, stage, address);
                let entry = read.as_ref().ok().map(|shader| {
                    let id = shader.id();
                    (id, pack.find_index(&id, stage))
                });
                self.0.insert((address, stage), (frame, entry));
                if let Err(why) = read {
                    tally.skip(&format!("shader: {why}"));
                    return None;
                }
                entry
            }
        };
        let kind = if stage == STAGE_VERTEX {
            "vertex"
        } else {
            "pixel"
        };
        let Some((id, index)) = entry else {
            tally.skip(&format!("{kind} shader is unreadable"));
            return None;
        };
        let found = index.and_then(|index| pack.get_index(index));
        if found.is_none() {
            let name = u128::from_be_bytes(id);
            tally.skip(&format!("{kind} shader {name:032x} is not in the pack"));
        }
        found.map(|found| StageShader {
            id,
            code: found.spirv,
            interface: found.interface,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};
    use nl_shader::pack::{Interface, NewShader, STAGE_PIXEL, write_pack};

    const STRUCTURE: u32 = BASE;
    const PROGRAM: u32 = BASE + 0x200;
    const SPIRV: [u32; 5] = [0x0723_0203, 1, 2, 3, 4];

    fn memory() -> Ram {
        let mut ram = Ram(vec![0; 0x400]);
        let tail = [8, PROGRAM].map(u32::to_be_bytes);
        ram.write(STRUCTURE + 0xD0, tail.as_flattened()).unwrap();
        ram
    }

    fn pack_with(shader: &GuestShader) -> ShaderPack {
        let packed = NewShader {
            id: shader.id(),
            stage: shader.stage,
            spirv: SPIRV.to_vec(),
            interface: Interface::default(),
        };
        ShaderPack::parse(&write_pack(&[packed]).unwrap()).unwrap()
    }

    #[test]
    fn a_shader_of_the_pack_is_found_and_others_are_counted() {
        let ram = memory();
        let pack = pack_with(&GuestShader::read(&ram, STAGE_VERTEX, STRUCTURE).unwrap());
        let (mut cache, mut tally) = (ShaderCache::default(), Tally::default());
        let vertex = (STAGE_VERTEX, STRUCTURE);
        let found = cache.find(&pack, 1, &ram, vertex, &mut tally).unwrap();
        assert_eq!(found.code, SPIRV);
        let pixel = (STAGE_PIXEL, STRUCTURE);
        assert!(cache.find(&pack, 1, &ram, pixel, &mut tally).is_none());
        assert_eq!(
            tally.summary(0),
            "Frames: 0\nDraws: 0 of 0\n\
             Skipped 1: shader: shader program size is out of range\n"
        );
    }

    #[test]
    fn a_structure_is_read_once_a_frame() {
        let mut ram = memory();
        let pack = pack_with(&GuestShader::read(&ram, STAGE_VERTEX, STRUCTURE).unwrap());
        let (mut cache, mut tally) = (ShaderCache::default(), Tally::default());
        let at = (STAGE_VERTEX, STRUCTURE + 0x300);
        for frame in [1, 1, 2] {
            assert!(cache.find(&pack, frame, &ram, at, &mut tally).is_none());
        }
        assert_eq!(
            tally.summary(0),
            "Frames: 0\nDraws: 0 of 0\n\
             Skipped 2: shader: shader program size is out of range\n\
             Skipped 1: vertex shader is unreadable\n"
        );
        let vertex = (STAGE_VERTEX, STRUCTURE);
        assert!(cache.find(&pack, 2, &ram, vertex, &mut tally).is_some());
        ram.write(PROGRAM, &[1]).unwrap();
        assert!(cache.find(&pack, 2, &ram, vertex, &mut tally).is_some());
        assert!(cache.find(&pack, 3, &ram, vertex, &mut tally).is_none());
    }
}
