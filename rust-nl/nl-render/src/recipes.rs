//! The file of the pipelines that a title needed, so that a later start can
//! make them before they are drawn with.

use std::fs::File;
use std::hash::Hasher;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::api::{NlBlend, NlDepthBias, NlPipelineState, NlStencilFace};
use crate::fast_hash::{FastHasher, FastMap};
use crate::pipelines::{MAX_COLOR_TARGETS, PipelineKey, SmallList};

const MAGIC: [u8; 8] = *b"NLPIPE02";
const MOST_ATTRIBUTES: usize = 32;
const SHADERS_BYTES: usize = 33;
const STATE_BYTES: usize = 94;
const ATTRIBUTES_BYTES: usize = 1 + 5 * MOST_ATTRIBUTES;
const TARGETS_BYTES: usize = 1 + 5 * MAX_COLOR_TARGETS + 5;
const KEY_BYTES: usize = SHADERS_BYTES + STATE_BYTES + ATTRIBUTES_BYTES + TARGETS_BYTES;
/// A key and the hash of its shaders, which a checksum follows.
const SUMMED_BYTES: usize = KEY_BYTES + 8;
const RECORD_BYTES: usize = SUMMED_BYTES + 8;

/// A pipeline, and the hash of the code that its shaders had.
type Recipe = (PipelineKey, u64);

/// Takes one new pipeline after the other.
pub struct Recipes {
    file: File,
    noted: FastMap<PipelineKey, u64>,
}

impl Recipes {
    /// Also gives the pipelines of the file, oldest first. A file of another
    /// format starts over.
    pub fn open(path: &Path) -> std::io::Result<(Self, Vec<Recipe>)> {
        let mut options = File::options();
        let mut file = options.read(true).write(true).create(true).open(path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let records = bytes.strip_prefix(&MAGIC).unwrap_or(&[]);
        let (records, _) = records.as_chunks::<RECORD_BYTES>();
        if !bytes.starts_with(&MAGIC) {
            file.set_len(0)?;
            file.rewind()?;
            file.write_all(&MAGIC)?;
        }
        let end = MAGIC.len() + records.len() * RECORD_BYTES;
        // A record cut short by a crash would shift all that follow.
        file.set_len(end as u64)?;
        file.seek(SeekFrom::Start(end as u64))?;
        let mut noted = FastMap::default();
        let is_new = |(key, code): &Recipe| noted.insert(key.clone(), *code) != Some(*code);
        let recipes = records.iter().filter_map(read).filter(is_new).collect();
        Ok((Self { file, noted }, recipes))
    }

    /// A pipeline that cannot be kept is only made later again.
    pub fn add(&mut self, key: &PipelineKey, code: u64) {
        if self.noted.insert(key.clone(), code) == Some(code) {
            return;
        }
        if let Some(record) = write(key, code) {
            let _ = self.file.write_all(&record);
        }
    }
}

fn checksum(summed: &[u8]) -> [u8; 8] {
    let mut hasher = FastHasher::default();
    hasher.write(summed);
    hasher.finish().to_le_bytes()
}

/// None for more attributes than a record has room for.
fn write(key: &PipelineKey, code: u64) -> Option<Vec<u8>> {
    if key.attributes.len() > MOST_ATTRIBUTES {
        return None;
    }
    let mut out = Vec::with_capacity(RECORD_BYTES);
    out.extend(key.vertex);
    out.push(u8::from(key.pixel.is_some()));
    out.extend(key.pixel.unwrap_or_default());
    write_state(&key.state, &mut out);
    out.push(key.attributes.len() as u8);
    for at in 0..MOST_ATTRIBUTES {
        let (location, per_instance) = key.attributes.get(at).copied().unwrap_or_default();
        out.extend(location.to_le_bytes());
        out.push(u8::from(per_instance));
    }
    out.push(key.color_count);
    for (format, used) in key.colors {
        out.extend(format.to_le_bytes());
        out.push(u8::from(used));
    }
    out.push(u8::from(key.depth.is_some()));
    out.extend(key.depth.unwrap_or_default().to_le_bytes());
    out.extend(code.to_le_bytes());
    let sum = checksum(&out);
    out.extend(sum);
    Some(out)
}

fn write_state(state: &NlPipelineState, out: &mut Vec<u8>) {
    let bias = &state.depth_bias;
    for part in [bias.constant, bias.slope, bias.clamp] {
        out.extend(part.to_le_bytes());
    }
    out.extend([
        state.topology,
        state.cull,
        state.front_face,
        state.fill,
        u8::from(state.depth_test),
        u8::from(state.depth_write),
        state.depth_compare,
        u8::from(state.stencil_test),
    ]);
    for face in [&state.stencil_front, &state.stencil_back] {
        out.extend([face.compare, face.pass, face.depth_fail, face.fail]);
    }
    out.extend([state.stencil_compare_mask, state.stencil_write_mask]);
    for blend in &state.color {
        out.extend([
            u8::from(blend.enabled),
            blend.color_source,
            blend.color_destination,
            blend.color_op,
            blend.alpha_source,
            blend.alpha_destination,
            blend.alpha_op,
            blend.write_mask,
        ]);
    }
}

struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take().map(|[byte]| byte)
    }

    fn flag(&mut self) -> Option<bool> {
        self.byte().map(|byte| byte != 0)
    }
}

/// None for a damaged record.
fn read(record: &[u8; RECORD_BYTES]) -> Option<Recipe> {
    let (summed, sum) = record.split_at(SUMMED_BYTES);
    if sum != checksum(summed) {
        return None;
    }
    let mut fields = Fields(summed);
    let vertex = fields.take()?;
    let has_pixel = fields.flag()?;
    let pixel = fields.take()?;
    let state = read_state(&mut fields)?;
    let attribute_count = usize::from(fields.byte()?);
    let mut attributes = SmallList::new();
    for at in 0..MOST_ATTRIBUTES {
        let attribute = (u32::from_le_bytes(fields.take()?), fields.flag()?);
        if at < attribute_count {
            attributes.push(attribute);
        }
    }
    let color_count = fields.byte()?;
    let mut colors = [(0, false); MAX_COLOR_TARGETS];
    for color in &mut colors {
        *color = (i32::from_le_bytes(fields.take()?), fields.flag()?);
    }
    let has_depth = fields.flag()?;
    let depth = i32::from_le_bytes(fields.take()?);
    let code = u64::from_le_bytes(fields.take()?);
    let key = PipelineKey {
        vertex,
        pixel: has_pixel.then_some(pixel),
        state,
        attributes,
        colors,
        color_count,
        depth: has_depth.then_some(depth),
    };
    Some((key, code))
}

fn read_state(fields: &mut Fields) -> Option<NlPipelineState> {
    // The fields are read in the order written here.
    Some(NlPipelineState {
        depth_bias: NlDepthBias {
            constant: f32::from_le_bytes(fields.take()?),
            slope: f32::from_le_bytes(fields.take()?),
            clamp: f32::from_le_bytes(fields.take()?),
        },
        topology: fields.byte()?,
        cull: fields.byte()?,
        front_face: fields.byte()?,
        fill: fields.byte()?,
        depth_test: fields.flag()?,
        depth_write: fields.flag()?,
        depth_compare: fields.byte()?,
        stencil_test: fields.flag()?,
        stencil_front: read_face(fields)?,
        stencil_back: read_face(fields)?,
        stencil_compare_mask: fields.byte()?,
        stencil_write_mask: fields.byte()?,
        color: {
            let mut color = [NlBlend::default(); 8];
            for blend in &mut color {
                *blend = read_blend(fields)?;
            }
            color
        },
    })
}

fn read_face(fields: &mut Fields) -> Option<NlStencilFace> {
    let [compare, pass, depth_fail, fail] = fields.take()?;
    Some(NlStencilFace {
        compare,
        pass,
        depth_fail,
        fail,
    })
}

fn read_blend(fields: &mut Fields) -> Option<NlBlend> {
    Some(NlBlend {
        enabled: fields.flag()?,
        color_source: fields.byte()?,
        color_destination: fields.byte()?,
        color_op: fields.byte()?,
        alpha_source: fields.byte()?,
        alpha_destination: fields.byte()?,
        alpha_op: fields.byte()?,
        write_mask: fields.byte()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str) -> Self {
            let name = format!("nl-recipes-{}-{name}", std::process::id());
            let file = Self(std::env::temp_dir().join(name));
            let _ = std::fs::remove_file(&file.0);
            file
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Every byte of the state differs, so that a swapped field shows.
    fn key(first: u8) -> PipelineKey {
        let mut next = first;
        let mut byte = || {
            next = next.wrapping_add(1);
            next
        };
        let mut state = NlPipelineState {
            depth_bias: NlDepthBias {
                constant: 1.5,
                slope: -2.5,
                clamp: 3.5,
            },
            depth_test: true,
            stencil_test: true,
            ..Default::default()
        };
        let NlPipelineState {
            topology,
            cull,
            front_face,
            fill,
            depth_compare,
            stencil_compare_mask,
            stencil_write_mask,
            ..
        } = &mut state;
        for field in [
            topology,
            cull,
            front_face,
            fill,
            depth_compare,
            stencil_compare_mask,
            stencil_write_mask,
        ] {
            *field = byte();
        }
        for face in [&mut state.stencil_front, &mut state.stencil_back] {
            *face = NlStencilFace {
                compare: byte(),
                pass: byte(),
                depth_fail: byte(),
                fail: byte(),
            };
        }
        for (at, blend) in state.color.iter_mut().enumerate() {
            *blend = NlBlend {
                enabled: at % 2 == 0,
                color_source: byte(),
                color_destination: byte(),
                color_op: byte(),
                alpha_source: byte(),
                alpha_destination: byte(),
                alpha_op: byte(),
                write_mask: byte(),
            };
        }
        PipelineKey {
            vertex: [first; 16],
            pixel: (first != 0).then_some([first + 1; 16]),
            state,
            attributes: SmallList::from_exact((0..20).map(|at| (at * 3, at % 3 == 0))),
            colors: std::array::from_fn(|at| (at as i32 + 7, at < 3)),
            color_count: 3,
            depth: (first != 0).then_some(61),
        }
    }

    fn opened(file: &TempFile) -> (Recipes, Vec<Recipe>) {
        Recipes::open(&file.0).unwrap()
    }

    #[test]
    fn pipelines_come_back_in_order() {
        let file = TempFile::new("order");
        let (mut recipes, none) = opened(&file);
        assert!(none.is_empty());
        recipes.add(&key(0), 7);
        recipes.add(&key(9), 8);
        recipes.add(&key(0), 7);
        drop(recipes);
        let (mut recipes, both) = opened(&file);
        assert!(both == [(key(0), 7), (key(9), 8)]);
        recipes.add(&key(20), 9);
        drop(recipes);
        assert!(opened(&file).1 == [(key(0), 7), (key(9), 8), (key(20), 9)]);
    }

    #[test]
    fn a_pipeline_is_noted_again_when_its_shaders_change() {
        let file = TempFile::new("shaders");
        opened(&file).0.add(&key(4), 1);
        let (mut recipes, _) = opened(&file);
        recipes.add(&key(4), 2);
        recipes.add(&key(4), 2);
        drop(recipes);
        assert!(opened(&file).1 == [(key(4), 1), (key(4), 2)]);
    }

    #[test]
    fn a_damaged_record_is_left_out_and_a_short_one_cut_off() {
        let file = TempFile::new("damaged");
        let (mut recipes, _) = opened(&file);
        recipes.add(&key(1), 1);
        recipes.add(&key(2), 1);
        recipes.add(&key(3), 1);
        drop(recipes);
        let mut bytes = std::fs::read(&file.0).unwrap();
        bytes[MAGIC.len() + 5] ^= 1;
        bytes.pop();
        std::fs::write(&file.0, &bytes).unwrap();
        let (mut recipes, left) = opened(&file);
        assert!(left == [(key(2), 1)]);
        recipes.add(&key(5), 1);
        drop(recipes);
        assert!(opened(&file).1 == [(key(2), 1), (key(5), 1)]);
    }
}
