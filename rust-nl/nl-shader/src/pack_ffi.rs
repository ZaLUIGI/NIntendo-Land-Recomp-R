//! What the C++ side calls to read and write shader packs.

use crate::ffi::items;
use crate::pack::{Interface, NewShader, ShaderPack, write_pack};
use crate::stage::{NlPixelInput, NlSamplerEntry, NlVertexSlot};
use nl_guest::NlReason;
use std::fs::File;
use std::io::Read;

/// A loaded shader pack.
pub struct NlShaderPack(ShaderPack);

/// The shaders of a pack being written, and its bytes once they are made.
#[derive(Default)]
pub struct NlShaderPackWriter {
    shaders: Vec<NewShader>,
    bytes: Vec<u8>,
}

/// A shader of a pack. Pointers into a loaded pack last as long as the pack.
#[repr(C)]
pub struct NlPackedShader {
    pub spirv: *const u32,
    pub spirv_count: usize,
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
}

/// # Safety
/// `reason` must be writable.
unsafe fn hand_over(made: Result<ShaderPack, String>, reason: *mut NlReason) -> *mut NlShaderPack {
    match made {
        Ok(pack) => Box::into_raw(Box::new(NlShaderPack(pack))),
        Err(why) => {
            unsafe { reason.write(why.as_str().into()) };
            std::ptr::null_mut()
        }
    }
}

fn load(path: &[u8]) -> Result<ShaderPack, String> {
    let path = std::str::from_utf8(path).ok();
    let file = path.and_then(|path| File::open(path).ok());
    let mut bytes = Vec::new();
    file.ok_or("cannot open the shader pack")?
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read the shader pack")?;
    ShaderPack::parse(&bytes)
}

/// Reads a pack from memory. Null, with the reason, if it is damaged. Free it
/// with `nl_shader_pack_free`.
///
/// # Safety
/// `bytes` must have `length` readable bytes and `reason` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_parse(
    bytes: *const u8,
    length: usize,
    reason: *mut NlReason,
) -> *mut NlShaderPack {
    unsafe { hand_over(ShaderPack::parse(items(bytes, length)), reason) }
}

/// Reads a pack from a file with a UTF-8 path, otherwise like
/// `nl_shader_pack_parse`.
///
/// # Safety
/// `path` must have `length` readable bytes and `reason` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_load(
    path: *const u8,
    length: usize,
    reason: *mut NlReason,
) -> *mut NlShaderPack {
    unsafe { hand_over(load(items(path, length)), reason) }
}

/// # Safety
/// `pack` must be null or come from this module, and not have been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_free(pack: *mut NlShaderPack) {
    if !pack.is_null() {
        drop(unsafe { Box::from_raw(pack) });
    }
}

/// # Safety
/// `pack` must be a loaded pack.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_size(pack: *const NlShaderPack) -> usize {
    unsafe { &*pack }.0.len()
}

/// Whether the pack has this shader; fills `shader` if so.
///
/// # Safety
/// `pack` must be a loaded pack, `id` must point at 16 bytes and `shader` must
/// be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_find(
    pack: *const NlShaderPack,
    id: *const u8,
    stage: u8,
    shader: *mut NlPackedShader,
) -> bool {
    let (pack, id) = unsafe { (&(*pack).0, &*id.cast::<[u8; 16]>()) };
    let Some(found) = pack.find(id, stage) else {
        return false;
    };
    let Interface {
        slots,
        outputs,
        inputs,
        samplers,
        blocks,
    } = found.interface;
    let filled = NlPackedShader {
        spirv: found.spirv.as_ptr(),
        spirv_count: found.spirv.len(),
        input_slots: slots.as_ptr(),
        input_slot_count: slots.len(),
        pixel_inputs: inputs.as_ptr(),
        pixel_input_count: inputs.len(),
        outputs: outputs.as_ptr(),
        output_count: outputs.len(),
        samplers: samplers.as_ptr(),
        sampler_count: samplers.len(),
        uniform_blocks: blocks.as_ptr(),
        uniform_block_count: blocks.len(),
    };
    unsafe { shader.write(filled) };
    true
}

/// Free the writer with `nl_shader_pack_writer_free`.
#[unsafe(no_mangle)]
pub extern "C" fn nl_shader_pack_writer_create() -> *mut NlShaderPackWriter {
    Box::into_raw(Box::default())
}

/// # Safety
/// `writer` must be null or a writer that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_writer_free(writer: *mut NlShaderPackWriter) {
    if !writer.is_null() {
        drop(unsafe { Box::from_raw(writer) });
    }
}

/// Copies a shader into the writer.
///
/// # Safety
/// `writer` must be a writer, `id` must point at 16 bytes and each list of
/// `shader` must have as many readable items as its count says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_writer_add(
    writer: *mut NlShaderPackWriter,
    id: *const u8,
    stage: u8,
    shader: *const NlPackedShader,
) {
    let added = unsafe {
        let shader = &*shader;
        NewShader {
            id: *id.cast::<[u8; 16]>(),
            stage,
            spirv: items(shader.spirv, shader.spirv_count).to_vec(),
            interface: Interface {
                slots: items(shader.input_slots, shader.input_slot_count).to_vec(),
                outputs: items(shader.outputs, shader.output_count).to_vec(),
                inputs: items(shader.pixel_inputs, shader.pixel_input_count).to_vec(),
                samplers: items(shader.samplers, shader.sampler_count).to_vec(),
                blocks: items(shader.uniform_blocks, shader.uniform_block_count).to_vec(),
            },
        }
    };
    unsafe { &mut *writer }.shaders.push(added);
}

/// Makes the pack and returns its first byte; null, with the reason, if two
/// shaders share an id. The bytes last until the writer is used again.
///
/// # Safety
/// `writer` must be a writer; `length` and `reason` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shader_pack_writer_bytes(
    writer: *mut NlShaderPackWriter,
    length: *mut usize,
    reason: *mut NlReason,
) -> *const u8 {
    let writer = unsafe { &mut *writer };
    match write_pack(&writer.shaders) {
        Ok(bytes) => {
            writer.bytes = bytes;
            unsafe { length.write(writer.bytes.len()) };
            writer.bytes.as_ptr()
        }
        Err(why) => {
            unsafe { reason.write(why.as_str().into()) };
            std::ptr::null()
        }
    }
}
