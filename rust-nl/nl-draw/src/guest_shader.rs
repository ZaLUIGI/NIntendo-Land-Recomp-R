//! The shader structure a game passes to GX2SetVertexShader or
//! GX2SetPixelShader: the register block, the program size and its address.

use crate::guest::read_bytes;
use nl_guest::Memory;
use nl_shader::pack::{STAGE_PIXEL, STAGE_VERTEX};
use nl_shader::{ProgramId, program_id};

const VERTEX_REGS_BYTES: usize = 0xD0;
const PIXEL_REGS_BYTES: usize = 0xA4;
const LARGEST_PROGRAM: u32 = 4 * 1024 * 1024;

pub struct GuestShader {
    pub stage: u8,
    /// Big-endian, as the game stores it.
    pub regs: Vec<u8>,
    pub program: Vec<u8>,
}

impl GuestShader {
    /// The structure and the program it points to are untrusted.
    pub fn read(memory: &dyn Memory, stage: u8, address: u32) -> Result<Self, String> {
        let regs_bytes = match stage {
            STAGE_VERTEX => VERTEX_REGS_BYTES,
            STAGE_PIXEL => PIXEL_REGS_BYTES,
            _ => return Err("unknown shader stage".into()),
        };
        let mut regs = read_bytes(memory, address, regs_bytes + 8, "shader structure")?;
        let tail = regs.split_off(regs_bytes);
        let [size, pointer] = [0, 4]
            .map(|at| u32::from_be_bytes(*tail[at..].first_chunk().expect("both words were read")));
        if size == 0 || size > LARGEST_PROGRAM {
            return Err("shader program size is out of range".into());
        }
        if pointer == 0 {
            return Err("shader program is not readable".into());
        }
        let program = read_bytes(memory, pointer, size as usize, "shader program")?;
        Ok(Self {
            stage,
            regs,
            program,
        })
    }

    pub fn id(&self) -> ProgramId {
        program_id(self.stage, &self.regs, &self.program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    const STRUCTURE: u32 = BASE;
    const PROGRAM: u32 = BASE + 0x2000;
    const REGION_BYTES: u32 = 0x4000;
    const STAGES: [(u8, usize); 2] = [
        (STAGE_VERTEX, VERTEX_REGS_BYTES),
        (STAGE_PIXEL, PIXEL_REGS_BYTES),
    ];

    fn sample_program() -> Vec<u8> {
        (0..48).map(|at| (at * 7 + 3) as u8).collect()
    }

    fn sample_regs(length: usize) -> Vec<u8> {
        (0..length).map(|at| (at * 5 + 1) as u8).collect()
    }

    fn memory_with(regs_bytes: usize, size: u32, pointer: u32) -> Ram {
        let mut ram = Ram(vec![0; REGION_BYTES as usize]);
        let mut structure = sample_regs(regs_bytes);
        structure.extend([size, pointer].into_iter().flat_map(u32::to_be_bytes));
        ram.write(STRUCTURE, &structure).unwrap();
        ram.write(PROGRAM, &sample_program()).unwrap();
        ram
    }

    fn failure(stage: (u8, usize), size: u32, pointer: u32, address: u32) -> String {
        let ram = memory_with(stage.1, size, pointer);
        GuestShader::read(&ram, stage.0, address).err().unwrap()
    }

    #[test]
    fn both_stages_hash_their_register_block_and_program() {
        for (stage, regs_bytes) in STAGES {
            let ram = memory_with(regs_bytes, 48, PROGRAM);
            let shader = GuestShader::read(&ram, stage, STRUCTURE).unwrap();
            let regs = sample_regs(regs_bytes);
            assert_eq!(shader.id(), program_id(stage, &regs, &sample_program()));
            assert_eq!((shader.regs, shader.program), (regs, sample_program()));
        }
    }

    #[test]
    fn the_stage_is_part_of_the_id() {
        let ram = memory_with(PIXEL_REGS_BYTES, 48, PROGRAM);
        let shader = GuestShader::read(&ram, STAGE_PIXEL, STRUCTURE).unwrap();
        let other = program_id(STAGE_VERTEX, &shader.regs, &shader.program);
        assert_ne!(shader.id(), other);
    }

    #[test]
    fn bad_sizes_and_pointers_are_refused() {
        const SIZE: &str = "shader program size is out of range";
        const UNREADABLE: &str = "shader program is not readable";
        const STRUCTURE_UNREADABLE: &str = "shader structure is not readable";
        for stage in STAGES {
            let failure = |size, pointer| failure(stage, size, pointer, STRUCTURE);
            assert_eq!(failure(0, PROGRAM), SIZE);
            assert_eq!(failure(LARGEST_PROGRAM + 1, PROGRAM), SIZE);
            assert_eq!(failure(48, 0), UNREADABLE);
            assert_eq!(failure(48, 0x2000_0000), UNREADABLE);
            assert_eq!(failure(0x8000, PROGRAM), UNREADABLE, "past the mapping");
            assert_eq!(failure(0x10, 0xFFFF_FFF8), UNREADABLE, "wraps around");
        }
        for stage in STAGES {
            let failure = |address| failure(stage, 48, PROGRAM, address);
            assert_eq!(failure(0x3000_0000), STRUCTURE_UNREADABLE);
            assert_eq!(failure(STRUCTURE + REGION_BYTES - 8), STRUCTURE_UNREADABLE);
        }
    }

    #[test]
    fn a_stage_other_than_vertex_or_pixel_is_refused() {
        let ram = Ram(Vec::new());
        let error = GuestShader::read(&ram, 1, STRUCTURE).err().unwrap();
        assert_eq!(error, "unknown shader stage");
    }
}
