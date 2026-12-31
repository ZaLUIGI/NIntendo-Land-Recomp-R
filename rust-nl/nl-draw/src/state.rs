//! What the runtime passes for one draw. Arguments of a GX2 call are null
//! until the game makes that call.

use nl_shader::ProgramId;
use nl_shader::pack::Interface;

pub const TEXTURE_UNITS: usize = 32;
pub const SAMPLER_UNITS: usize = 18;
pub const BLOCKS: usize = 16;
pub const TARGETS: usize = 8;
pub const ATTRIBUTE_BUFFERS: usize = 16;

/// Of no size when the game set none, so everything in it reads as zero.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NlAttributeBuffer {
    pub address: u32,
    pub size: u32,
    pub stride: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlUniformBlock {
    pub valid: bool,
    pub address: u32,
    pub size: u32,
}

/// What the game set for one shader stage.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlStageState {
    /// 1024 words.
    pub registers: *const u32,
    /// Addresses for 32 units.
    pub textures: *const u32,
    /// Addresses for 18 units.
    pub samplers: *const u32,
    /// Optional bind-time snapshots: 32 * 0x9C bytes, or null to read guest RAM.
    pub texture_bytes: *const u8,
    /// Optional bind-time snapshots: 18 * 0x0C bytes, or null to read guest RAM.
    pub sampler_bytes: *const u8,
    pub blocks: [NlUniformBlock; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlDrawState {
    pub primitive: u32,
    pub count: u32,
    pub indexed: bool,
    pub index_type: u32,
    pub indices: u32,
    pub base_vertex: u32,
    pub instances: u32,
    pub fetch_shader: u32,
    pub depth_buffer: u32,
    /// GX2SetPrimitiveRestartIndex, 1 word.
    pub restart_index: *const u32,
    /// GX2SetDepthStencilControl, 13 words.
    pub depth_stencil: *const u32,
    /// GX2SetStencilMask, 6 words.
    pub stencil_mask: *const u32,
    /// GX2SetPolygonControl, 8 words.
    pub polygon_control: *const u32,
    /// Front scale and offset, the same for the back, clamp. Never null.
    pub polygon_offset: *const u32,
    /// GX2SetColorControl, 4 words.
    pub color_control: *const u32,
    /// GX2SetBlendControl of each target, 8 words.
    pub blend_controls: [*const u32; 8],
    /// Address of each GX2ColorBuffer, 1 word.
    pub color_buffers: [*const u32; 8],
    /// Snapshot of each GX2ColorBuffer captured when set, or null.
    pub color_target_bytes: [*const u8; 8],
    /// Snapshot of the GX2DepthBuffer captured when set, or null.
    pub depth_target_bytes: *const u8,
    /// GX2SetTargetChannelMasks, 8 words.
    pub channel_masks: *const u32,
    /// GX2SetBlendConstantColor, 4 words.
    pub blend_constant: *const u32,
    /// GX2SetAlphaTest, 3 words.
    pub alpha_test: *const u32,
    /// GX2SetViewport, 6 words.
    pub viewport: *const u32,
    /// GX2SetScissor, 4 words.
    pub scissor: *const u32,
    pub attribute_buffers: [NlAttributeBuffer; ATTRIBUTE_BUFFERS],
    pub vertex: NlStageState,
    pub pixel: NlStageState,
}

/// A translated shader of the pack and what it reads and writes.
#[derive(Clone, Copy)]
pub struct StageShader<'a> {
    pub id: ProgramId,
    pub code: &'a [u32],
    pub interface: &'a Interface,
}

/// # Safety
/// `words` must be null or have `N` readable words.
pub unsafe fn arguments<const N: usize>(words: *const u32) -> Option<[u32; N]> {
    unsafe { words.cast::<[u32; N]>().as_ref() }.copied()
}

/// # Safety
/// `data` must have `count` readable items that outlive `'a`.
pub unsafe fn items<'a, T>(data: *const T, count: usize) -> &'a [T] {
    if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data, count) }
    }
}
