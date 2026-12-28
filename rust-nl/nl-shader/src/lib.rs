//! The console's shader programs: reads fetch shaders, does the vertex
//! conversion they ask for and turns vertex and pixel shaders into GLSL.

mod alu;
mod alu_ops;
mod emitter;
mod fetch;
mod ffi;
pub mod pack;
mod pack_ffi;
mod program_id;
mod shaderc;
mod shaderc_ffi;
mod stage;
#[cfg(test)]
mod tests;
mod texture;
mod vertices;

pub use emitter::ShaderError;
pub use fetch::{NlVertexInput, parse_fetch_shader};
pub use program_id::{ProgramId, program_id};
pub use shaderc::{ShaderStage, compile_latte_shader, compile_renderer_shader};
pub use stage::{
    NlPixelInput, NlSamplerEntry, NlSamplerKind, NlUniformBlockRef, NlVertexSlot, PixelStage,
    Translation, VertexStage, translate_latte, translate_latte_pixel, translate_latte_vertex,
};
pub use vertices::{convert, convert_into, format_layout, is_integer};
