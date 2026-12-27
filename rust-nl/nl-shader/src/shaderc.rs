//! GLSL to SPIR-V with the shaderc library, through its C interface.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{NonNull, null};

const VERTEX_SHADER: c_int = 0;
const FRAGMENT_SHADER: c_int = 1;
const TARGET_ENV_VULKAN: c_int = 0;
const ENV_VERSION_VULKAN_1_0: u32 = 1 << 22;
const SPIRV_VERSION_1_0: c_int = 0x01_0000;
const OPTIMIZE_FOR_PERFORMANCE: c_int = 2;
const STATUS_SUCCESS: c_int = 0;
const ENTRY_POINT: &CStr = c"main";

// The library comes from the build script, or from whoever links the static library.
unsafe extern "C" {
    fn shaderc_compiler_initialize() -> *mut c_void;
    fn shaderc_compiler_release(compiler: *mut c_void);
    fn shaderc_compile_options_initialize() -> *mut c_void;
    fn shaderc_compile_options_release(options: *mut c_void);
    fn shaderc_compile_options_set_target_env(options: *mut c_void, target: c_int, version: u32);
    fn shaderc_compile_options_set_target_spirv(options: *mut c_void, version: c_int);
    fn shaderc_compile_options_set_warnings_as_errors(options: *mut c_void);
    fn shaderc_compile_options_set_optimization_level(options: *mut c_void, level: c_int);
    fn shaderc_compile_into_spv(
        compiler: *mut c_void,
        source: *const c_char,
        length: usize,
        kind: c_int,
        file_name: *const c_char,
        entry_point: *const c_char,
        options: *const c_void,
    ) -> *mut c_void;
    fn shaderc_result_release(result: *mut c_void);
    fn shaderc_result_get_compilation_status(result: *const c_void) -> c_int;
    fn shaderc_result_get_error_message(result: *const c_void) -> *const c_char;
    fn shaderc_result_get_bytes(result: *const c_void) -> *const c_char;
    fn shaderc_result_get_length(result: *const c_void) -> usize;
}

/// An object of the library, released when dropped.
struct Owned {
    object: NonNull<c_void>,
    release: unsafe extern "C" fn(*mut c_void),
}

impl Owned {
    /// # Safety
    /// `release` must be what frees `object`.
    unsafe fn new(
        object: *mut c_void,
        release: unsafe extern "C" fn(*mut c_void),
    ) -> Result<Self, Vec<u8>> {
        let object = NonNull::new(object).ok_or_else(|| b"shaderc is out of memory".to_vec())?;
        Ok(Self { object, release })
    }

    fn get(&self) -> *mut c_void {
        self.object.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the object is live and released only here.
        unsafe { (self.release)(self.get()) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderStage {
    Vertex,
    Fragment,
}

/// Without `options` the library's defaults apply.
fn compile(
    source: &[u8],
    stage: ShaderStage,
    name: &CStr,
    options: Option<&Owned>,
) -> Result<Vec<u32>, Vec<u8>> {
    let kind = match stage {
        ShaderStage::Vertex => VERTEX_SHADER,
        ShaderStage::Fragment => FRAGMENT_SHADER,
    };
    // SAFETY: each release matches its object, and every pointer handed over
    // is valid for the call. The result's text and bytes live as long as it.
    unsafe {
        let compiler = Owned::new(shaderc_compiler_initialize(), shaderc_compiler_release)?;
        let result = shaderc_compile_into_spv(
            compiler.get(),
            source.as_ptr().cast(),
            source.len(),
            kind,
            name.as_ptr(),
            ENTRY_POINT.as_ptr(),
            options.map_or(null(), |options| options.get().cast_const()),
        );
        let result = Owned::new(result, shaderc_result_release)?;
        if shaderc_result_get_compilation_status(result.get()) != STATUS_SUCCESS {
            let message = CStr::from_ptr(shaderc_result_get_error_message(result.get()));
            return Err(message.to_bytes().to_vec());
        }
        let length = shaderc_result_get_length(result.get());
        let bytes =
            std::slice::from_raw_parts(shaderc_result_get_bytes(result.get()).cast::<u8>(), length);
        let words = bytes.as_chunks::<4>().0;
        Ok(words.iter().map(|word| u32::from_ne_bytes(*word)).collect())
    }
}

/// One of the renderer's own shaders. A failure gives the library's message.
pub fn compile_renderer_shader(source: &[u8], stage: ShaderStage) -> Result<Vec<u32>, Vec<u8>> {
    compile(source, stage, c"renderer", None)
}

/// A translated shader, for Vulkan 1.0. A failure gives the shader's name,
/// the library's message and the source.
pub fn compile_latte_shader(
    source: &[u8],
    stage: ShaderStage,
    optimize: bool,
) -> Result<Vec<u32>, Vec<u8>> {
    let name = match stage {
        ShaderStage::Vertex => c"Latte vertex",
        ShaderStage::Fragment => c"Latte pixel",
    };
    // SAFETY: the release matches the options, which live through the calls.
    let options = unsafe {
        let options = Owned::new(
            shaderc_compile_options_initialize(),
            shaderc_compile_options_release,
        )?;
        shaderc_compile_options_set_target_env(
            options.get(),
            TARGET_ENV_VULKAN,
            ENV_VERSION_VULKAN_1_0,
        );
        shaderc_compile_options_set_target_spirv(options.get(), SPIRV_VERSION_1_0);
        shaderc_compile_options_set_warnings_as_errors(options.get());
        if optimize {
            shaderc_compile_options_set_optimization_level(options.get(), OPTIMIZE_FOR_PERFORMANCE);
        }
        options
    };
    compile(source, stage, name, Some(&options))
        .map_err(|message| [name.to_bytes(), b": ", &message, b"\n", source].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &[u8] = b"#version 450\nvoid main() {}\n";

    #[test]
    fn a_shader_compiles_to_spirv() {
        let words = compile_latte_shader(EMPTY, ShaderStage::Vertex, true).unwrap();
        assert_eq!(words[0], 0x0723_0203);
    }

    #[test]
    fn a_broken_latte_shader_is_named_with_its_source() {
        let error = compile_latte_shader(b"#version 450\nnonsense", ShaderStage::Fragment, false)
            .unwrap_err();
        assert!(error.starts_with(b"Latte pixel: "));
        assert!(error.ends_with(b"\n#version 450\nnonsense"));
    }
}
