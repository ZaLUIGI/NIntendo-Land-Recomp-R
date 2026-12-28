//! GFD files: a chain of blocks, among them shader descriptors that are each
//! followed by their program.

use std::ops::Range;

use crate::bytes::{be32, tag_at};
use crate::shader::{
    PIXEL_DESCRIPTOR_SIZE, PIXEL_REGS_SIZE, RawShader, Stage, VERTEX_DESCRIPTOR_SIZE,
    VERTEX_REGS_SIZE,
};

const HEADER_SIZE: usize = 0x20;
const BLOCK_HEADER_SIZE: usize = 0x20;
const HIGHEST_SHADER_MODE: u32 = 3;

/// Where a descriptor keeps what tells it apart.
struct Layout {
    stage: Stage,
    descriptor_size: usize,
    regs_size: usize,
    program_size: usize,
    mode: usize,
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        stage: Stage::Vertex,
        descriptor_size: VERTEX_DESCRIPTOR_SIZE,
        regs_size: VERTEX_REGS_SIZE,
        program_size: 0xD0,
        mode: 0xD8,
    },
    Layout {
        stage: Stage::Pixel,
        descriptor_size: PIXEL_DESCRIPTOR_SIZE,
        regs_size: PIXEL_REGS_SIZE,
        program_size: 0xA4,
        mode: 0xAC,
    },
];

impl Layout {
    /// A descriptor names the size of the program that follows it, which is
    /// more to go by than the block's type.
    fn matches(&self, payload: &[u8], next_size: usize) -> bool {
        let word = |offset| be32(payload, offset).unwrap_or(0);
        payload.len() >= self.descriptor_size
            && word(self.mode) <= HIGHEST_SHADER_MODE
            && word(self.program_size) != 0
            && word(self.program_size) as usize == next_size
    }
}

/// Where the data of each block lies.
fn blocks(data: &[u8], mut at: usize) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    while at + BLOCK_HEADER_SIZE <= data.len() && tag_at(data, at, b"BLK{") {
        let word = |offset| be32(data, at + offset).unwrap_or(0);
        let (header, kind, size) = (word(4) as usize, word(16), word(20) as usize);
        let start = at + header;
        if header < BLOCK_HEADER_SIZE || start > data.len() || size > data.len() - start {
            break;
        }
        blocks.push(start..start + size);
        if size == 0 && kind == 0 {
            break;
        }
        at = start + size;
    }
    blocks
}

pub fn parse_gfd(data: &[u8], origin: &[u8]) -> Option<Vec<RawShader>> {
    if data.len() < HEADER_SIZE || !data.starts_with(b"Gfx2") {
        return None;
    }
    let header_size = be32(data, 4)? as usize;
    if header_size < HEADER_SIZE || header_size > data.len() {
        return None;
    }
    let mut shaders = Vec::new();
    for pair in blocks(data, header_size).windows(2) {
        let [descriptor, program] = pair else {
            continue;
        };
        let payload = &data[descriptor.clone()];
        let program = &data[program.clone()];
        if program.is_empty() {
            continue;
        }
        let layout = LAYOUTS
            .iter()
            .find(|layout| layout.matches(payload, program.len()));
        if let Some(layout) = layout {
            shaders.push(RawShader {
                stage: layout.stage,
                regs: payload[..layout.regs_size].to_vec(),
                program: program.to_vec(),
                origin: RawShader::origin_at(origin, b'#', descriptor.start),
                ..RawShader::default()
            });
        }
    }
    Some(shaders)
}
