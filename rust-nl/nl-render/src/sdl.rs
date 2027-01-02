//! The parts of SDL 3 this renderer uses, written out by hand. `layout` lets
//! a C++ test hold the sizes, offsets and values against the real headers.

#![allow(non_camel_case_types, non_snake_case)]

use std::ffi::{c_char, c_void};

pub type Handle = *mut c_void;

pub const INIT_VIDEO: u32 = 0x20;
pub const EVENT_QUIT: u32 = 0x100;
pub const EVENT_WINDOW_CLOSE_REQUESTED: u32 = 0x210;
pub const ASSERTION_IGNORE: i32 = 3;

pub const INIT_AUDIO: u32 = 0x10;
pub const INIT_GAMEPAD: u32 = 0x2000;
pub const EVENT_WINDOW_FOCUS_GAINED: u32 = 0x20E;
pub const EVENT_WINDOW_FOCUS_LOST: u32 = 0x20F;
pub const EVENT_KEY_DOWN: u32 = 0x300;
pub const EVENT_KEY_UP: u32 = 0x301;
pub const SCANCODE_F1: u32 = 58;
pub const SCANCODE_F3: u32 = 60;
pub const SCANCODE_F4: u32 = 61;
pub const SCANCODE_RETURN: u32 = 40;
pub const SCANCODE_ESCAPE: u32 = 41;
pub const SCANCODE_BACKSPACE: u32 = 42;
pub const SCANCODE_SPACE: u32 = 44;
pub const SCANCODE_A: u32 = 4;
pub const SCANCODE_D: u32 = 7;
pub const SCANCODE_S: u32 = 22;
pub const SCANCODE_W: u32 = 26;
pub const SCANCODE_RIGHT: u32 = 79;
pub const SCANCODE_LEFT: u32 = 80;
pub const SCANCODE_DOWN: u32 = 81;
pub const SCANCODE_UP: u32 = 82;
pub const EVENT_MOUSE_MOTION: u32 = 0x400;
pub const EVENT_MOUSE_BUTTON_DOWN: u32 = 0x401;
pub const EVENT_MOUSE_BUTTON_UP: u32 = 0x402;
pub const EVENT_GAMEPAD_AXIS_MOTION: u32 = 0x650;
pub const EVENT_GAMEPAD_BUTTON_DOWN: u32 = 0x651;
pub const EVENT_GAMEPAD_BUTTON_UP: u32 = 0x652;
pub const EVENT_GAMEPAD_ADDED: u32 = 0x653;
pub const EVENT_GAMEPAD_REMOVED: u32 = 0x654;
pub const EVENT_GAMEPAD_SENSOR_UPDATE: u32 = 0x659;
pub const MOUSE_BUTTON_LEFT: u8 = 1;
pub const MOUSE_BUTTON_RIGHT: u8 = 3;
pub const SENSOR_ACCELEROMETER: i32 = 1;
pub const SENSOR_GYROSCOPE: i32 = 2;
pub const AUDIO_S16: u32 = 0x8010;
pub const DEFAULT_PLAYBACK: u32 = 0xFFFF_FFFF;

/// The head every event starts with.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventHead {
    pub kind: u32,
    pub reserved: u32,
    /// A u64, split so that the head has no padding behind it.
    pub timestamp: [u32; 2],
    /// The window, or the device for gamepad events.
    pub id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeyboardEvent {
    pub head: EventHead,
    pub which: u32,
    pub scancode: u32,
    pub key: u32,
    pub modifiers: u16,
    pub raw: u16,
    pub down: bool,
    pub repeat: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MouseButtonEvent {
    pub head: EventHead,
    pub which: u32,
    pub button: u8,
    pub down: bool,
    pub clicks: u8,
    pub padding: u8,
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MouseMotionEvent {
    pub head: EventHead,
    pub which: u32,
    pub state: u32,
    pub x: f32,
    pub y: f32,
    pub xrel: f32,
    pub yrel: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GamepadButtonEvent {
    pub head: EventHead,
    pub button: u8,
    pub down: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GamepadAxisEvent {
    pub head: EventHead,
    pub axis: u8,
    pub padding: [u8; 3],
    pub value: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GamepadSensorEvent {
    pub head: EventHead,
    pub sensor: i32,
    pub data: [f32; 3],
    pub sensor_timestamp: u64,
}

#[repr(C)]
pub struct AudioSpec {
    pub format: u32,
    pub channels: i32,
    pub freq: i32,
}

pub const SHADER_SPIRV: u32 = 1 << 1;
pub const THREAD_PRIORITY_LOW: i32 = 0;
pub const STAGE_VERTEX: i32 = 0;
pub const STAGE_FRAGMENT: i32 = 1;

pub const USAGE_SAMPLER: u32 = 1 << 0;
pub const USAGE_COLOR_TARGET: u32 = 1 << 1;
pub const USAGE_DEPTH_TARGET: u32 = 1 << 2;

pub const BUFFER_VERTEX: u32 = 1 << 0;
pub const BUFFER_INDEX: u32 = 1 << 1;
pub const BUFFER_STORAGE_READ: u32 = 1 << 3;

pub const TRANSFER_UPLOAD: i32 = 0;
pub const TRANSFER_DOWNLOAD: i32 = 1;

pub const TEXTURE_2D: i32 = 0;
pub const TEXTURE_2D_ARRAY: i32 = 1;
pub const TEXTURE_3D: i32 = 2;
pub const TEXTURE_CUBE: i32 = 3;
pub const TEXTURE_CUBE_ARRAY: i32 = 4;

pub const LOAD: i32 = 0;
pub const CLEAR: i32 = 1;
pub const DONT_CARE: i32 = 2;
pub const STORE: i32 = 0;
pub const STORE_DONT_CARE: i32 = 1;

pub const FORMAT_INVALID: i32 = 0;
pub const FORMAT_R8: i32 = 2;
pub const FORMAT_RG8: i32 = 3;
pub const FORMAT_RGBA8: i32 = 4;
pub const FORMAT_R16: i32 = 5;
pub const FORMAT_RG16: i32 = 6;
pub const FORMAT_RGBA16: i32 = 7;
pub const FORMAT_RGB10A2: i32 = 8;
pub const FORMAT_BC1: i32 = 13;
pub const FORMAT_BC2: i32 = 14;
pub const FORMAT_BC3: i32 = 15;
pub const FORMAT_BC4: i32 = 16;
pub const FORMAT_BC5: i32 = 17;
pub const FORMAT_R8_SNORM: i32 = 21;
pub const FORMAT_RG8_SNORM: i32 = 22;
pub const FORMAT_RGBA8_SNORM: i32 = 23;
pub const FORMAT_R16_SNORM: i32 = 24;
pub const FORMAT_RG16_SNORM: i32 = 25;
pub const FORMAT_RGBA16_SNORM: i32 = 26;
pub const FORMAT_R16F: i32 = 27;
pub const FORMAT_RG16F: i32 = 28;
pub const FORMAT_RGBA16F: i32 = 29;
pub const FORMAT_R32F: i32 = 30;
pub const FORMAT_RG32F: i32 = 31;
pub const FORMAT_RGBA32F: i32 = 32;
pub const FORMAT_R11G11B10F: i32 = 33;
pub const FORMAT_RGBA8_SRGB: i32 = 52;
pub const FORMAT_BC1_SRGB: i32 = 54;
pub const FORMAT_BC2_SRGB: i32 = 55;
pub const FORMAT_BC3_SRGB: i32 = 56;
pub const FORMAT_D16: i32 = 58;
pub const FORMAT_D32F: i32 = 60;
pub const FORMAT_D24S8: i32 = 61;
pub const FORMAT_D32FS8: i32 = 62;

pub const VERTEX_UINT4: i32 = 8;
pub const FILTER_NEAREST: i32 = 0;
pub const FILTER_LINEAR: i32 = 1;
pub const ADDRESS_REPEAT: i32 = 0;
pub const ADDRESS_MIRROR: i32 = 1;
pub const ADDRESS_CLAMP: i32 = 2;
pub const INDEX_32BIT: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[repr(C)]
pub struct TextureTransferInfo {
    pub transfer_buffer: Handle,
    pub offset: u32,
    pub pixels_per_row: u32,
    pub rows_per_layer: u32,
}

#[repr(C)]
pub struct TransferBufferLocation {
    pub transfer_buffer: Handle,
    pub offset: u32,
}

#[repr(C)]
pub struct TextureLocation {
    pub texture: Handle,
    pub mip_level: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

#[repr(C)]
pub struct TextureRegion {
    pub texture: Handle,
    pub mip_level: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub w: u32,
    pub h: u32,
    pub d: u32,
}

#[repr(C)]
pub struct BlitRegion {
    pub texture: Handle,
    pub mip_level: u32,
    pub layer_or_depth_plane: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[repr(C)]
pub struct BufferRegion {
    pub buffer: Handle,
    pub offset: u32,
    pub size: u32,
}

#[repr(C)]
pub struct SamplerCreateInfo {
    pub min_filter: i32,
    pub mag_filter: i32,
    pub mipmap_mode: i32,
    pub address_mode_u: i32,
    pub address_mode_v: i32,
    pub address_mode_w: i32,
    pub mip_lod_bias: f32,
    pub max_anisotropy: f32,
    pub compare_op: i32,
    pub min_lod: f32,
    pub max_lod: f32,
    pub enable_anisotropy: bool,
    pub enable_compare: bool,
    pub padding1: u8,
    pub padding2: u8,
    pub props: u32,
}

#[repr(C)]
pub struct VertexBufferDescription {
    pub slot: u32,
    pub pitch: u32,
    pub input_rate: i32,
    pub instance_step_rate: u32,
}

#[repr(C)]
pub struct VertexAttribute {
    pub location: u32,
    pub buffer_slot: u32,
    pub format: i32,
    pub offset: u32,
}

#[repr(C)]
pub struct VertexInputState {
    pub vertex_buffer_descriptions: *const VertexBufferDescription,
    pub num_vertex_buffers: u32,
    pub vertex_attributes: *const VertexAttribute,
    pub num_vertex_attributes: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StencilOpState {
    pub fail_op: i32,
    pub pass_op: i32,
    pub depth_fail_op: i32,
    pub compare_op: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ColorTargetBlendState {
    pub src_color_blendfactor: i32,
    pub dst_color_blendfactor: i32,
    pub color_blend_op: i32,
    pub src_alpha_blendfactor: i32,
    pub dst_alpha_blendfactor: i32,
    pub alpha_blend_op: i32,
    pub color_write_mask: u8,
    pub enable_blend: bool,
    pub enable_color_write_mask: bool,
    pub padding1: u8,
    pub padding2: u8,
}

#[repr(C)]
pub struct ShaderCreateInfo {
    pub code_size: usize,
    pub code: *const u8,
    pub entrypoint: *const c_char,
    pub format: u32,
    pub stage: i32,
    pub num_samplers: u32,
    pub num_storage_textures: u32,
    pub num_storage_buffers: u32,
    pub num_uniform_buffers: u32,
    pub props: u32,
}

#[repr(C)]
pub struct TextureCreateInfo {
    pub kind: i32,
    pub format: i32,
    pub usage: u32,
    pub width: u32,
    pub height: u32,
    pub layer_count_or_depth: u32,
    pub num_levels: u32,
    pub sample_count: i32,
    pub props: u32,
}

#[repr(C)]
pub struct BufferCreateInfo {
    pub usage: u32,
    pub size: u32,
    pub props: u32,
}

#[repr(C)]
pub struct TransferBufferCreateInfo {
    pub usage: i32,
    pub size: u32,
    pub props: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct RasterizerState {
    pub fill_mode: i32,
    pub cull_mode: i32,
    pub front_face: i32,
    pub depth_bias_constant_factor: f32,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_factor: f32,
    pub enable_depth_bias: bool,
    pub enable_depth_clip: bool,
    pub padding1: u8,
    pub padding2: u8,
}

#[repr(C)]
#[derive(Default)]
pub struct MultisampleState {
    pub sample_count: i32,
    pub sample_mask: u32,
    pub enable_mask: bool,
    pub enable_alpha_to_coverage: bool,
    pub padding2: u8,
    pub padding3: u8,
}

#[repr(C)]
#[derive(Default)]
pub struct DepthStencilState {
    pub compare_op: i32,
    pub back_stencil_state: StencilOpState,
    pub front_stencil_state: StencilOpState,
    pub compare_mask: u8,
    pub write_mask: u8,
    pub enable_depth_test: bool,
    pub enable_depth_write: bool,
    pub enable_stencil_test: bool,
    pub padding1: u8,
    pub padding2: u8,
    pub padding3: u8,
}

#[repr(C)]
pub struct ColorTargetDescription {
    pub format: i32,
    pub blend_state: ColorTargetBlendState,
}

#[repr(C)]
pub struct GraphicsPipelineTargetInfo {
    pub color_target_descriptions: *const ColorTargetDescription,
    pub num_color_targets: u32,
    pub depth_stencil_format: i32,
    pub has_depth_stencil_target: bool,
    pub padding1: u8,
    pub padding2: u8,
    pub padding3: u8,
}

#[repr(C)]
pub struct GraphicsPipelineCreateInfo {
    pub vertex_shader: Handle,
    pub fragment_shader: Handle,
    pub vertex_input_state: VertexInputState,
    pub primitive_type: i32,
    pub rasterizer_state: RasterizerState,
    pub multisample_state: MultisampleState,
    pub depth_stencil_state: DepthStencilState,
    pub target_info: GraphicsPipelineTargetInfo,
    pub props: u32,
}

#[repr(C)]
pub struct ColorTargetInfo {
    pub texture: Handle,
    pub mip_level: u32,
    pub layer_or_depth_plane: u32,
    pub clear_color: Color,
    pub load_op: i32,
    pub store_op: i32,
    pub resolve_texture: Handle,
    pub resolve_mip_level: u32,
    pub resolve_layer: u32,
    pub cycle: bool,
    pub cycle_resolve_texture: bool,
    pub padding1: u8,
    pub padding2: u8,
}

#[repr(C)]
pub struct DepthStencilTargetInfo {
    pub texture: Handle,
    pub clear_depth: f32,
    pub load_op: i32,
    pub store_op: i32,
    pub stencil_load_op: i32,
    pub stencil_store_op: i32,
    pub cycle: bool,
    pub clear_stencil: u8,
    pub mip_level: u8,
    pub layer: u8,
}

#[repr(C)]
pub struct BlitInfo {
    pub source: BlitRegion,
    pub destination: BlitRegion,
    pub load_op: i32,
    pub clear_color: Color,
    pub flip_mode: i32,
    pub filter: i32,
    pub cycle: bool,
    pub padding1: u8,
    pub padding2: u8,
    pub padding3: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BufferBinding {
    pub buffer: Handle,
    pub offset: u32,
}

impl Default for BufferBinding {
    fn default() -> Self {
        Self {
            buffer: std::ptr::null_mut(),
            offset: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TextureSamplerBinding {
    pub texture: Handle,
    pub sampler: Handle,
}

impl Default for TextureSamplerBinding {
    fn default() -> Self {
        Self {
            texture: std::ptr::null_mut(),
            sampler: std::ptr::null_mut(),
        }
    }
}

pub type AssertionHandler = unsafe extern "C" fn(*const c_void, *mut c_void) -> i32;

#[repr(C)]
pub struct DisplayMode {
    pub display: u32,
    pub format: u32,
    pub w: i32,
    pub h: i32,
    pub pixel_density: f32,
    pub refresh_rate: f32,
    pub refresh_rate_numerator: i32,
    pub refresh_rate_denominator: i32,
    pub internal: Handle,
}

pub const SWAPCHAIN_SDR: i32 = 0;
pub const PRESENT_VSYNC: i32 = 0;
pub const PRESENT_IMMEDIATE: i32 = 1;
pub const PRESENT_MAILBOX: i32 = 2;

#[cfg_attr(windows, link(name = "SDL3", kind = "raw-dylib"))]
#[cfg_attr(not(windows), link(name = "SDL3"))]
unsafe extern "C" {
    pub fn SDL_SetCurrentThreadPriority(priority: i32) -> bool;
    pub fn SDL_InitSubSystem(flags: u32) -> bool;
    pub fn SDL_GetError() -> *const c_char;
    pub fn SDL_SetAssertionHandler(handler: AssertionHandler, data: *mut c_void);
    pub fn SDL_CreateWindow(title: *const c_char, w: i32, h: i32, flags: u64) -> Handle;
    pub fn SDL_DestroyWindow(window: Handle);
    pub fn SDL_PollEvent(event: *mut [u64; 16]) -> bool;
    pub fn SDL_GetDisplayForWindow(window: Handle) -> u32;
    pub fn SDL_GetCurrentDisplayMode(display: u32) -> *const DisplayMode;
    pub fn SDL_GetWindowID(window: Handle) -> u32;
    pub fn SDL_GetWindowSize(window: Handle, w: *mut i32, h: *mut i32) -> bool;
    pub fn SDL_SetWindowTitle(window: Handle, title: *const c_char) -> bool;
    pub fn SDL_GetKeyboardFocus() -> Handle;
    pub fn SDL_GetWindowRelativeMouseMode(window: Handle) -> bool;
    pub fn SDL_SetWindowRelativeMouseMode(window: Handle, enabled: bool) -> bool;
    pub fn SDL_SetWindowFullscreen(window: Handle, fullscreen: bool) -> bool;
    pub fn SDL_ShowWindow(window: Handle) -> bool;
    pub fn SDL_HideWindow(window: Handle) -> bool;
    pub fn SDL_OpenGamepad(id: u32) -> Handle;
    pub fn SDL_CloseGamepad(gamepad: Handle);
    pub fn SDL_SetGamepadSensorEnabled(gamepad: Handle, sensor: i32, enabled: bool) -> bool;
    pub fn SDL_RumbleGamepad(
        gamepad: Handle,
        low_frequency_rumble: u16,
        high_frequency_rumble: u16,
        duration_ms: u32,
    ) -> bool;
    pub fn SDL_GetAudioPlaybackDevices(count: *mut i32) -> *mut u32;
    pub fn SDL_GetAudioDeviceName(device: u32) -> *const c_char;
    pub fn SDL_free(mem: *mut c_void);
    pub fn SDL_OpenAudioDeviceStream(
        device: u32,
        spec: *const AudioSpec,
        callback: Handle,
        data: Handle,
    ) -> Handle;
    pub fn SDL_ResumeAudioStreamDevice(stream: Handle) -> bool;
    pub fn SDL_PutAudioStreamData(stream: Handle, data: *const c_void, len: i32) -> bool;
    pub fn SDL_GetAudioStreamQueued(stream: Handle) -> i32;
    pub fn SDL_DestroyAudioStream(stream: Handle);

    pub fn SDL_CreateGPUDevice(formats: u32, debug: bool, name: *const c_char) -> Handle;
    pub fn SDL_DestroyGPUDevice(device: Handle);
    pub fn SDL_ClaimWindowForGPUDevice(device: Handle, window: Handle) -> bool;
    pub fn SDL_ReleaseWindowFromGPUDevice(device: Handle, window: Handle);
    pub fn SDL_WindowSupportsGPUPresentMode(
        device: Handle,
        window: Handle,
        present_mode: i32,
    ) -> bool;
    pub fn SDL_SetGPUSwapchainParameters(
        device: Handle,
        window: Handle,
        composition: i32,
        present_mode: i32,
    ) -> bool;
    pub fn SDL_GetGPUSwapchainTextureFormat(device: Handle, window: Handle) -> i32;
    pub fn SDL_GPUTextureSupportsFormat(device: Handle, format: i32, kind: i32, usage: u32)
    -> bool;

    pub fn SDL_CreateGPUShader(device: Handle, info: *const ShaderCreateInfo) -> Handle;
    pub fn SDL_CreateGPUTexture(device: Handle, info: *const TextureCreateInfo) -> Handle;
    pub fn SDL_CreateGPUSampler(device: Handle, info: *const SamplerCreateInfo) -> Handle;
    pub fn SDL_CreateGPUBuffer(device: Handle, info: *const BufferCreateInfo) -> Handle;
    pub fn SDL_CreateGPUTransferBuffer(
        device: Handle,
        info: *const TransferBufferCreateInfo,
    ) -> Handle;
    pub fn SDL_CreateGPUGraphicsPipeline(
        device: Handle,
        info: *const GraphicsPipelineCreateInfo,
    ) -> Handle;
    pub fn SDL_ReleaseGPUShader(device: Handle, shader: Handle);
    pub fn SDL_ReleaseGPUTexture(device: Handle, texture: Handle);
    pub fn SDL_ReleaseGPUSampler(device: Handle, sampler: Handle);
    pub fn SDL_ReleaseGPUBuffer(device: Handle, buffer: Handle);
    pub fn SDL_ReleaseGPUTransferBuffer(device: Handle, buffer: Handle);
    pub fn SDL_ReleaseGPUGraphicsPipeline(device: Handle, pipeline: Handle);
    pub fn SDL_ReleaseGPUFence(device: Handle, fence: Handle);

    pub fn SDL_AcquireGPUCommandBuffer(device: Handle) -> Handle;
    pub fn SDL_SubmitGPUCommandBuffer(commands: Handle) -> bool;
    pub fn SDL_SubmitGPUCommandBufferAndAcquireFence(commands: Handle) -> Handle;
    pub fn SDL_WaitForGPUFences(
        device: Handle,
        wait_all: bool,
        fences: *const Handle,
        count: u32,
    ) -> bool;
    pub fn SDL_WaitForGPUIdle(device: Handle) -> bool;
    pub fn SDL_AcquireGPUSwapchainTexture(
        commands: Handle,
        window: Handle,
        texture: *mut Handle,
        width: *mut u32,
        height: *mut u32,
    ) -> bool;
    pub fn SDL_WaitAndAcquireGPUSwapchainTexture(
        commands: Handle,
        window: Handle,
        texture: *mut Handle,
        width: *mut u32,
        height: *mut u32,
    ) -> bool;

    pub fn SDL_BeginGPURenderPass(
        commands: Handle,
        colors: *const ColorTargetInfo,
        count: u32,
        depth: *const DepthStencilTargetInfo,
    ) -> Handle;
    pub fn SDL_EndGPURenderPass(pass: Handle);
    pub fn SDL_BindGPUGraphicsPipeline(pass: Handle, pipeline: Handle);
    pub fn SDL_SetGPUViewport(pass: Handle, viewport: *const Viewport);
    pub fn SDL_SetGPUScissor(pass: Handle, scissor: *const Rect);
    pub fn SDL_SetGPUBlendConstants(pass: Handle, constants: Color);
    pub fn SDL_SetGPUStencilReference(pass: Handle, reference: u8);
    pub fn SDL_BindGPUVertexBuffers(
        pass: Handle,
        first: u32,
        bindings: *const BufferBinding,
        count: u32,
    );
    pub fn SDL_BindGPUIndexBuffer(pass: Handle, binding: *const BufferBinding, size: i32);
    pub fn SDL_BindGPUVertexSamplers(
        pass: Handle,
        first: u32,
        bindings: *const TextureSamplerBinding,
        count: u32,
    );
    pub fn SDL_BindGPUFragmentSamplers(
        pass: Handle,
        first: u32,
        bindings: *const TextureSamplerBinding,
        count: u32,
    );
    pub fn SDL_BindGPUVertexStorageBuffers(
        pass: Handle,
        first: u32,
        buffers: *const Handle,
        count: u32,
    );
    pub fn SDL_BindGPUFragmentStorageBuffers(
        pass: Handle,
        first: u32,
        buffers: *const Handle,
        count: u32,
    );
    pub fn SDL_PushGPUVertexUniformData(
        commands: Handle,
        slot: u32,
        data: *const c_void,
        length: u32,
    );
    pub fn SDL_PushGPUFragmentUniformData(
        commands: Handle,
        slot: u32,
        data: *const c_void,
        length: u32,
    );
    pub fn SDL_DrawGPUPrimitives(
        pass: Handle,
        vertices: u32,
        instances: u32,
        first_vertex: u32,
        first_instance: u32,
    );
    pub fn SDL_DrawGPUIndexedPrimitives(
        pass: Handle,
        indices: u32,
        instances: u32,
        first_index: u32,
        vertex_offset: i32,
        first_instance: u32,
    );

    pub fn SDL_BeginGPUCopyPass(commands: Handle) -> Handle;
    pub fn SDL_EndGPUCopyPass(pass: Handle);
    pub fn SDL_UploadToGPUTexture(
        pass: Handle,
        source: *const TextureTransferInfo,
        destination: *const TextureRegion,
        cycle: bool,
    );
    pub fn SDL_UploadToGPUBuffer(
        pass: Handle,
        source: *const TransferBufferLocation,
        destination: *const BufferRegion,
        cycle: bool,
    );
    pub fn SDL_CopyGPUTextureToTexture(
        pass: Handle,
        source: *const TextureLocation,
        destination: *const TextureLocation,
        w: u32,
        h: u32,
        d: u32,
        cycle: bool,
    );
    pub fn SDL_DownloadFromGPUTexture(
        pass: Handle,
        source: *const TextureRegion,
        destination: *const TextureTransferInfo,
    );
    pub fn SDL_MapGPUTransferBuffer(device: Handle, buffer: Handle, cycle: bool) -> *mut c_void;
    pub fn SDL_UnmapGPUTransferBuffer(device: Handle, buffer: Handle);
    pub fn SDL_BlitGPUTexture(commands: Handle, info: *const BlitInfo);
}
