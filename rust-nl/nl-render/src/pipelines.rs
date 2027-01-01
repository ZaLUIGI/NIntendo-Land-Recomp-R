//! Shaders, pipelines and samplers, each made once.

use crate::api::{NlDepthBias, NlPipelineState, NlSampler, NlShader};
use crate::arena::word_bytes;
use crate::fast_hash::FastMap;
use crate::gpu::Gpu;
use crate::made_ahead::{MadeAhead, Wanted};
use crate::recipes::Recipes;
use crate::renderer::words;
use crate::sdl::{self, Handle};
use crate::state::{blend_state, compare_op, primitive, sampler_info, stencil_face};
use crate::textures::hash_bytes;

use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::path::Path;

/// Both uniform buffers of a stage: the registers and its parameters.
const STAGE_UNIFORM_BUFFERS: u32 = 2;
pub(crate) const MAX_COLOR_TARGETS: usize = 8;

/// Small inline-backed list that avoids heap allocation for typical draws.
#[derive(Clone)]
pub(crate) enum SmallList<T, const N: usize> {
    Inline { data: [T; N], len: usize },
    Heap(Vec<T>),
}

impl<T: Copy + Default, const N: usize> SmallList<T, N> {
    pub(crate) fn new() -> Self {
        Self::Inline {
            data: [T::default(); N],
            len: 0,
        }
    }

    pub(crate) fn push(&mut self, value: T) {
        match self {
            Self::Inline { data, len } if *len < N => {
                data[*len] = value;
                *len += 1;
            }
            Self::Inline { data, len } => {
                let mut vec = Vec::with_capacity(N * 2);
                vec.extend_from_slice(&data[..*len]);
                vec.push(value);
                *self = Self::Heap(vec);
            }
            Self::Heap(vec) => vec.push(value),
        }
    }

    pub(crate) fn from_exact(mut iter: impl Iterator<Item = T>) -> Self {
        let mut data = [T::default(); N];
        let mut len = 0;
        while let Some(item) = iter.next() {
            if len < N {
                data[len] = item;
                len += 1;
            } else {
                let mut vec = Vec::with_capacity(N * 2);
                vec.extend_from_slice(&data);
                vec.push(item);
                vec.extend(iter);
                return Self::Heap(vec);
            }
        }
        Self::Inline { data, len }
    }
}

impl<T, const N: usize> SmallList<T, N> {
    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Inline { data, len } => &mut data[..*len],
            Self::Heap(vec) => vec.as_mut_slice(),
        }
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Inline { data, len } => &data[..*len],
            Self::Heap(vec) => vec.as_slice(),
        }
    }
}

impl<T, const N: usize> Deref for SmallList<T, N> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T: PartialEq, const N: usize> PartialEq for SmallList<T, N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq, const N: usize> Eq for SmallList<T, N> {}

impl<T: Hash, const N: usize> Hash for SmallList<T, N> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub vertex: [u8; 16],
    pub pixel: Option<[u8; 16]>,
    pub state: NlPipelineState,
    /// Location and whether it steps per instance, one buffer each.
    pub(crate) attributes: SmallList<(u32, bool), 16>,
    /// SDL formats; a gap in the guest's targets has no write mask.
    pub(crate) colors: [(i32, bool); MAX_COLOR_TARGETS],
    pub(crate) color_count: u8,
    pub depth: Option<i32>,
}

type SamplerKey = ([u8; 8], [u32; 4], bool);

pub struct Pipelines {
    /// Each with the hash of its code.
    shaders: FastMap<([u8; 16], i32), (Handle, u64)>,
    /// Fragment shaders that read `BuiltIn FragCoord`.
    frag_coord: FastMap<[u8; 16], ()>,
    pipelines: FastMap<PipelineKey, Handle>,
    samplers: FastMap<SamplerKey, Handle>,
    pub swizzle_vertex: Handle,
    pub swizzle_fragment: Handle,
    pub block_fragment: Handle,
    pub sharpen_fragment: Handle,
    empty_fragment: Handle,
    /// By fragment shader and destination format.
    pub fills: FastMap<(Handle, i32), Handle>,
    /// Where new pipelines are noted for the next start.
    recipes: Option<Recipes>,
    ahead: Option<MadeAhead>,
}

impl Pipelines {
    pub fn new(
        gpu: Gpu,
        swizzle: &[u32],
        pick: &[u32],
        block: &[u32],
        sharpen: &[u32],
        empty: &[u32],
    ) -> Result<Self, String> {
        Ok(Self {
            shaders: FastMap::default(),
            frag_coord: FastMap::default(),
            pipelines: FastMap::default(),
            samplers: FastMap::default(),
            swizzle_vertex: gpu.shader(swizzle, sdl::STAGE_VERTEX, 0, 0, 0)?,
            swizzle_fragment: gpu.shader(pick, sdl::STAGE_FRAGMENT, 1, 0, 1)?,
            block_fragment: gpu.shader(block, sdl::STAGE_FRAGMENT, 1, 0, 1)?,
            sharpen_fragment: gpu.shader(sharpen, sdl::STAGE_FRAGMENT, 1, 0, 1)?,
            empty_fragment: gpu.shader(empty, sdl::STAGE_FRAGMENT, 0, 0, 0)?,
            fills: FastMap::default(),
            recipes: None,
            ahead: None,
        })
    }

    /// Makes the pipelines noted in the file at `path` ahead, and notes new
    /// ones there. One whose shaders have changed is left out. A title also
    /// plays without the file. `find` gives a vertex shader or a pixel shader.
    ///
    /// # Safety
    /// The words of the shaders found must be readable.
    pub unsafe fn make_ahead(
        &mut self,
        gpu: Gpu,
        path: &Path,
        find: impl Fn(&[u8; 16], bool) -> Option<NlShader>,
    ) {
        let Ok((recipes, noted)) = Recipes::open(path) else {
            return;
        };
        self.recipes = Some(recipes);
        let mut make = |id: &[u8; 16], stage| {
            let found = find(id, stage == sdl::STAGE_VERTEX)?;
            unsafe { self.shader(gpu, &found, stage) }.ok()
        };
        let wanted = |(key, code): (PipelineKey, u64)| {
            make(&key.vertex, sdl::STAGE_VERTEX)?;
            if let Some(pixel) = &key.pixel {
                make(pixel, sdl::STAGE_FRAGMENT)?;
            }
            Some((key, code))
        };
        let made: Vec<_> = noted.into_iter().filter_map(wanted).collect();
        let wanted = |(key, code)| {
            let (vertex, pixel, now) = self.shaders_of(&key);
            (code == now).then_some(Wanted { key, vertex, pixel })
        };
        let wanted = made.into_iter().filter_map(wanted).collect();
        self.ahead = Some(MadeAhead::start(gpu, wanted));
    }

    /// # Safety
    /// The shader's words must be readable.
    pub unsafe fn shader(
        &mut self,
        gpu: Gpu,
        shader: &NlShader,
        stage: i32,
    ) -> Result<Handle, String> {
        if let Some(&(handle, _)) = self.shaders.get(&(shader.id, stage)) {
            return Ok(handle);
        }
        let code = unsafe { words(&shader.code) };
        let handle = gpu.shader(
            code,
            stage,
            shader.sampler_count,
            shader.storage_count,
            STAGE_UNIFORM_BUFFERS,
        )?;
        let hash = hash_bytes(0, word_bytes(code));
        if stage == sdl::STAGE_FRAGMENT && uses_frag_coord(code) {
            self.frag_coord.insert(shader.id, ());
        }
        self.shaders.insert((shader.id, stage), (handle, hash));
        Ok(handle)
    }

    pub fn pixel_uses_frag_coord(&self, id: &[u8; 16]) -> bool {
        self.frag_coord.contains_key(id)
    }

    /// The vertex and the pixel shader, both made already, and the hash of
    /// their code.
    fn shaders_of(&self, key: &PipelineKey) -> (Handle, Handle, u64) {
        let (vertex, code) = self.shaders[&(key.vertex, sdl::STAGE_VERTEX)];
        let Some(id) = key.pixel else {
            return (vertex, self.empty_fragment, code);
        };
        let (pixel, pixel_code) = self.shaders[&(id, sdl::STAGE_FRAGMENT)];
        (vertex, pixel, hash_bytes(code, &pixel_code.to_le_bytes()))
    }

    pub fn pipeline(&mut self, gpu: Gpu, key: &PipelineKey) -> Result<Handle, String> {
        if let Some(&handle) = self.pipelines.get(key) {
            return Ok(handle);
        }
        if let Some(ahead) = &self.ahead {
            ahead.collect(gpu, &mut self.pipelines);
            if let Some(&handle) = self.pipelines.get(key) {
                return Ok(handle);
            }
        }
        let (vertex, pixel, code) = self.shaders_of(key);
        let handle = build(gpu, key, vertex, pixel)?;
        self.pipelines.insert(key.clone(), handle);
        if let Some(recipes) = &mut self.recipes {
            recipes.add(key, code);
        }
        Ok(handle)
    }

    pub fn sampler(
        &mut self,
        gpu: Gpu,
        sampler: &NlSampler,
        compare: bool,
    ) -> Result<Handle, String> {
        let s = sampler;
        let key = (
            [
                s.clamp[0],
                s.clamp[1],
                s.clamp[2],
                u8::from(s.min_linear),
                u8::from(s.mag_linear),
                s.mip_filter,
                s.compare,
                s.max_anisotropy.min(16) as u8,
            ],
            [s.min_lod, s.max_lod, s.lod_bias, 0.0].map(f32::to_bits),
            compare,
        );
        if let Some(&handle) = self.samplers.get(&key) {
            return Ok(handle);
        }
        let handle = gpu.sampler(&sampler_info(sampler, compare))?;
        self.samplers.insert(key, handle);
        Ok(handle)
    }

    pub fn release(&mut self, gpu: Gpu) {
        if let Some(mut ahead) = self.ahead.take() {
            ahead.stop();
            ahead.collect(gpu, &mut self.pipelines);
        }
        unsafe {
            for &pipeline in self.pipelines.values().chain(self.fills.values()) {
                sdl::SDL_ReleaseGPUGraphicsPipeline(gpu.device, pipeline);
            }
            let fixed = [
                self.swizzle_vertex,
                self.swizzle_fragment,
                self.block_fragment,
                self.sharpen_fragment,
                self.empty_fragment,
            ];
            let made = self.shaders.values().map(|(handle, _)| handle);
            for &shader in made.chain(&fixed) {
                sdl::SDL_ReleaseGPUShader(gpu.device, shader);
            }
            for &sampler in self.samplers.values() {
                sdl::SDL_ReleaseGPUSampler(gpu.device, sampler);
            }
        }
    }
}

fn depth_stencil(state: &NlPipelineState) -> sdl::DepthStencilState {
    sdl::DepthStencilState {
        compare_op: compare_op(state.depth_compare),
        back_stencil_state: stencil_face(&state.stencil_back),
        front_stencil_state: stencil_face(&state.stencil_front),
        compare_mask: state.stencil_compare_mask,
        write_mask: state.stencil_write_mask,
        enable_depth_test: state.depth_test,
        enable_depth_write: state.depth_write,
        enable_stencil_test: state.stencil_test,
        ..Default::default()
    }
}

fn rasterizer(state: &NlPipelineState) -> sdl::RasterizerState {
    sdl::RasterizerState {
        // Points cannot be asked for, so only lines differ from filling.
        fill_mode: i32::from(state.fill == 1),
        cull_mode: i32::from(state.cull.min(2)),
        front_face: i32::from(state.front_face),
        depth_bias_constant_factor: state.depth_bias.constant,
        depth_bias_clamp: state.depth_bias.clamp,
        depth_bias_slope_factor: state.depth_bias.slope,
        enable_depth_bias: state.depth_bias != NlDepthBias::default(),
        enable_depth_clip: true,
        ..Default::default()
    }
}

/// Scans SPIR-V decorations (before the first function) for `BuiltIn FragCoord`.
fn uses_frag_coord(spirv: &[u32]) -> bool {
    const OP_DECORATE: u32 = 71;
    const OP_FUNCTION: u32 = 54;
    const BUILTIN: u32 = 11;
    const FRAG_COORD: u32 = 15;
    let mut i = 5;
    while i < spirv.len() {
        let header = spirv[i];
        let count = (header >> 16) as usize;
        let opcode = header & 0xFFFF;
        if count == 0 || i + count > spirv.len() || opcode == OP_FUNCTION {
            break;
        }
        if opcode == OP_DECORATE
            && count >= 4
            && spirv[i + 2] == BUILTIN
            && spirv[i + 3] == FRAG_COORD
        {
            return true;
        }
        i += count;
    }
    false
}

pub fn build(gpu: Gpu, key: &PipelineKey, vertex: Handle, pixel: Handle) -> Result<Handle, String> {
    let buffers: Vec<_> = (0u32..)
        .zip(key.attributes.iter())
        .map(|(slot, &(_, per_instance))| sdl::VertexBufferDescription {
            slot,
            pitch: 16,
            input_rate: i32::from(per_instance),
            instance_step_rate: 0,
        })
        .collect();
    let attributes: Vec<_> = (0u32..)
        .zip(key.attributes.iter())
        .map(|(buffer_slot, &(location, _))| sdl::VertexAttribute {
            location,
            buffer_slot,
            format: sdl::VERTEX_UINT4,
            offset: 0,
        })
        .collect();
    let color_slice = &key.colors[..key.color_count as usize];
    let mut colors: [sdl::ColorTargetDescription; MAX_COLOR_TARGETS] =
        std::array::from_fn(|_| sdl::ColorTargetDescription {
            format: sdl::FORMAT_INVALID,
            blend_state: sdl::ColorTargetBlendState::default(),
        });
    for (dst, (&(format, used), blend)) in colors
        .iter_mut()
        .zip(color_slice.iter().zip(&key.state.color))
    {
        let mut blend_state = blend_state(blend);
        if !used {
            blend_state.color_write_mask = 0;
            blend_state.enable_blend = false;
        }
        *dst = sdl::ColorTargetDescription {
            format,
            blend_state,
        };
    }
    gpu.pipeline(&sdl::GraphicsPipelineCreateInfo {
        vertex_shader: vertex,
        fragment_shader: pixel,
        vertex_input_state: sdl::VertexInputState {
            vertex_buffer_descriptions: buffers.as_ptr(),
            num_vertex_buffers: buffers.len() as u32,
            vertex_attributes: attributes.as_ptr(),
            num_vertex_attributes: attributes.len() as u32,
        },
        primitive_type: primitive(key.state.topology),
        rasterizer_state: rasterizer(&key.state),
        multisample_state: Default::default(),
        depth_stencil_state: depth_stencil(&key.state),
        target_info: sdl::GraphicsPipelineTargetInfo {
            color_target_descriptions: colors.as_ptr(),
            num_color_targets: color_slice.len() as u32,
            depth_stencil_format: key.depth.unwrap_or(sdl::FORMAT_INVALID),
            has_depth_stencil_target: key.depth.is_some(),
            padding1: 0,
            padding2: 0,
            padding3: 0,
        },
        props: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::uses_frag_coord;

    #[test]
    fn detects_builtin_frag_coord_decoration_before_functions() {
        let with_frag = [
            0x0723_0203,
            0,
            0,
            0,
            0,
            (4 << 16) | 71,
            7,
            11,
            15, // OpDecorate %7 BuiltIn FragCoord
            (5 << 16) | 54,
            1,
            2,
            0,
            3, // OpFunction
        ];
        assert!(uses_frag_coord(&with_frag));

        let other_builtin = [
            0x0723_0203,
            0,
            0,
            0,
            0,
            (4 << 16) | 71,
            7,
            11,
            0, // OpDecorate %7 BuiltIn Position
            (5 << 16) | 54,
            1,
            2,
            0,
            3,
        ];
        assert!(!uses_frag_coord(&other_builtin));

        let after_function = [
            0x0723_0203,
            0,
            0,
            0,
            0,
            (5 << 16) | 54,
            1,
            2,
            0,
            3,
            (4 << 16) | 71,
            7,
            11,
            15,
        ];
        assert!(!uses_frag_coord(&after_function));
    }
}
