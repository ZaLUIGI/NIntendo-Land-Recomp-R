//! The file of found shaders that the other shader commands read.
//! Little-endian words; every list and blob is preceded by its length.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

use crate::shader::{RawShader, Reflection, ShaderVar, Stage};

const MAGIC: u32 = 0x4E57_3752;
const VERSION: u32 = 1;
/// Longer lengths are damage.
const LARGEST_BLOB: u32 = 64 * 1024 * 1024;
const MOST_RECORDS: u32 = 1 << 20;

fn put_word(out: &mut impl Write, value: u32) -> io::Result<()> {
    out.write_all(&value.to_le_bytes())
}

fn put_blob(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    put_word(out, bytes.len() as u32)?;
    out.write_all(bytes)
}

fn put_table(out: &mut impl Write, table: &[ShaderVar]) -> io::Result<()> {
    put_word(out, table.len() as u32)?;
    for var in table {
        put_blob(out, &var.name)?;
        for value in [var.kind, var.count, var.location, var.block] {
            put_word(out, value)?;
        }
    }
    Ok(())
}

pub fn write_corpus(mut out: impl Write, shaders: &[RawShader]) -> io::Result<()> {
    put_word(&mut out, MAGIC)?;
    put_word(&mut out, VERSION)?;
    put_word(&mut out, shaders.len() as u32)?;
    for shader in shaders {
        out.write_all(&[shader.stage as u8])?;
        put_blob(&mut out, &shader.regs)?;
        put_blob(&mut out, &shader.program)?;
        put_blob(&mut out, &shader.origin)?;
        let reflection = &shader.reflection;
        put_table(&mut out, &reflection.blocks)?;
        put_table(&mut out, &reflection.vars)?;
        put_table(&mut out, &reflection.samplers)?;
        put_table(&mut out, &reflection.attribs)?;
    }
    out.flush()
}

pub fn store_corpus(path: &Path, shaders: &[RawShader]) -> io::Result<()> {
    write_corpus(BufWriter::new(File::create(path)?), shaders)
}

fn word(input: &mut impl Read) -> Option<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes).ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn blob(input: &mut impl Read) -> Option<Vec<u8>> {
    let size = word(input).filter(|&size| size <= LARGEST_BLOB)?;
    let mut bytes = Vec::new();
    input.take(size.into()).read_to_end(&mut bytes).ok()?;
    (bytes.len() == size as usize).then_some(bytes)
}

fn record_count(input: &mut impl Read) -> Option<u32> {
    word(input).filter(|&count| count <= MOST_RECORDS)
}

fn table(input: &mut impl Read) -> Option<Vec<ShaderVar>> {
    let count = record_count(input)?;
    let mut var = || {
        Some(ShaderVar {
            name: blob(input)?,
            kind: word(input)?,
            count: word(input)?,
            location: word(input)?,
            block: word(input)?,
        })
    };
    (0..count).map(|_| var()).collect()
}

fn shader(input: &mut impl Read) -> Option<RawShader> {
    let mut stage = [0];
    input.read_exact(&mut stage).ok()?;
    Some(RawShader {
        stage: Stage::from_code(stage[0])?,
        regs: blob(input)?,
        program: blob(input)?,
        origin: blob(input)?,
        reflection: Reflection {
            blocks: table(input)?,
            vars: table(input)?,
            samplers: table(input)?,
            attribs: table(input)?,
        },
    })
}

/// The shaders of a corpus, or nothing if any of it is damaged.
pub fn read_corpus(mut input: impl Read) -> Option<Vec<RawShader>> {
    if word(&mut input)? != MAGIC || word(&mut input)? != VERSION {
        return None;
    }
    let count = record_count(&mut input)?;
    (0..count).map(|_| shader(&mut input)).collect()
}

pub fn load_corpus(path: &Path) -> Option<Vec<RawShader>> {
    read_corpus(BufReader::new(File::open(path).ok()?))
}
