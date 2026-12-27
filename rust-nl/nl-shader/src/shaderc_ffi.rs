//! The compile step of the C++ translation calls.

use nl_guest::NlText;

use crate::shaderc::{ShaderStage, compile_latte_shader};

pub struct NlCompiledShader(Result<Vec<u32>, Vec<u8>>);

#[repr(C)]
pub struct NlCompiledView {
    pub ok: bool,
    pub words: *const u32,
    pub word_count: usize,
    /// Where the compile failed, with the message and the source.
    pub place: NlText,
}

/// Compiles the GLSL of a translated vertex or pixel shader. Must be given
/// back to `nl_compiled_shader_free`.
///
/// # Safety
/// `source` must be readable for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_compile_latte_shader(
    source: NlText,
    pixel: bool,
    optimize: bool,
) -> *mut NlCompiledShader {
    let source = if source.length == 0 {
        &[]
    } else {
        // SAFETY: the caller vouches for the text.
        unsafe { std::slice::from_raw_parts(source.bytes, source.length) }
    };
    let stage = if pixel {
        ShaderStage::Fragment
    } else {
        ShaderStage::Vertex
    };
    let made = compile_latte_shader(source, stage, optimize);
    Box::into_raw(Box::new(NlCompiledShader(made)))
}

/// The pointers of the view last until the shader is freed.
///
/// # Safety
/// `shader` must come from `nl_compile_latte_shader`, and `view` be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_compiled_shader_view(
    shader: *const NlCompiledShader,
    view: *mut NlCompiledView,
) {
    // SAFETY: the caller vouches for both pointers.
    let (shader, view) = unsafe { (&(*shader).0, &mut *view) };
    let (words, place): (&[u32], &[u8]) = match shader {
        Ok(words) => (words, &[]),
        Err(place) => (&[], place),
    };
    *view = NlCompiledView {
        ok: shader.is_ok(),
        words: words.as_ptr(),
        word_count: words.len(),
        place: NlText {
            bytes: place.as_ptr(),
            length: place.len(),
        },
    };
}

/// # Safety
/// `shader` must come from `nl_compile_latte_shader` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_compiled_shader_free(shader: *mut NlCompiledShader) {
    if !shader.is_null() {
        // SAFETY: the caller hands back what was boxed.
        drop(unsafe { Box::from_raw(shader) });
    }
}
