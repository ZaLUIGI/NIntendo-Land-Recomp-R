//! Shaders, pipelines and samplers, each made once.

use crate::api::{NlDepthBias, NlPipelineState, NlSampler, NlShader};
use crate::fast_hash::FastMap;
use crate::gpu::Gpu;
use crate::renderer::words;
use crate::sdl::{self, Handle};
use crate::state::{blend_state, compare_op, primitive, sampler_info, stencil_face};

/// Both uniform buffers of a stage: the registers and its parameters.
const STAGE_UNIFORM_BUFFERS: u32 = 2;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub vertex: [u8; 16],
    pub pixel: Option<[u8; 16]>,
    pub state: NlPipelineState,
    /// Location and whether it steps per instance, one buffer each.
    pub attributes: Vec<(u32, bool)>,
    /// SDL formats; a gap in the guest's targets has no write mask.
    pub colors: Vec<(i32, bool)>,
    pub depth: Option<i32>,
}

type SamplerKey = ([u8; 8], [u32; 4], bool);

pub struct Pipelines {
    shaders: FastMap<([u8; 16], i32), Handle>,
    pipelines: FastMap<PipelineKey, Handle>,
    samplers: FastMap<SamplerKey, Handle>,
    pub swizzle_vertex: Handle,
    pub swizzle_fragment: Handle,
    pub block_fragment: Handle,
    empty_fragment: Handle,
    /// By fragment shader and destination format.
    pub fills: FastMap<(Handle, i32), Handle>,
}

impl Pipelines {
    pub fn new(
        gpu: Gpu,
        swizzle: &[u32],
        pick: &[u32],
        block: &[u32],
        empty: &[u32],
    ) -> Result<Self, String> {
        Ok(Self {
            shaders: FastMap::default(),
            pipelines: FastMap::default(),
            samplers: FastMap::default(),
            swizzle_vertex: gpu.shader(swizzle, sdl::STAGE_VERTEX, 0, 0, 0)?,
            swizzle_fragment: gpu.shader(pick, sdl::STAGE_FRAGMENT, 1, 0, 1)?,
            block_fragment: gpu.shader(block, sdl::STAGE_FRAGMENT, 1, 0, 1)?,
            empty_fragment: gpu.shader(empty, sdl::STAGE_FRAGMENT, 0, 0, 0)?,
            fills: FastMap::default(),
        })
    }

    /// # Safety
    /// The shader's words must be readable.
    pub unsafe fn shader(
        &mut self,
        gpu: Gpu,
        shader: &NlShader,
        stage: i32,
    ) -> Result<Handle, String> {
        if let Some(&handle) = self.shaders.get(&(shader.id, stage)) {
            return Ok(handle);
        }
        let handle = gpu.shader(
            unsafe { words(&shader.code) },
            stage,
            shader.sampler_count,
            shader.storage_count,
            STAGE_UNIFORM_BUFFERS,
        )?;
        self.shaders.insert((shader.id, stage), handle);
        Ok(handle)
    }

    pub fn pipeline(&mut self, gpu: Gpu, key: &PipelineKey) -> Result<Handle, String> {
        if let Some(&handle) = self.pipelines.get(key) {
            return Ok(handle);
        }
        let vertex = self.shaders[&(key.vertex, sdl::STAGE_VERTEX)];
        let pixel = key.pixel.map_or(self.empty_fragment, |id| {
            self.shaders[&(id, sdl::STAGE_FRAGMENT)]
        });
        let handle = build(gpu, key, vertex, pixel)?;
        self.pipelines.insert(key.clone(), handle);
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
        unsafe {
            for &pipeline in self.pipelines.values().chain(self.fills.values()) {
                sdl::SDL_ReleaseGPUGraphicsPipeline(gpu.device, pipeline);
            }
            let fixed = [
                self.swizzle_vertex,
                self.swizzle_fragment,
                self.block_fragment,
                self.empty_fragment,
            ];
            for &shader in self.shaders.values().chain(&fixed) {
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

fn build(gpu: Gpu, key: &PipelineKey, vertex: Handle, pixel: Handle) -> Result<Handle, String> {
    let buffers: Vec<_> = (0u32..)
        .zip(&key.attributes)
        .map(|(slot, &(_, per_instance))| sdl::VertexBufferDescription {
            slot,
            pitch: 16,
            input_rate: i32::from(per_instance),
            instance_step_rate: 0,
        })
        .collect();
    let attributes: Vec<_> = (0u32..)
        .zip(&key.attributes)
        .map(|(buffer_slot, &(location, _))| sdl::VertexAttribute {
            location,
            buffer_slot,
            format: sdl::VERTEX_UINT4,
            offset: 0,
        })
        .collect();
    let colors: Vec<_> = key
        .colors
        .iter()
        .zip(&key.state.color)
        .map(|(&(format, used), blend)| {
            let mut blend_state = blend_state(blend);
            if !used {
                blend_state.color_write_mask = 0;
                blend_state.enable_blend = false;
            }
            sdl::ColorTargetDescription {
                format,
                blend_state,
            }
        })
        .collect();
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
            num_color_targets: colors.len() as u32,
            depth_stencil_format: key.depth.unwrap_or(sdl::FORMAT_INVALID),
            has_depth_stencil_target: key.depth.is_some(),
            padding1: 0,
            padding2: 0,
            padding3: 0,
        },
        props: 0,
    })
}
