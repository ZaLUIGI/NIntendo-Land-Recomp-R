//! The file of translated shaders that a renderer loads, found by program id.
//!
//! Every integer is a little-endian 32-bit word:
//! - header: magic, version, shader count, file size in bytes
//! - index, ascending by id: 16 id bytes, stage, record offset
//! - records: the counts of SPIR-V words, input slots, outputs, pixel inputs,
//!   samplers and blocks, then those lists in that order
//!
//! A sampler is a word for its texture unit, with the sampler's slot XOR the
//! unit in the upper half, and one for its kind.

use crate::stage::{NlPixelInput, NlSamplerEntry, NlSamplerKind, NlVertexSlot};
use std::fs::File;
use std::io::Read;
use std::ops::Range;

const MAGIC: u32 = u32::from_le_bytes(*b"PSWN");
const VERSION: u32 = 3;
const HEADER_WORDS: usize = 4;
const INDEX_WORDS: usize = 6;
const COUNT_WORDS: usize = 6;
const WORD_BYTES: usize = 4;
const MOST_SHADERS: u32 = 1 << 20;
const LONGEST_LIST: u32 = 4096;
const SPIRV_MAGIC: u32 = 0x0723_0203;
const SPIRV_HEADER_WORDS: usize = 5;
const BLOCK_COUNT: u32 = 16;

pub const STAGE_VERTEX: u8 = 0;
pub const STAGE_PIXEL: u8 = 2;
pub const CANNOT_OPEN: &str = "cannot open the shader pack";

const FLAG_DEFAULT: u32 = 3;
const FLAG_FLAT: u32 = 1 << 2;
const FLAG_LINEAR: u32 = 1 << 3;
const FLAG_POSITION: u32 = 1 << 4;
const FLAG_CENTROID: u32 = 1 << 5;
const FLAGS_KNOWN: u32 = (1 << 6) - 1;

/// What a shader reads and writes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interface {
    /// Vertex stage only.
    pub slots: Vec<NlVertexSlot>,
    /// Semantics of a vertex stage, colour targets of a pixel stage.
    pub outputs: Vec<u32>,
    /// Pixel stage only.
    pub inputs: Vec<NlPixelInput>,
    pub samplers: Vec<NlSamplerEntry>,
    pub blocks: Vec<u32>,
}

#[derive(Clone)]
pub struct NewShader {
    pub id: [u8; 16],
    pub stage: u8,
    pub spirv: Vec<u32>,
    pub interface: Interface,
}

struct Record {
    id: [u8; 16],
    stage: u8,
    spirv: Range<usize>,
    interface: Interface,
}

/// Keeps the whole file, so SPIR-V is used where it lies.
pub struct ShaderPack {
    words: Vec<u32>,
    records: Vec<Record>,
}

pub struct FoundShader<'a> {
    pub spirv: &'a [u32],
    pub interface: &'a Interface,
}

impl ShaderPack {
    pub fn load(path: &str) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|_| CANNOT_OPEN)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|_| "cannot read the shader pack")?;
        Self::parse(&bytes)
    }

    /// Checks every size and offset.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let (words, rest) = bytes.as_chunks::<WORD_BYTES>();
        if words.len() < HEADER_WORDS || !rest.is_empty() {
            return Err("shader pack size is not a whole header".into());
        }
        let words: Vec<u32> = words.iter().map(|&word| u32::from_le_bytes(word)).collect();
        let records = read_records(&words)?;
        Ok(Self { words, records })
    }

    /// The whole file.
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn find(&self, id: &[u8; 16], stage: u8) -> Option<FoundShader<'_>> {
        self.get_index(self.find_index(id, stage)?)
    }

    pub fn find_index(&self, id: &[u8; 16], stage: u8) -> Option<usize> {
        let index = self
            .records
            .binary_search_by_key(id, |record| record.id)
            .ok()?;
        (self.records[index].stage == stage).then_some(index)
    }

    pub fn get_index(&self, index: usize) -> Option<FoundShader<'_>> {
        let record = self.records.get(index)?;
        Some(FoundShader {
            spirv: &self.words[record.spirv.clone()],
            interface: &record.interface,
        })
    }
}

fn read_records(words: &[u32]) -> Result<Vec<Record>, String> {
    if words[0] != MAGIC {
        return Err("not a shader pack".into());
    }
    if words[1] != VERSION {
        return Err("unsupported shader pack version".into());
    }
    let count = words[2];
    if count > MOST_SHADERS || words[3] as usize != words.len() * WORD_BYTES {
        return Err("shader pack header disagrees with the file".into());
    }
    let index_end = HEADER_WORDS + count as usize * INDEX_WORDS;
    let index = words
        .get(HEADER_WORDS..index_end)
        .ok_or("shader pack index runs past the file")?;
    let mut records: Vec<Record> = Vec::with_capacity(count as usize);
    for &[a, b, c, d, stage, offset] in index.as_chunks::<INDEX_WORDS>().0 {
        let mut id = [0; 16];
        for (bytes, word) in id.as_chunks_mut().0.iter_mut().zip([a, b, c, d]) {
            *bytes = word.to_le_bytes();
        }
        if records.last().is_some_and(|last| last.id >= id) {
            return Err("shader pack index is not sorted".into());
        }
        let stage = u8::try_from(stage)
            .ok()
            .filter(|stage| matches!(*stage, STAGE_VERTEX | STAGE_PIXEL));
        let start = offset as usize / WORD_BYTES;
        let (Some(stage), true, true) = (
            stage,
            (offset as usize).is_multiple_of(WORD_BYTES),
            start >= index_end,
        ) else {
            return Err("shader pack entry is out of place".into());
        };
        let (spirv, interface) = read_record(words, start, stage)?;
        records.push(Record {
            id,
            stage,
            spirv,
            interface,
        });
    }
    Ok(records)
}

fn read_record(
    words: &[u32],
    start: usize,
    stage: u8,
) -> Result<(Range<usize>, Interface), String> {
    let mut at = start;
    let mut take = |count: usize| {
        let range = at..at.saturating_add(count);
        at = range.end;
        let taken = words.get(range.clone()).map(|words| (range, words));
        taken.ok_or("shader pack record runs past the file")
    };
    let counts = take(COUNT_WORDS)?.1;
    if counts[1..].iter().any(|&count| count > LONGEST_LIST) {
        return Err("shader pack list is too long".into());
    }
    let (spirv_range, spirv) = take(counts[0] as usize)?;
    let slots = take(counts[1] as usize * 2)?.1;
    let outputs = take(counts[2] as usize)?.1;
    let inputs = take(counts[3] as usize * 2)?.1;
    let samplers = take(counts[4] as usize * 2)?.1;
    let blocks = take(counts[5] as usize)?.1;
    if spirv.len() < SPIRV_HEADER_WORDS || spirv[0] != SPIRV_MAGIC {
        return Err("shader pack holds no SPIR-V".into());
    }
    let foreign = if stage == STAGE_VERTEX { inputs } else { slots };
    let ascending = blocks.is_sorted_by(|a, b| a < b);
    if !foreign.is_empty() || !ascending || blocks.iter().any(|&block| block >= BLOCK_COUNT) {
        return Err("shader pack lists do not fit the stage".into());
    }
    let pairs = |words: &'_ [u32]| words.as_chunks::<2>().0.to_vec();
    let interface = Interface {
        slots: pairs(slots)
            .into_iter()
            .map(|[slot, semantic]| NlVertexSlot { slot, semantic })
            .collect(),
        outputs: outputs.to_vec(),
        inputs: pairs(inputs)
            .into_iter()
            .map(pixel_input)
            .collect::<Result<_, _>>()?,
        samplers: pairs(samplers)
            .into_iter()
            .map(sampler)
            .collect::<Result<_, _>>()?,
        blocks: blocks.to_vec(),
    };
    Ok((spirv_range, interface))
}

fn pixel_input([semantic, flags]: [u32; 2]) -> Result<NlPixelInput, String> {
    if flags & !FLAGS_KNOWN != 0 {
        return Err("shader pack input has unknown flags".into());
    }
    Ok(NlPixelInput {
        semantic,
        default_value: flags & FLAG_DEFAULT,
        flat: flags & FLAG_FLAT != 0,
        linear: flags & FLAG_LINEAR != 0,
        centroid: flags & FLAG_CENTROID != 0,
        position: flags & FLAG_POSITION != 0,
    })
}

fn input_flags(input: &NlPixelInput) -> u32 {
    let flag = |set: bool, flag: u32| if set { flag } else { 0 };
    input.default_value & FLAG_DEFAULT
        | flag(input.flat, FLAG_FLAT)
        | flag(input.linear, FLAG_LINEAR)
        | flag(input.centroid, FLAG_CENTROID)
        | flag(input.position, FLAG_POSITION)
}

fn sampler([slots, kind]: [u32; 2]) -> Result<NlSamplerEntry, String> {
    use NlSamplerKind::*;
    let kinds = [Plain2D, DepthCompare2D, Cube, CubeArray, Volume, Array2D];
    let kind = kinds.into_iter().find(|&known| known as u32 == kind);
    let kind = kind.ok_or("shader pack sampler has an unknown kind")?;
    let unit = slots & 0xFFFF;
    Ok(NlSamplerEntry {
        unit,
        sampler: slots >> 16 ^ unit,
        kind,
    })
}

/// The bytes of a pack with these shaders, whose ids must differ.
pub fn write_pack(shaders: &[NewShader]) -> Result<Vec<u8>, String> {
    let mut sorted: Vec<&NewShader> = shaders.iter().collect();
    sorted.sort_by_key(|shader| shader.id);
    if sorted.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err("shader pack with a repeated id".into());
    }
    let records_start = HEADER_WORDS + sorted.len() * INDEX_WORDS;
    let mut index = Vec::new();
    let mut records = Vec::new();
    for shader in &sorted {
        let id = shader.id.as_chunks().0.iter();
        index.extend(id.map(|&bytes| u32::from_le_bytes(bytes)));
        index.push(shader.stage.into());
        index.push(((records_start + records.len()) * WORD_BYTES) as u32);
        write_record(shader, &mut records);
    }
    let size = (records_start + records.len()) * WORD_BYTES;
    let header = [MAGIC, VERSION, sorted.len() as u32, size as u32];
    let words = header.into_iter().chain(index).chain(records);
    Ok(words.flat_map(u32::to_le_bytes).collect())
}

fn write_record(shader: &NewShader, words: &mut Vec<u32>) {
    let Interface {
        slots,
        outputs,
        inputs,
        samplers,
        blocks,
    } = &shader.interface;
    let counts = [
        shader.spirv.len(),
        slots.len(),
        outputs.len(),
        inputs.len(),
        samplers.len(),
        blocks.len(),
    ];
    words.extend(counts.map(|count| count as u32));
    words.extend(&shader.spirv);
    words.extend(slots.iter().flat_map(|slot| [slot.slot, slot.semantic]));
    words.extend(outputs);
    let inputs = inputs.iter();
    words.extend(inputs.flat_map(|input| [input.semantic, input_flags(input)]));
    let samplers = samplers.iter();
    words.extend(samplers.flat_map(|entry| {
        let slots = entry.unit | (entry.unit ^ entry.sampler) << 16;
        [slots, entry.kind as u32]
    }));
    words.extend(blocks);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader(first: u8, stage: u8) -> NewShader {
        let mut interface = Interface {
            outputs: vec![4],
            samplers: vec![NlSamplerEntry {
                unit: 3,
                sampler: 5,
                kind: NlSamplerKind::Array2D,
            }],
            blocks: vec![1, 6],
            ..Default::default()
        };
        if stage == STAGE_VERTEX {
            let slot = NlVertexSlot {
                slot: 2,
                semantic: 9,
            };
            interface.slots.push(slot);
        } else {
            interface.inputs.push(NlPixelInput {
                semantic: 5,
                default_value: 2,
                flat: true,
                linear: false,
                centroid: true,
                position: false,
            });
        }
        NewShader {
            id: [first; 16],
            stage,
            spirv: vec![SPIRV_MAGIC, 1, 2, 3, first.into()],
            interface,
        }
    }

    fn error(words: &[u32]) -> String {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        ShaderPack::parse(&bytes).err().unwrap()
    }

    #[test]
    fn shaders_come_back_by_id_and_stage() {
        let shaders = [shader(9, STAGE_PIXEL), shader(1, STAGE_VERTEX)];
        let pack = ShaderPack::parse(&write_pack(&shaders).unwrap()).unwrap();
        assert_eq!(pack.len(), 2);
        for shader in &shaders {
            let found = pack.find(&shader.id, shader.stage).unwrap();
            assert_eq!(found.spirv, shader.spirv);
            assert_eq!(*found.interface, shader.interface);
        }
        assert!(pack.find(&[1; 16], STAGE_PIXEL).is_none());
        assert!(pack.find(&[2; 16], STAGE_PIXEL).is_none());
    }

    #[test]
    fn a_repeated_id_is_refused() {
        let shaders = [shader(1, STAGE_PIXEL), shader(1, STAGE_VERTEX)];
        let error = write_pack(&shaders).unwrap_err();
        assert_eq!(error, "shader pack with a repeated id");
    }

    #[test]
    fn a_damaged_file_is_refused_with_a_reason() {
        let bytes = write_pack(&[shader(1, STAGE_PIXEL)]).unwrap();
        let words: Vec<u32> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
            .collect();
        let changed = |at: usize, word: u32| {
            let mut words = words.clone();
            words[at] = word;
            error(&words)
        };
        assert_eq!(changed(0, 0), "not a shader pack");
        assert_eq!(changed(1, 2), "unsupported shader pack version");
        assert_eq!(changed(3, 0), "shader pack header disagrees with the file");
        assert_eq!(changed(2, 1 << 20), "shader pack index runs past the file");
        assert_eq!(changed(8, 1), "shader pack entry is out of place");
        assert_eq!(changed(9, 8), "shader pack entry is out of place");
        assert_eq!(
            changed(10, u32::MAX),
            "shader pack record runs past the file"
        );
        assert_eq!(changed(12, 5000), "shader pack list is too long");
        assert_eq!(changed(16, 0), "shader pack holds no SPIR-V");
        assert_eq!(changed(23, 64), "shader pack input has unknown flags");
        assert_eq!(changed(25, 6), "shader pack sampler has an unknown kind");
        assert_eq!(changed(27, 1), "shader pack lists do not fit the stage");
        let short = ShaderPack::parse(&bytes[..bytes.len() - 1]).err().unwrap();
        assert_eq!(short, "shader pack size is not a whole header");
    }
}
