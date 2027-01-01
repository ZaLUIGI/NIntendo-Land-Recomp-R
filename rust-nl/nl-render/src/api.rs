//! What crosses the boundary with C++.

/// SPIR-V, borrowed for the length of the call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlSpirv {
    pub words: *const u32,
    pub count: usize,
}

#[repr(C)]
pub struct NlRenderConfig {
    /// UTF-8 folder of the title, whose metadata names the windows.
    pub title_root: *const u8,
    pub title_root_length: usize,
    /// UTF-8 name used when the title has no metadata.
    pub program_name: *const u8,
    pub program_name_length: usize,
    /// Without windows the screens can only be read back.
    pub windows: bool,
    pub debug: bool,
    /// Copies a texture with its channels rearranged.
    pub swizzle_vertex: NlSpirv,
    pub swizzle_fragment: NlSpirv,
    /// Unpacks BC1 and BC3 blocks the game drew as texels.
    pub block_fragment: NlSpirv,
    /// Sharpens the finished picture while presenting it to a window.
    pub sharpen_fragment: NlSpirv,
    /// For draws that have no pixel shader.
    pub empty_fragment: NlSpirv,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlShader {
    /// Empty when the draw has no shader for the stage.
    pub code: NlSpirv,
    pub id: [u8; 16],
    pub sampler_count: u32,
    pub storage_count: u32,
}

/// One level and slice of a colour or depth buffer.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlImage {
    pub address: u32,
    pub mip: u32,
    pub slice: u32,
    /// GX2 surface format.
    pub format: u32,
    /// Size of this level.
    pub width: u32,
    pub height: u32,
    pub bound: bool,
    pub depth: bool,
}

/// Everything that tells one texture from another, apart from its bytes.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct NlTextureKey {
    pub image: u32,
    pub mips: u32,
    pub format: u32,
    pub dim: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub pitch: u32,
    pub tile_mode: u32,
    pub tile_swizzle: u32,
    pub first_mip: u32,
    pub mip_count: u32,
    pub first_slice: u32,
    /// Component selects: red, green, blue, alpha, zero, one.
    pub select: [u8; 4],
    /// Sampler kind: plain, depth compare, cube, cube array, volume, array.
    pub kind: u32,
}

#[repr(C)]
pub struct NlTextureLevel {
    pub width: u32,
    pub height: u32,
    /// All layers, one after another.
    pub data: *const u8,
    pub length: usize,
}

#[repr(C)]
pub struct NlTextureData {
    /// HostTextureFormat of the runtime.
    pub format: u32,
    pub levels: *const NlTextureLevel,
    pub level_count: u32,
    /// Layers or depth of the first level; six for each cube.
    pub layers: u32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NlTextureState {
    /// The handle can be bound.
    Ready,
    /// Call nl_render_check_texture with the guest bytes.
    NeedBytes,
    /// Call nl_render_upload_texture with the decoded texture.
    NeedData,
}

#[repr(C)]
pub struct NlTextureAnswer {
    pub state: NlTextureState,
    pub handle: u64,
}

/// The decoded sampler registers.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlSampler {
    pub clamp: [u8; 3],
    pub min_linear: bool,
    pub mag_linear: bool,
    pub mip_filter: u8,
    pub compare: u8,
    pub max_anisotropy: u32,
    pub min_lod: f32,
    pub max_lod: f32,
    pub lod_bias: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlBinding {
    /// Zero when the game set no usable texture.
    pub texture: u64,
    pub kind: u32,
    pub sampler: NlSampler,
}

/// Four words per element, as the hardware's vertex fetch leaves them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlVertexStream {
    pub words: *const u32,
    pub element_count: u32,
    pub location: u32,
    pub per_instance: bool,
    /// The words are integers rather than floats.
    pub integer: bool,
    /// The renderer keeps the vertices, at `place`, and `words` is not read.
    /// Rectangles cannot be drawn from kept ones.
    pub kept: bool,
    pub place: u32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NlStencilFace {
    pub compare: u8,
    pub pass: u8,
    pub depth_fail: u8,
    pub fail: u8,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NlBlend {
    pub enabled: bool,
    pub color_source: u8,
    pub color_destination: u8,
    pub color_op: u8,
    pub alpha_source: u8,
    pub alpha_destination: u8,
    pub alpha_op: u8,
    pub write_mask: u8,
}

/// The numbering of every field is the runtime's PipelineState.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlDepthBias {
    pub constant: f32,
    pub slope: f32,
    pub clamp: f32,
}

impl NlDepthBias {
    fn bits(&self) -> [u32; 3] {
        [self.constant, self.slope, self.clamp].map(f32::to_bits)
    }
}

impl PartialEq for NlDepthBias {
    fn eq(&self, other: &Self) -> bool {
        self.bits() == other.bits()
    }
}

impl Eq for NlDepthBias {}

impl std::hash::Hash for NlDepthBias {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.bits().hash(state);
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NlPipelineState {
    pub depth_bias: NlDepthBias,
    pub topology: u8,
    pub cull: u8,
    pub front_face: u8,
    pub fill: u8,
    pub depth_test: bool,
    pub depth_write: bool,
    pub depth_compare: u8,
    pub stencil_test: bool,
    pub stencil_front: NlStencilFace,
    pub stencil_back: NlStencilFace,
    pub stencil_compare_mask: u8,
    pub stencil_write_mask: u8,
    pub color: [NlBlend; 8],
}

/// The stage's second uniform buffer.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlStageParameters {
    pub block_base: [i32; 16],
    /// Depth adjustment of the vertex stage, alpha test of the pixel stage.
    pub values: [f32; 4],
}

#[repr(C)]
pub struct NlStage {
    pub shader: NlShader,
    /// 1024 register words.
    pub registers: *const u32,
    pub parameters: NlStageParameters,
    pub blocks: *const u8,
    pub block_bytes: usize,
    pub bindings: *const NlBinding,
    pub binding_count: u32,
}

#[repr(C)]
pub struct NlDraw {
    pub vertex: NlStage,
    pub pixel: NlStage,
    pub pipeline: NlPipelineState,
    pub streams: *const NlVertexStream,
    pub stream_count: u32,
    pub indices: *const u32,
    pub index_count: u32,
    /// Every three indices are a rectangle missing its fourth corner.
    pub rects: bool,
    pub instance_count: u32,
    /// x, y, width, height, near, far.
    pub viewport: [f32; 6],
    /// x, y, width, height.
    pub scissor: [u32; 4],
    pub blend_constant: [f32; 4],
    pub stencil_reference: u8,
    pub colors: [NlImage; 8],
    pub depth: NlImage,
}
