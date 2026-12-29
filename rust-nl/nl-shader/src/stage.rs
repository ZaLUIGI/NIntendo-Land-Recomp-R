//! The entry points: a whole GLSL shader from a stage's registers and program.
//!
//! The one-stage shaders follow SDL_GPU binding conventions:
//! - VS uniforms: set=1, binding=0 `VsRegs { vec4 c[256]; }` and binding=1
//!   `VsDraw { ivec4 block_base[4]; vec4 clip_adjust; }`
//! - PS uniforms: set=3, binding=0 `PsRegs { vec4 c[256]; }` and binding=1
//!   `PsDraw { ivec4 block_base[4]; vec4 alpha_test; }`
//! - `block_base` is the first vec4 of block k in the stage's block buffer, at
//!   `[k / 4][k % 4]`.
//! - The vertex shader ends with
//!   `z = z * clip_adjust.x + w * clip_adjust.y`, so the renderer picks the
//!   depth convention per draw.
//! - `alpha_test.x` is the compare function (0 never, 1 less, 2 equal,
//!   3 less or equal, 4 greater, 5 not equal, 6 greater or equal, 7 always)
//!   and `.y` the reference; a shader that exports no colour 0 is not tested.
//! - Samplers are in set 0 (VS) or 2 (PS), bound by their index in `samplers`.
//! - All the uniform blocks a stage reads share one read-only storage buffer
//!   of vec4 in the sampler set, bound after the samplers. It holds the
//!   blocks' bytes as they sit in guest memory, so a word is read with no
//!   swap; a fetch's own byte-order field is applied on top of that.
//! - Vertex inputs are `location = slot` uvec4: the four register words of the
//!   attribute.
//! - Vertex outputs and pixel inputs sit at `location = semantic id`, so the
//!   stages link without knowing each other. Colour targets are at
//!   `location = target`.

use std::env;
use std::fmt::Write;

use crate::emitter::{Emitter, ShaderError, Stage, selected};
use crate::fetch::{NlVertexInput, parse_fetch_shader};
use crate::texture::declare_sampler;

/// A vertex attribute register of the one-stage vertex shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NlVertexSlot {
    /// Index in the semantic table, and the GLSL location.
    pub slot: u32,
    /// Semantic id held in that table entry.
    pub semantic: u32,
}

/// cbindgen:prefix-with-name
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlSamplerKind {
    Plain2D,
    DepthCompare2D,
    Cube,
    CubeArray,
    Volume,
    Array2D,
}

/// A texture unit seen through one sampler and kind; a unit sampled in two ways
/// has two entries. The binding is the entry's index in the stage's list.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NlSamplerEntry {
    pub unit: u32,
    /// The slot of the sampler, nearly always the unit's own.
    pub sampler: u32,
    pub kind: NlSamplerKind,
}

/// A pixel shader input; input i lands in register i.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NlPixelInput {
    /// The GLSL location.
    pub semantic: u32,
    /// Which constant stands in when no vertex output feeds the input.
    pub default_value: u32,
    pub flat: bool,
    /// Interpolated without perspective.
    pub linear: bool,
    pub centroid: bool,
    /// The fragment position, not a vertex output.
    pub position: bool,
}

/// One vector of a uniform block that the combined shaders read.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NlUniformBlockRef {
    pub block: u32,
    pub vector: u32,
}

#[derive(Clone, Debug, Default)]
pub struct VertexStage {
    pub glsl: String,
    pub input_slots: Vec<NlVertexSlot>,
    /// Parameter exports, by location.
    pub output_semantics: Vec<u32>,
    pub samplers: Vec<NlSamplerEntry>,
    /// Block ids read, ascending.
    pub uniform_blocks: Vec<u32>,
    /// Some block read takes its index from a register.
    pub computed_block_index: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PixelStage {
    pub glsl: String,
    pub inputs: Vec<NlPixelInput>,
    /// Exported colour targets.
    pub color_outputs: Vec<u32>,
    pub samplers: Vec<NlSamplerEntry>,
    /// Block ids read, ascending.
    pub uniform_blocks: Vec<u32>,
    /// Some block read takes its index from a register.
    pub computed_block_index: bool,
}

/// A vertex and pixel shader translated as a pair.
#[derive(Clone, Debug, Default)]
pub struct Translation {
    pub vertex_inputs: Vec<NlVertexInput>,
    /// Texture units the pixel shader reaches, in binding order.
    pub ps_sampler_slots: Vec<u32>,
    pub vertex_uniform_blocks: Vec<NlUniformBlockRef>,
    pub fragment_uniform_blocks: Vec<NlUniformBlockRef>,
    pub vertex_glsl: String,
    pub fragment_glsl: String,
}

// Positions in the register blocks.
const VS_OUT_ID_COUNT: usize = 3;
const VS_OUT_ID_FIRST: usize = 4;
const VS_OUT_ID_WORDS: u32 = 10;
const VS_SEMANTIC_COUNT: usize = 16;
const VS_SEMANTIC_FIRST: usize = 17;
const PS_CONTROL0: usize = 2;
const PS_CONTROL1: usize = 3;
const PS_INPUT_FIRST: usize = 5;

const SEMANTIC_ENTRIES: u32 = 32;
const UNUSED_SEMANTIC: u32 = 0xFF;
const PS_INTERPOLANT_COUNT_MASK: u32 = 0x3F;
const MAX_ATTRIBUTES: usize = 64;
const COMBINED_VARYINGS: u32 = 30;

// Vertex formats, named by their components.
const FORMAT_32: u32 = 13;
const FORMAT_32_FLOAT: u32 = 14;
const FORMAT_32_32: u32 = 29;
const FORMAT_32_32_FLOAT: u32 = 30;
const FORMAT_32_32_32: u32 = 47;
const FORMAT_32_32_32_FLOAT: u32 = 48;
const FORMAT_32_32_32_32: u32 = 34;
const FORMAT_32_32_32_32_FLOAT: u32 = 35;

const STAGE_LOCALS: &str = "  vec4 R[128]; vec4 PV=vec4(0.0); float PS=0.0; ivec4 AR=ivec4(0);
  bool execActive=true, predicateState=false; bool execStack[16]; int execStackIndex=0;
";
const CLEAR_REGISTERS: &str = "  for (int i = 0; i < 128; ++i) R[i] = vec4(0.0);\n";
const VERTEX_INDICES: &str =
    "  R[0] = vec4(intBitsToFloat(gl_VertexIndex), 0.0, 0.0, intBitsToFloat(gl_InstanceIndex));\n";

/// The alpha test of the output stage, on colour 0; the compare function and
/// reference value come from the draw.
const ALPHA_TEST: &str = "  {
    float a = outColor0.w;
    float r = alpha_test.y;
    bool pass = true;
    switch (int(alpha_test.x)) {
    case 0: pass = false; break;
    case 1: pass = a < r; break;
    case 2: pass = a == r; break;
    case 3: pass = a <= r; break;
    case 4: pass = a > r; break;
    case 5: pass = a != r; break;
    case 6: pass = a >= r; break;
    default: break;
    }
    if (!pass) discard;
  }
";

fn register(regs: &[u32], index: usize) -> u32 {
    regs.get(index).copied().unwrap_or(0)
}

fn vertex_slots(regs: &[u32]) -> Vec<NlVertexSlot> {
    let count = register(regs, VS_SEMANTIC_COUNT).min(SEMANTIC_ENTRIES);
    (0..count)
        .map(|slot| NlVertexSlot {
            slot,
            semantic: register(regs, VS_SEMANTIC_FIRST + slot as usize) & 0xFF,
        })
        .filter(|entry| entry.semantic != UNUSED_SEMANTIC)
        .collect()
}

/// Semantic id of each vertex parameter export, four to a register word.
fn parameter_semantics(regs: &[u32]) -> Vec<u32> {
    let words = register(regs, VS_OUT_ID_COUNT).min(VS_OUT_ID_WORDS);
    (0..words as usize)
        .flat_map(|index| register(regs, VS_OUT_ID_FIRST + index).to_le_bytes())
        .map(u32::from)
        .collect()
}

fn pixel_inputs(regs: &[u32]) -> Result<Vec<NlPixelInput>, ShaderError> {
    let control0 = register(regs, PS_CONTROL0);
    let has_position = (control0 >> 8) & 1 != 0;
    let position_index = (control0 >> 10) & 0x1F;
    if (control0 >> 15) & 0xF != 0 {
        return Err(ShaderError::new("generated pixel parameter"));
    }
    if (register(regs, PS_CONTROL1) >> 8) & 1 != 0 {
        return Err(ShaderError::new("front face input"));
    }
    // The count the hardware reads; the separate count word of the register
    // block is not always set to match it.
    let count = (control0 & PS_INTERPOLANT_COUNT_MASK).min(SEMANTIC_ENTRIES);
    (0..count)
        .map(|index| {
            let control = register(regs, PS_INPUT_FIRST + index as usize);
            let bit = |at: u32| (control >> at) & 1 != 0;
            let input = NlPixelInput {
                semantic: control & 0xFF,
                default_value: (control >> 8) & 3,
                flat: bit(10),
                linear: bit(12),
                centroid: bit(11),
                position: has_position && index == position_index,
            };
            let unused = input.position || input.semantic == UNUSED_SEMANTIC;
            if !unused && input.semantic >= SEMANTIC_ENTRIES {
                return Err(ShaderError::new("semantic id out of range"));
            }
            Ok(input)
        })
        .collect()
}

fn sorted(mut values: Vec<u32>) -> Vec<u32> {
    values.sort_unstable();
    values
}

struct Bindings {
    uniform_set: u32,
    uniform_name: &'static str,
    draw_name: &'static str,
    draw_member: &'static str,
    resource_set: u32,
    block_name: &'static str,
}

/// Everything a stage binds besides its inputs and outputs: the register
/// constants and the stage's own parameters, the samplers and the storage
/// buffer of uniform blocks.
fn declare_resources(glsl: &mut String, bindings: Bindings, emitter: &Emitter) {
    let Bindings {
        uniform_set,
        uniform_name,
        draw_name,
        draw_member,
        resource_set,
        block_name,
    } = bindings;
    // The draw's parameters are apart from the registers, which alone fill the
    // 4 KiB that some graphics APIs allow one uniform buffer.
    _ = writeln!(
        glsl,
        "layout(std140, set={uniform_set}, binding=0) uniform {uniform_name} {{ vec4 c[256]; }};\n\
         layout(std140, set={uniform_set}, binding=1) uniform {draw_name} \
         {{ ivec4 block_base[4]; {draw_member}; }};"
    );
    for (binding, &entry) in emitter.sampler_entries.iter().enumerate() {
        declare_sampler(glsl, resource_set, binding, entry);
    }
    if !emitter.block_ids.is_empty() {
        let binding = emitter.sampler_entries.len();
        _ = writeln!(
            glsl,
            "layout(std430, set={resource_set}, binding={binding}) \
             readonly buffer {block_name} {{ vec4 v[]; }};"
        );
    }
}

pub fn translate_latte_vertex(regs: &[u32], program: &[u8]) -> Result<VertexStage, ShaderError> {
    let input_slots = vertex_slots(regs);
    let mut emitter = Emitter::new(Stage::Vertex, program);
    emitter.per_stage = true;
    emitter.parameter_semantics = Some(parameter_semantics(regs));
    let mut body = String::new();
    emitter.emit(&mut body)?;
    let output_semantics = sorted(std::mem::take(&mut emitter.output_semantics));

    let mut glsl = String::from("#version 450\n");
    for NlVertexSlot { slot, .. } in &input_slots {
        _ = writeln!(glsl, "layout(location={slot}) in uvec4 a{slot};");
    }
    for semantic in &output_semantics {
        _ = writeln!(glsl, "layout(location={semantic}) out vec4 v{semantic};");
    }
    let bindings = Bindings {
        uniform_set: 1,
        uniform_name: "VsRegs",
        draw_name: "VsDraw",
        draw_member: "vec4 clip_adjust",
        resource_set: 0,
        block_name: "VsBlocks",
    };
    declare_resources(&mut glsl, bindings, &emitter);
    glsl.push_str(&emitter.helper_functions());
    glsl.push_str("void main() {\n");
    glsl.extend([STAGE_LOCALS, CLEAR_REGISTERS, VERTEX_INDICES]);
    for NlVertexSlot { slot, .. } in &input_slots {
        let register = slot + 1;
        _ = writeln!(glsl, "  R[{register}] = uintBitsToFloat(a{slot});");
    }
    glsl.push_str(&body);
    glsl.push_str(
        "  gl_Position.z = gl_Position.z * clip_adjust.x + gl_Position.w * clip_adjust.y;\n}\n",
    );
    Ok(VertexStage {
        glsl,
        input_slots,
        output_semantics,
        uniform_blocks: sorted(emitter.block_ids),
        samplers: emitter.sampler_entries,
        computed_block_index: emitter.computed_block_index,
    })
}

/// A pixel input no vertex output can feed: the hardware supplies a default.
fn default_input_value(selector: u32) -> &'static str {
    [
        "vec4(0.0, 0.0, 0.0, 0.0)",
        "vec4(0.0, 0.0, 0.0, 1.0)",
        "vec4(1.0, 1.0, 1.0, 0.0)",
        "vec4(1.0, 1.0, 1.0, 1.0)",
    ][(selector & 3) as usize]
}

fn declare_pixel_inputs(glsl: &mut String, inputs: &[NlPixelInput]) {
    let mut declared = Vec::new();
    for input in inputs {
        let semantic = input.semantic;
        if input.position || semantic == UNUSED_SEMANTIC || declared.contains(&semantic) {
            continue;
        }
        declared.push(semantic);
        let centroid = if input.centroid { "centroid " } else { "" };
        let interpolation = if input.flat {
            "flat "
        } else if input.linear {
            "noperspective "
        } else {
            ""
        };
        _ = writeln!(
            glsl,
            "layout(location={semantic}) {centroid}in {interpolation}vec4 v{semantic};"
        );
    }
}

pub fn translate_latte_pixel(regs: &[u32], program: &[u8]) -> Result<PixelStage, ShaderError> {
    let inputs = pixel_inputs(regs)?;
    let mut emitter = Emitter::new(Stage::Pixel, program);
    emitter.per_stage = true;
    let mut body = String::new();
    emitter.emit(&mut body)?;
    let color_outputs = sorted(std::mem::take(&mut emitter.color_outputs));

    let mut glsl = String::from("#version 450\n");
    declare_pixel_inputs(&mut glsl, &inputs);
    for target in &color_outputs {
        _ = writeln!(glsl, "layout(location={target}) out vec4 outColor{target};");
    }
    let bindings = Bindings {
        uniform_set: 3,
        uniform_name: "PsRegs",
        draw_name: "PsDraw",
        draw_member: "vec4 alpha_test",
        resource_set: 2,
        block_name: "PsBlocks",
    };
    declare_resources(&mut glsl, bindings, &emitter);
    glsl.push_str(&emitter.helper_functions());
    glsl.push_str("void main() {\n");
    glsl.extend([STAGE_LOCALS, CLEAR_REGISTERS]);
    for (index, input) in inputs.iter().enumerate() {
        _ = write!(glsl, "  R[{index}] = ");
        if input.position {
            glsl.push_str("gl_FragCoord");
        } else if input.semantic == UNUSED_SEMANTIC {
            glsl.push_str(default_input_value(input.default_value));
        } else {
            _ = write!(glsl, "v{}", input.semantic);
        }
        glsl.push_str(";\n");
    }
    glsl.push_str(&body);
    if color_outputs.contains(&0) {
        glsl.push_str(ALPHA_TEST);
    }
    glsl.push_str("}\n");
    Ok(PixelStage {
        glsl,
        inputs,
        color_outputs,
        uniform_blocks: sorted(emitter.block_ids),
        samplers: emitter.sampler_entries,
        computed_block_index: emitter.computed_block_index,
    })
}

fn components(format: u32) -> Result<u32, ShaderError> {
    match format {
        FORMAT_32 | FORMAT_32_FLOAT => Ok(1),
        FORMAT_32_32 | FORMAT_32_32_FLOAT => Ok(2),
        FORMAT_32_32_32 | FORMAT_32_32_32_FLOAT => Ok(3),
        FORMAT_32_32_32_32 | FORMAT_32_32_32_32_FLOAT => Ok(4),
        _ => Err(ShaderError::new(format!(
            "unsupported vertex format {format}"
        ))),
    }
}

fn vertex_inputs(program: &[u8]) -> Result<Vec<NlVertexInput>, ShaderError> {
    parse_fetch_shader(program, [0; 2])
        .and_then(|found| {
            let fits = found.len() <= MAX_ATTRIBUTES;
            fits.then_some(found)
                .ok_or_else(|| "too many vertex attributes".into())
        })
        .map_err(|reason| ShaderError {
            reason,
            place: "fetch".into(),
        })
}

fn debug_switch(name: &str) -> bool {
    env::var_os(name).is_some()
}

/// The semantic table of the vertex registers, empty when they stop short.
fn semantic_table(vs_regs: &[u32]) -> &[u32] {
    let table = vs_regs.get(VS_SEMANTIC_FIRST..).unwrap_or(&[]);
    let count = register(vs_regs, VS_SEMANTIC_COUNT).min(SEMANTIC_ENTRIES);
    &table[..table.len().min(count as usize)]
}

fn combined_vertex(
    vs_regs: &[u32],
    program: &[u8],
    result: &mut Translation,
) -> Result<(), ShaderError> {
    let mut emitter = Emitter::new(Stage::Vertex, program);
    let mut body = String::new();
    emitter.emit(&mut body)?;

    let glsl = &mut result.vertex_glsl;
    glsl.push_str("#version 450\n");
    for input in &result.vertex_inputs {
        let count = components(input.data_format)?;
        let kind = match count {
            1 => "float".to_owned(),
            _ => format!("vec{count}"),
        };
        let semantic = input.semantic;
        _ = writeln!(glsl, "layout(location={semantic}) in {kind} a{semantic};");
    }
    for location in 0..COMBINED_VARYINGS {
        _ = writeln!(glsl, "layout(location={location}) out vec4 v{location};");
    }
    let blocks = emitter.uniform_blocks.len().max(1);
    _ = writeln!(
        glsl,
        "layout(std140, set=1, binding=0) uniform VsRegs {{ vec4 c[256]; vec4 b[{blocks}]; }};"
    );
    glsl.push_str("void main() {\n");
    glsl.extend([STAGE_LOCALS, CLEAR_REGISTERS, VERTEX_INDICES]);
    let table = semantic_table(vs_regs);
    for input in &result.vertex_inputs {
        let semantic = input.semantic;
        let gpr = table
            .iter()
            .position(|entry| entry & 0xFF == semantic)
            .map_or(semantic + 1, |index| index as u32 + 1);
        let name = format!("a{semantic}");
        let channels = input
            .select
            .iter()
            .map(|&select| selected(&name, select))
            .collect::<Result<Vec<_>, _>>()?
            .join(", ");
        _ = writeln!(glsl, "  R[{gpr}] = vec4({channels});");
    }
    glsl.push_str(&body);
    if debug_switch("NWIIU_GPU_DEBUG_SOLID") || debug_switch("NWIIU_GPU_DEBUG_VERTEX") {
        glsl.push_str(
            "  const vec2 debugPositions[4] = vec2[4](vec2(-1.0,-1.0),vec2(1.0,-1.0),\
             vec2(-1.0,1.0),vec2(1.0,1.0));\n  \
             gl_Position = vec4(debugPositions[gl_VertexIndex & 3],0.0,1.0);\n",
        );
    }
    glsl.push_str("}\n");
    result.vertex_uniform_blocks = emitter.uniform_blocks;
    Ok(())
}

fn combined_pixel(program: &[u8], result: &mut Translation) -> Result<(), ShaderError> {
    let mut emitter = Emitter::new(Stage::Pixel, program);
    let mut body = String::new();
    emitter.emit(&mut body)?;

    let glsl = &mut result.fragment_glsl;
    glsl.push_str("#version 450\n");
    for location in 0..COMBINED_VARYINGS {
        _ = writeln!(glsl, "layout(location={location}) in vec4 v{location};");
    }
    let blocks = emitter.uniform_blocks.len().max(1);
    _ = writeln!(
        glsl,
        "layout(location=0) out vec4 outColor0;\n\
         layout(std140, set=3, binding=0) uniform PsRegs {{ vec4 c[256]; vec4 b[{blocks}]; }};"
    );
    for (binding, unit) in emitter.samplers.iter().enumerate() {
        _ = writeln!(
            glsl,
            "layout(set=2, binding={binding}) uniform sampler2D tex{unit};"
        );
    }
    glsl.push_str("void main() {\n");
    let shown = emitter.samplers.first();
    if let Some(unit) = shown.filter(|_| debug_switch("NWIIU_GPU_DEBUG_SAMPLE")) {
        _ = writeln!(glsl, "  outColor0 = texelFetch(tex{unit}, ivec2(0), 0);");
    } else {
        glsl.extend([STAGE_LOCALS, CLEAR_REGISTERS]);
        for location in 0..COMBINED_VARYINGS {
            _ = writeln!(glsl, "  R[{location}] = v{location};");
        }
        glsl.push_str(&body);
        if debug_switch("NWIIU_GPU_DEBUG_SOLID") || debug_switch("NWIIU_GPU_DEBUG_FRAGMENT") {
            glsl.push_str("  outColor0 = vec4(1.0,0.0,0.0,1.0);\n");
        }
    }
    glsl.push_str("}\n");
    result.ps_sampler_slots = emitter.samplers;
    result.fragment_uniform_blocks = emitter.uniform_blocks;
    Ok(())
}

/// Translates a vertex shader, the fetch shader that feeds it and a pixel
/// shader together.
///
/// Bindings: VS uniforms at set=1, PS uniforms at set=3, both `c[256]` then
/// the block vectors `b`; PS samplers at set=2, bound by their index in
/// `ps_sampler_slots`.
pub fn translate_latte(
    vs_regs: &[u32],
    vs_program: &[u8],
    ps_program: &[u8],
    fetch_program: &[u8],
) -> Result<Translation, ShaderError> {
    let mut result = Translation {
        vertex_inputs: vertex_inputs(fetch_program)?,
        ..Default::default()
    };
    for input in &result.vertex_inputs {
        components(input.data_format)?;
    }
    if vs_regs.len() > VS_SEMANTIC_FIRST {
        let table = semantic_table(vs_regs);
        result
            .vertex_inputs
            .retain(|input| table.iter().any(|entry| entry & 0xFF == input.semantic));
    }
    combined_vertex(vs_regs, vs_program, &mut result)?;
    combined_pixel(ps_program, &mut result)?;
    Ok(result)
}
