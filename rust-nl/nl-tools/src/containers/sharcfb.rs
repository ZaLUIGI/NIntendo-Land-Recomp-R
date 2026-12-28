//! SHARC-FB files. How their records chain is not known, so every offset is
//! tried as a descriptor and the ones that hold together are taken.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use crate::bytes::le32;
use crate::shader::{
    PIXEL_DESCRIPTOR_SIZE, PIXEL_REGS_SIZE, RawShader, Reflection, ShaderVar, Stage,
    VERTEX_DESCRIPTOR_SIZE, VERTEX_REGS_SIZE,
};

const HEADER_SIZE: usize = 0x20;
const FIRST_CANDIDATE: usize = 0x18;
/// No descriptor starts this close to the end.
const END_ROOM: usize = 0x40;
const PROGRAM_ALIGNMENT: usize = 0x100;
const INSTRUCTION_SIZE: u32 = 8;
const HIGHEST_SHADER_MODE: u32 = 3;
const CF_CALL_FS: u32 = 19;
const LONGEST_NAME: usize = 128;
/// Well above the largest table of a real shader.
const MOST_RECORDS: u32 = 8192;

/// Where a table's count and offset are in the descriptor, and the size of its
/// records.
struct Table {
    count: usize,
    offset: usize,
    stride: usize,
}

const fn table(count: usize, offset: usize, stride: usize) -> Table {
    Table {
        count,
        offset,
        stride,
    }
}

const BLOCK_STRIDE: usize = 12;
const VAR_STRIDE: usize = 20;
const SAMPLER_STRIDE: usize = 12;
const ATTRIB_STRIDE: usize = 16;

struct Layout {
    stage: Stage,
    descriptor_size: usize,
    regs_size: usize,
    program_size: usize,
    program_offset: usize,
    mode: usize,
    blocks: Table,
    vars: Table,
    samplers: Table,
    attribs: Option<Table>,
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        stage: Stage::Vertex,
        descriptor_size: VERTEX_DESCRIPTOR_SIZE,
        regs_size: VERTEX_REGS_SIZE,
        program_size: 0xD0,
        program_offset: 0xD4,
        mode: 0xD8,
        blocks: table(0xDC, 0xE0, BLOCK_STRIDE),
        vars: table(0xE4, 0xE8, VAR_STRIDE),
        samplers: table(0xFC, 0x100, SAMPLER_STRIDE),
        attribs: Some(table(0x104, 0x108, ATTRIB_STRIDE)),
    },
    Layout {
        stage: Stage::Pixel,
        descriptor_size: PIXEL_DESCRIPTOR_SIZE,
        regs_size: PIXEL_REGS_SIZE,
        program_size: 0xA4,
        program_offset: 0xA8,
        mode: 0xAC,
        blocks: table(0xB0, 0xB4, BLOCK_STRIDE),
        vars: table(0xB8, 0xBC, VAR_STRIDE),
        samplers: table(0xD0, 0xD4, SAMPLER_STRIDE),
        attribs: None,
    },
];

/// A name that resolves is what separates a descriptor from chance.
fn read_name(data: &[u8], at: usize) -> Option<&[u8]> {
    let rest = data.get(at..)?;
    let rest = &rest[..rest.len().min(LONGEST_NAME)];
    let length = rest.iter().position(|&byte| byte == 0)?;
    let name = &rest[..length];
    let printable = name.iter().all(|byte| (0x20..0x7F).contains(byte));
    (length != 0 && printable).then_some(name)
}

/// The records of a table. Offsets count from the descriptor at `base`.
fn read_table(data: &[u8], base: usize, table: &Table) -> Option<Vec<ShaderVar>> {
    let count = le32(data, base + table.count)?;
    let first = base + le32(data, base + table.offset)? as usize;
    if count > MOST_RECORDS {
        return None;
    }
    let record = |index: usize| {
        let record = first + index * table.stride;
        let name = read_name(data, base + le32(data, record)? as usize)?;
        let field = |offset| {
            let inside = table.stride >= offset + 4;
            le32(data, record + offset).filter(|_| inside).unwrap_or(0)
        };
        Some(ShaderVar {
            name: name.to_vec(),
            kind: le32(data, record + 4).unwrap_or(0),
            count: field(8),
            location: field(12),
            block: field(16),
        })
    };
    (0..count as usize).map(record).collect()
}

/// The shader of a descriptor at `base` and where its program lies.
fn read_descriptor(data: &[u8], base: usize, layout: &Layout) -> Option<(usize, RawShader)> {
    if base + layout.descriptor_size > data.len() {
        return None;
    }
    let size = le32(data, base + layout.program_size)?;
    let offset = le32(data, base + layout.program_offset)?;
    let mode = le32(data, base + layout.mode)?;
    if mode > HIGHEST_SHADER_MODE || size == 0 || size % INSTRUCTION_SIZE != 0 || offset == 0 {
        return None;
    }
    let start = base + offset as usize;
    if !start.is_multiple_of(PROGRAM_ALIGNMENT)
        || start >= data.len()
        || size as usize > data.len() - start
    {
        return None;
    }
    let reflection = Reflection {
        blocks: read_table(data, base, &layout.blocks)?,
        vars: read_table(data, base, &layout.vars)?,
        samplers: read_table(data, base, &layout.samplers)?,
        attribs: match &layout.attribs {
            Some(table) => read_table(data, base, table)?,
            None => Vec::new(),
        },
    };
    // The microcode knows nothing of the container: a vertex program starts by
    // calling its fetch shader.
    let first = le32(data, start).unwrap_or(0);
    let second = le32(data, start + 4).unwrap_or(0);
    let calls_fetch = first == 0 && (second >> 23) & 0x7F == CF_CALL_FS;
    if calls_fetch != (layout.stage == Stage::Vertex) {
        return None;
    }
    let mut regs = data[base..base + layout.regs_size].to_vec();
    for word in regs.as_chunks_mut::<4>().0 {
        word.reverse();
    }
    let shader = RawShader {
        stage: layout.stage,
        regs,
        program: data[start..start + size as usize].to_vec(),
        reflection,
        origin: Vec::new(),
    };
    Some((start, shader))
}

pub fn parse_sharcfb(data: &[u8], origin: &[u8]) -> Option<Vec<RawShader>> {
    if data.len() < HEADER_SIZE || !data.starts_with(b"BAHS") {
        return None;
    }
    // Keyed by program so that each is taken once, with the richest reflection.
    let mut claimed = BTreeMap::new();
    for base in FIRST_CANDIDATE..data.len().saturating_sub(END_ROOM) {
        let found = LAYOUTS
            .iter()
            .find_map(|layout| read_descriptor(data, base, layout));
        let Some((program, mut shader)) = found else {
            continue;
        };
        shader.origin = RawShader::origin_at(origin, b'#', program);
        match claimed.entry(program) {
            Entry::Vacant(free) => {
                free.insert(shader);
            }
            Entry::Occupied(mut taken) => {
                if shader.reflection.total() > taken.get().reflection.total() {
                    taken.insert(shader);
                }
            }
        }
    }
    Some(claimed.into_values().collect())
}
