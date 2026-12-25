//! Turns one stage's program into the body of its `main`: the control flow,
//! the exports and what every clause shares.

use std::collections::BTreeSet;
use std::fmt::{self, Write};

use crate::alu::CubeTaint;
use crate::stage::{NlSamplerEntry, NlUniformBlockRef};

pub(crate) const CHANNELS: [char; 4] = ['x', 'y', 'z', 'w'];

// Component selections past the four channels.
pub(crate) const SELECT_ZERO: u32 = 4;
pub(crate) const SELECT_ONE: u32 = 5;
const SELECT_MASKED: u32 = 7;

const CF_NOP: u32 = 0x00;
const CF_TEX: u32 = 0x01;
const CF_LOOP_END: u32 = 0x05;
const CF_LOOP_START_DX10: u32 = 0x06;
const CF_LOOP_START_NO_AL: u32 = 0x07;
const CF_LOOP_BREAK: u32 = 0x09;
const CF_JUMP: u32 = 0x0A;
const CF_PUSH: u32 = 0x0B;
const CF_PUSH_ELSE: u32 = 0x0C;
const CF_ELSE: u32 = 0x0D;
const CF_POP: u32 = 0x0E;
const CF_CALL_FS: u32 = 0x13;
const CF_RETURN: u32 = 0x14;
const CF_WAIT_ACK: u32 = 0x19;
const CF_EXPORT: u32 = 0x27;
const CF_EXPORT_DONE: u32 = 0x28;

const CF_TYPE_PLAIN: u32 = 0;
const CF_TYPE_EXPORT: u32 = 1;

const EXPORT_PIXEL: u32 = 0;
const EXPORT_POSITION: u32 = 1;
const EXPORT_PARAMETER: u32 = 2;
const POSITION_BASE: u32 = 60;
const DEPTH_BASE: u32 = 61;
const COLOR_TARGETS: u32 = 8;
const VARYING_EXPORTS: u32 = 32;
const MAX_SEMANTIC: u32 = 32;
const UNLINKED_SEMANTIC: u32 = 0xFF;

/// Why a shader could not be translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderError {
    /// Short and stable.
    pub reason: String,
    /// Stage, instruction offset and raw words; empty when none applies.
    pub place: String,
}

impl ShaderError {
    pub(crate) fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            place: String::new(),
        }
    }
}

impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)?;
        if !self.place.is_empty() {
            write!(f, " ({})", self.place)?;
        }
        Ok(())
    }
}

impl std::error::Error for ShaderError {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Vertex,
    Pixel,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Vertex => "vertex",
            Stage::Pixel => "pixel",
        }
    }

    pub(crate) fn fail(
        self,
        reason: impl Into<String>,
        offset: usize,
        first: u32,
        second: u32,
    ) -> ShaderError {
        ShaderError {
            reason: reason.into(),
            place: format!(
                "{} byte {offset:#x} raw={first:#010x}:{second:#010x}",
                self.name()
            ),
        }
    }
}

/// Appends `value` unless it is there already, and returns where it is.
pub(crate) fn add_unique<T: PartialEq>(values: &mut Vec<T>, value: T) -> usize {
    values
        .iter()
        .position(|held| *held == value)
        .unwrap_or_else(|| {
            values.push(value);
            values.len() - 1
        })
}

pub(crate) fn selected(value: &str, selection: u32) -> Result<String, ShaderError> {
    match selection {
        0..=3 => Ok(format!("{value}.{}", CHANNELS[selection as usize])),
        SELECT_ZERO | SELECT_MASKED => Ok("0.0".into()),
        SELECT_ONE => Ok("1.0".into()),
        _ => Err(ShaderError::new(format!(
            "unsupported component selection {selection}"
        ))),
    }
}

/// Writes `value`, a vec4 expression, to the register channels the four
/// selections choose; a masked selection leaves its channel alone.
pub(crate) fn write_selected(
    out: &mut String,
    target: &str,
    value: &str,
    selections: u32,
) -> Result<(), ShaderError> {
    let selections = [0, 3, 6, 9].map(|shift| (selections >> shift) & 7);
    if selections == [0, 1, 2, 3] {
        _ = writeln!(out, "  {target} = {value};");
        return Ok(());
    }
    _ = writeln!(out, "  {{ vec4 t = {value};");
    for (channel, selection) in CHANNELS.into_iter().zip(selections) {
        if selection != SELECT_MASKED {
            let chosen = selected("t", selection)?;
            _ = writeln!(out, "    {target}.{channel} = {chosen};");
        }
    }
    out.push_str("  }\n");
    Ok(())
}

pub(crate) struct Emitter<'a> {
    pub(crate) stage: Stage,
    pub(crate) program: &'a [u8],
    /// The conventions of the one-stage entry points: uniform blocks in one
    /// storage buffer, sampler entries with a kind, and the hardware's
    /// behaviour where the combined path approximates it.
    pub(crate) per_stage: bool,
    /// Semantic id of each vertex parameter export, when exports link by it.
    pub(crate) parameter_semantics: Option<Vec<u32>>,
    pub(crate) output_semantics: Vec<u32>,
    pub(crate) color_outputs: Vec<u32>,
    pub(crate) samplers: Vec<u32>,
    pub(crate) sampler_entries: Vec<NlSamplerEntry>,
    pub(crate) uniform_blocks: Vec<NlUniformBlockRef>,
    pub(crate) block_ids: Vec<u32>,
    pub(crate) computed_block_index: bool,
    pub(crate) kcache: [u32; 2],
    pub(crate) kcache_banks: [u32; 2],
    pub(crate) group_index: u32,
    pub(crate) loop_count: u32,
    pub(crate) open_loops: Vec<u32>,
    pub(crate) helpers_used: u32,
    pub(crate) last_predicate: Option<String>,
    pub(crate) cube_taint: CubeTaint,
    pub(crate) cube_groups: u32,
    pub(crate) cube_samples: u32,
    /// Units read as cube map arrays.
    pub(crate) cube_index_units: BTreeSet<u32>,
}

impl<'a> Emitter<'a> {
    pub(crate) fn new(stage: Stage, program: &'a [u8]) -> Self {
        Self {
            stage,
            program,
            per_stage: false,
            parameter_semantics: None,
            output_semantics: Vec::new(),
            color_outputs: Vec::new(),
            samplers: Vec::new(),
            sampler_entries: Vec::new(),
            uniform_blocks: Vec::new(),
            block_ids: Vec::new(),
            computed_block_index: false,
            kcache: [0; 2],
            kcache_banks: [0; 2],
            group_index: 0,
            loop_count: 0,
            open_loops: Vec::new(),
            helpers_used: 0,
            last_predicate: None,
            cube_taint: CubeTaint::default(),
            cube_groups: 0,
            cube_samples: 0,
            cube_index_units: BTreeSet::new(),
        }
    }

    pub(crate) fn word(&self, offset: usize) -> Result<u32, ShaderError> {
        self.program
            .get(offset..)
            .and_then(|rest| rest.first_chunk())
            .map(|bytes| u32::from_le_bytes(*bytes))
            .ok_or_else(|| ShaderError {
                reason: "truncated program".into(),
                place: format!("{} byte {offset}", self.stage.name()),
            })
    }

    pub(crate) fn emit(&mut self, out: &mut String) -> Result<(), ShaderError> {
        for cf_offset in (0..self.program.len() / 8).map(|index| index * 8) {
            let w0 = self.word(cf_offset)?;
            let w1 = self.word(cf_offset + 4)?;
            let kind = (w1 >> 28) & 3;
            let opcode = (w1 >> 23) & 0x7F;
            match kind {
                CF_TYPE_PLAIN => self.emit_control(out, cf_offset, w0, w1)?,
                CF_TYPE_EXPORT => {
                    if opcode != CF_EXPORT && opcode != CF_EXPORT_DONE {
                        return Err(self.unsupported_cf(cf_offset, w0, w1));
                    }
                    self.emit_export(out, w0, w1)?;
                }
                _ => self.emit_alu(out, w0, w1)?,
            }
            let last = matches!(kind, CF_TYPE_PLAIN | CF_TYPE_EXPORT) && (w1 >> 21) & 1 != 0;
            if last || (opcode == CF_RETURN && kind == CF_TYPE_PLAIN) {
                break;
            }
        }
        if self.per_stage && self.cube_groups != 0 && self.cube_samples == 0 {
            return Err(ShaderError::new("cube result not tied to a sample"));
        }
        Ok(())
    }

    fn unsupported_cf(&self, cf_offset: usize, w0: u32, w1: u32) -> ShaderError {
        let opcode = (w1 >> 23) & 0x7F;
        let reason = format!("unsupported CF opcode {opcode:#x}");
        self.stage.fail(reason, cf_offset, w0, w1)
    }

    fn emit_control(
        &mut self,
        out: &mut String,
        cf_offset: usize,
        w0: u32,
        w1: u32,
    ) -> Result<(), ShaderError> {
        match (w1 >> 23) & 0x7F {
            CF_NOP | CF_JUMP | CF_CALL_FS | CF_RETURN | CF_WAIT_ACK => {}
            CF_PUSH | CF_PUSH_ELSE => {
                out.push_str("  execStack[execStackIndex++] = execActive;\n");
            }
            CF_ELSE => {
                out.push_str("  if (execStack[execStackIndex - 1]) execActive = !execActive;\n")
            }
            CF_POP => {
                let count = w1 & 7;
                _ = writeln!(
                    out,
                    "  execStackIndex -= {count}; execActive = execStack[execStackIndex];"
                );
            }
            CF_TEX => self.emit_texture(out, w0, w1)?,
            // These loops have no counter: they run until a break, and only
            // while the invocation is active.
            CF_LOOP_START_DX10 | CF_LOOP_START_NO_AL => {
                let number = self.loop_count;
                self.loop_count += 1;
                self.open_loops.push(number);
                _ = writeln!(out, "  int loopStack{number} = execStackIndex;");
                out.push_str("  while (execActive) {\n");
            }
            CF_LOOP_END => {
                if self.open_loops.pop().is_none() {
                    let reason = "loop end without start";
                    return Err(self.stage.fail(reason, cf_offset, w0, w1));
                }
                out.push_str("  }\n");
            }
            CF_LOOP_BREAK => {
                let Some(number) = self.open_loops.last() else {
                    let reason = "loop break outside loop";
                    return Err(self.stage.fail(reason, cf_offset, w0, w1));
                };
                _ = writeln!(
                    out,
                    "  if (execActive) {{ execStackIndex = loopStack{number}; break; }}"
                );
            }
            _ => return Err(self.unsupported_cf(cf_offset, w0, w1)),
        }
        Ok(())
    }

    fn emit_export(&mut self, out: &mut String, w0: u32, w1: u32) -> Result<(), ShaderError> {
        let base = w0 & 0x1FFF;
        let kind = (w0 >> 13) & 3;
        let gpr = (w0 >> 15) & 0x7F;
        let burst = ((w1 >> 17) & 0xF) + 1;
        out.push_str("  if (execActive) {\n");
        for i in 0..burst {
            let source = format!("R[{}]", gpr + i);
            let target = match self.stage {
                Stage::Vertex => self.vertex_target(kind, base + i)?,
                Stage::Pixel => self.pixel_target(kind, base + i)?,
            };
            match target {
                Target::Variable(name) => write_selected(out, &name, &source, w1 & 0xFFF)?,
                Target::Depth => _ = writeln!(out, "  gl_FragDepth = {source}.x;"),
                Target::Unused => {}
            }
        }
        out.push_str("  }\n");
        Ok(())
    }

    fn vertex_target(&mut self, kind: u32, base: u32) -> Result<Target, ShaderError> {
        match (kind, &self.parameter_semantics) {
            (EXPORT_POSITION, _) if base == POSITION_BASE => {
                Ok(Target::Variable("gl_Position".into()))
            }
            (EXPORT_PARAMETER, None) if base < VARYING_EXPORTS => {
                Ok(Target::Variable(format!("v{base}")))
            }
            (EXPORT_PARAMETER, Some(semantics)) => {
                let Some(&semantic) = semantics.get(base as usize) else {
                    return Err(ShaderError::new("parameter export without semantic id"));
                };
                if semantic == UNLINKED_SEMANTIC {
                    return Ok(Target::Unused);
                }
                if semantic >= MAX_SEMANTIC {
                    return Err(ShaderError::new("semantic id out of range"));
                }
                add_unique(&mut self.output_semantics, semantic);
                Ok(Target::Variable(format!("v{semantic}")))
            }
            _ => Err(ShaderError::new(format!(
                "unsupported vertex export type={kind} base={base}"
            ))),
        }
    }

    fn pixel_target(&mut self, kind: u32, base: u32) -> Result<Target, ShaderError> {
        match kind {
            EXPORT_PIXEL if base < COLOR_TARGETS => {
                add_unique(&mut self.color_outputs, base);
                Ok(Target::Variable(format!("outColor{base}")))
            }
            EXPORT_PIXEL | EXPORT_POSITION if base == DEPTH_BASE => Ok(Target::Depth),
            _ => Err(ShaderError::new(format!(
                "unsupported pixel export type={kind} base={base}"
            ))),
        }
    }
}

enum Target {
    Variable(String),
    Depth,
    Unused,
}
