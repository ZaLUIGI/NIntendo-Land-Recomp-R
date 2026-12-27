//! What the C++ side calls.

use crate::emitter::ShaderError;
use crate::fetch::NlVertexInput;
use crate::program_id::{ProgramId, program_id};
use crate::stage::{
    NlPixelInput, NlSamplerEntry, NlUniformBlockRef, NlVertexSlot, PixelStage, Translation,
    VertexStage, translate_latte, translate_latte_pixel, translate_latte_vertex,
};
use nl_guest::NlText;

/// What became of one stage's translation.
pub struct NlTranslatedStage(Result<StageShader, ShaderError>);

enum StageShader {
    Vertex(VertexStage),
    Pixel(PixelStage),
}

/// What became of a combined translation.
pub struct NlTranslatedPair(Result<Translation, ShaderError>);

/// Everything in a one-stage result. The pointers last as long as the result.
/// When `ok` is false only `reason` and `place` are filled.
#[repr(C)]
pub struct NlStageView {
    pub ok: bool,
    pub reason: NlText,
    pub place: NlText,
    pub glsl: NlText,
    /// Vertex stage only.
    pub input_slots: *const NlVertexSlot,
    pub input_slot_count: usize,
    /// Pixel stage only.
    pub pixel_inputs: *const NlPixelInput,
    pub pixel_input_count: usize,
    /// Semantics of a vertex stage, colour targets of a pixel stage.
    pub outputs: *const u32,
    pub output_count: usize,
    pub samplers: *const NlSamplerEntry,
    pub sampler_count: usize,
    pub uniform_blocks: *const u32,
    pub uniform_block_count: usize,
    pub computed_block_index: bool,
}

/// Everything in a combined result. The pointers last as long as the result.
/// When `ok` is false only `reason` and `place` are filled.
#[repr(C)]
pub struct NlPairView {
    pub ok: bool,
    pub reason: NlText,
    pub place: NlText,
    pub vertex_glsl: NlText,
    pub fragment_glsl: NlText,
    pub vertex_inputs: *const NlVertexInput,
    pub vertex_input_count: usize,
    pub ps_sampler_slots: *const u32,
    pub ps_sampler_slot_count: usize,
    pub vertex_uniform_blocks: *const NlUniformBlockRef,
    pub vertex_uniform_block_count: usize,
    pub fragment_uniform_blocks: *const NlUniformBlockRef,
    pub fragment_uniform_block_count: usize,
}

/// # Safety
/// `data` must have `length` readable items, or `length` must be zero.
pub(crate) unsafe fn items<'a, T>(data: *const T, length: usize) -> &'a [T] {
    match length {
        0 => &[],
        _ => unsafe { std::slice::from_raw_parts(data, length) },
    }
}

/// Translates a vertex shader on its own. Free the result with
/// `nl_translated_stage_free`.
///
/// # Safety
/// `regs` must have `count` readable words and `program` `length` readable
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translate_vertex_shader(
    regs: *const u32,
    count: usize,
    program: *const u8,
    length: usize,
) -> *mut NlTranslatedStage {
    let (regs, program) = unsafe { (items(regs, count), items(program, length)) };
    let made = translate_latte_vertex(regs, program).map(StageShader::Vertex);
    Box::into_raw(Box::new(NlTranslatedStage(made)))
}

/// Translates a pixel shader on its own. Free the result with
/// `nl_translated_stage_free`.
///
/// # Safety
/// `regs` must have `count` readable words and `program` `length` readable
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translate_pixel_shader(
    regs: *const u32,
    count: usize,
    program: *const u8,
    length: usize,
) -> *mut NlTranslatedStage {
    let (regs, program) = unsafe { (items(regs, count), items(program, length)) };
    let made = translate_latte_pixel(regs, program).map(StageShader::Pixel);
    Box::into_raw(Box::new(NlTranslatedStage(made)))
}

/// # Safety
/// `shader` must come from one of the one-stage translations and `view` must
/// be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translated_stage_view(
    shader: *const NlTranslatedStage,
    view: *mut NlStageView,
) {
    let mut filled = NlStageView {
        ok: false,
        reason: "".into(),
        place: "".into(),
        glsl: "".into(),
        input_slots: std::ptr::null(),
        input_slot_count: 0,
        pixel_inputs: std::ptr::null(),
        pixel_input_count: 0,
        outputs: std::ptr::null(),
        output_count: 0,
        samplers: std::ptr::null(),
        sampler_count: 0,
        uniform_blocks: std::ptr::null(),
        uniform_block_count: 0,
        computed_block_index: false,
    };
    match unsafe { &(*shader).0 } {
        Err(error) => {
            filled.reason = error.reason.as_str().into();
            filled.place = error.place.as_str().into();
        }
        Ok(made) => {
            let (glsl, outputs, samplers, blocks, computed) = match made {
                StageShader::Vertex(stage) => {
                    filled.input_slots = stage.input_slots.as_ptr();
                    filled.input_slot_count = stage.input_slots.len();
                    (
                        &stage.glsl,
                        &stage.output_semantics,
                        &stage.samplers,
                        &stage.uniform_blocks,
                        stage.computed_block_index,
                    )
                }
                StageShader::Pixel(stage) => {
                    filled.pixel_inputs = stage.inputs.as_ptr();
                    filled.pixel_input_count = stage.inputs.len();
                    (
                        &stage.glsl,
                        &stage.color_outputs,
                        &stage.samplers,
                        &stage.uniform_blocks,
                        stage.computed_block_index,
                    )
                }
            };
            filled.ok = true;
            filled.glsl = glsl.as_str().into();
            filled.outputs = outputs.as_ptr();
            filled.output_count = outputs.len();
            filled.samplers = samplers.as_ptr();
            filled.sampler_count = samplers.len();
            filled.uniform_blocks = blocks.as_ptr();
            filled.uniform_block_count = blocks.len();
            filled.computed_block_index = computed;
        }
    }
    unsafe { view.write(filled) };
}

/// # Safety
/// `shader` must be null or come from one of the one-stage translations, and
/// not have been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translated_stage_free(shader: *mut NlTranslatedStage) {
    if !shader.is_null() {
        drop(unsafe { Box::from_raw(shader) });
    }
}

/// Translates a vertex shader, its fetch shader and a pixel shader together.
/// Free the result with `nl_translated_pair_free`.
///
/// # Safety
/// `vs_regs` must have `vs_count` readable words and each program as many
/// readable bytes as its length says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translate_shader_pair(
    vs_regs: *const u32,
    vs_count: usize,
    vs_program: *const u8,
    vs_length: usize,
    ps_program: *const u8,
    ps_length: usize,
    fetch_program: *const u8,
    fetch_length: usize,
) -> *mut NlTranslatedPair {
    let made = unsafe {
        translate_latte(
            items(vs_regs, vs_count),
            items(vs_program, vs_length),
            items(ps_program, ps_length),
            items(fetch_program, fetch_length),
        )
    };
    Box::into_raw(Box::new(NlTranslatedPair(made)))
}

/// # Safety
/// `shader` must come from `nl_translate_shader_pair` and `view` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translated_pair_view(
    shader: *const NlTranslatedPair,
    view: *mut NlPairView,
) {
    let mut filled = NlPairView {
        ok: false,
        reason: "".into(),
        place: "".into(),
        vertex_glsl: "".into(),
        fragment_glsl: "".into(),
        vertex_inputs: std::ptr::null(),
        vertex_input_count: 0,
        ps_sampler_slots: std::ptr::null(),
        ps_sampler_slot_count: 0,
        vertex_uniform_blocks: std::ptr::null(),
        vertex_uniform_block_count: 0,
        fragment_uniform_blocks: std::ptr::null(),
        fragment_uniform_block_count: 0,
    };
    match unsafe { &(*shader).0 } {
        Err(error) => {
            filled.reason = error.reason.as_str().into();
            filled.place = error.place.as_str().into();
        }
        Ok(made) => {
            filled.ok = true;
            filled.vertex_glsl = made.vertex_glsl.as_str().into();
            filled.fragment_glsl = made.fragment_glsl.as_str().into();
            filled.vertex_inputs = made.vertex_inputs.as_ptr();
            filled.vertex_input_count = made.vertex_inputs.len();
            filled.ps_sampler_slots = made.ps_sampler_slots.as_ptr();
            filled.ps_sampler_slot_count = made.ps_sampler_slots.len();
            filled.vertex_uniform_blocks = made.vertex_uniform_blocks.as_ptr();
            filled.vertex_uniform_block_count = made.vertex_uniform_blocks.len();
            filled.fragment_uniform_blocks = made.fragment_uniform_blocks.as_ptr();
            filled.fragment_uniform_block_count = made.fragment_uniform_blocks.len();
        }
    }
    unsafe { view.write(filled) };
}

/// # Safety
/// `shader` must be null or come from `nl_translate_shader_pair`, and not have
/// been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_translated_pair_free(shader: *mut NlTranslatedPair) {
    if !shader.is_null() {
        drop(unsafe { Box::from_raw(shader) });
    }
}

/// Writes the 16 bytes of a program's id.
///
/// # Safety
/// `regs` and `program` must have as many readable bytes as their lengths say,
/// and `id` must be writable for 16 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_program_id(
    stage: u8,
    regs: *const u8,
    regs_length: usize,
    program: *const u8,
    program_length: usize,
    id: *mut u8,
) {
    unsafe {
        let made = program_id(
            stage,
            items(regs, regs_length),
            items(program, program_length),
        );
        id.cast::<ProgramId>().write(made);
    }
}
