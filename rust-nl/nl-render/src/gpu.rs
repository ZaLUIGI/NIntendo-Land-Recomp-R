//! The device and the few ways objects are made on it.

use crate::sdl::{self, Handle};
use std::ffi::CStr;

pub fn last_error() -> String {
    // SDL keeps the string valid until the next call on this thread.
    unsafe { CStr::from_ptr(sdl::SDL_GetError()) }
        .to_string_lossy()
        .into_owned()
}

fn made(handle: Handle) -> Result<Handle, String> {
    if handle.is_null() {
        Err(last_error())
    } else {
        Ok(handle)
    }
}

unsafe extern "C" fn log_assertion(_: *const std::ffi::c_void, _: *mut std::ffi::c_void) -> i32 {
    // A dialog would stop an unattended run.
    eprintln!("renderer: SDL assertion failed: {}", last_error());
    sdl::ASSERTION_IGNORE
}

#[derive(Clone, Copy)]
pub struct Gpu {
    pub device: Handle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Flat,
    Cube,
    /// Holds this many layers, six for each cube.
    CubeArray(u32),
    Volume(u32),
    Array(u32),
}

impl View {
    pub fn layers(self) -> u32 {
        match self {
            View::Flat => 1,
            View::Cube => 6,
            View::CubeArray(layers) | View::Volume(layers) | View::Array(layers) => layers,
        }
    }

    fn sdl_kind(self) -> i32 {
        match self {
            View::Flat => sdl::TEXTURE_2D,
            View::Cube => sdl::TEXTURE_CUBE,
            View::CubeArray(_) => sdl::TEXTURE_CUBE_ARRAY,
            View::Volume(_) => sdl::TEXTURE_3D,
            View::Array(_) => sdl::TEXTURE_2D_ARRAY,
        }
    }
}

pub struct TextureShape {
    pub format: i32,
    pub usage: u32,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub view: View,
}

impl Gpu {
    pub fn new(debug: bool) -> Result<Self, String> {
        unsafe {
            sdl::SDL_SetAssertionHandler(log_assertion, std::ptr::null_mut());
            if !sdl::SDL_InitSubSystem(sdl::INIT_VIDEO) {
                return Err(last_error());
            }
            let device = made(sdl::SDL_CreateGPUDevice(
                sdl::SHADER_SPIRV,
                debug,
                c"vulkan".as_ptr(),
            ))?;
            Ok(Self { device })
        }
    }

    pub fn texture(&self, shape: &TextureShape) -> Result<Handle, String> {
        let info = sdl::TextureCreateInfo {
            kind: shape.view.sdl_kind(),
            format: shape.format,
            usage: shape.usage,
            width: shape.width,
            height: shape.height,
            layer_count_or_depth: shape.view.layers(),
            num_levels: shape.levels,
            sample_count: 0,
            props: 0,
        };
        made(unsafe { sdl::SDL_CreateGPUTexture(self.device, &info) })
    }

    pub fn supports(&self, format: i32, usage: u32) -> bool {
        unsafe { sdl::SDL_GPUTextureSupportsFormat(self.device, format, sdl::TEXTURE_2D, usage) }
    }

    pub fn buffer(&self, usage: u32, size: u32) -> Result<Handle, String> {
        let info = sdl::BufferCreateInfo {
            usage,
            size,
            props: 0,
        };
        made(unsafe { sdl::SDL_CreateGPUBuffer(self.device, &info) })
    }

    pub fn transfer_buffer(&self, usage: i32, size: u32) -> Result<Handle, String> {
        let info = sdl::TransferBufferCreateInfo {
            usage,
            size,
            props: 0,
        };
        made(unsafe { sdl::SDL_CreateGPUTransferBuffer(self.device, &info) })
    }

    /// Fills an upload buffer with `bytes`.
    pub fn write(&self, buffer: Handle, bytes: &[u8]) -> Result<(), String> {
        unsafe {
            let mapped = made(sdl::SDL_MapGPUTransferBuffer(self.device, buffer, false))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast(), bytes.len());
            sdl::SDL_UnmapGPUTransferBuffer(self.device, buffer);
        }
        Ok(())
    }

    pub fn shader(
        &self,
        words: &[u32],
        stage: i32,
        samplers: u32,
        storage: u32,
        uniforms: u32,
    ) -> Result<Handle, String> {
        let info = sdl::ShaderCreateInfo {
            code_size: std::mem::size_of_val(words),
            code: words.as_ptr().cast(),
            entrypoint: c"main".as_ptr(),
            format: sdl::SHADER_SPIRV,
            stage,
            num_samplers: samplers,
            num_storage_textures: 0,
            num_storage_buffers: storage,
            num_uniform_buffers: uniforms,
            props: 0,
        };
        made(unsafe { sdl::SDL_CreateGPUShader(self.device, &info) })
    }

    pub fn sampler(&self, info: &sdl::SamplerCreateInfo) -> Result<Handle, String> {
        made(unsafe { sdl::SDL_CreateGPUSampler(self.device, info) })
    }

    pub fn pipeline(&self, info: &sdl::GraphicsPipelineCreateInfo) -> Result<Handle, String> {
        made(unsafe { sdl::SDL_CreateGPUGraphicsPipeline(self.device, info) })
    }
}
