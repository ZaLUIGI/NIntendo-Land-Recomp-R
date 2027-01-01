//! Moving one texture's contents into another: a copy of the bits, a scaled
//! blit, or a pass that rearranges channels.

use crate::api::NlSampler;
use crate::layered::Place;
use crate::renderer::{Renderer, Texture, TextureId};
use crate::sdl::{self, Handle};
use crate::state::{Blocks, is_srgb, select_is_identity};
use crate::targets::color_attachment;
use std::ptr::null_mut;

/// Nearest texel of whatever level the shader names.
const LEVEL_SAMPLER: NlSampler = NlSampler {
    clamp: [2; 3],
    min_linear: false,
    mag_linear: false,
    mip_filter: 1,
    compare: 0,
    max_anisotropy: 1,
    min_lod: 0.0,
    max_lod: 16.0,
    lod_bias: 0.0,
};

pub const FIRST: Place = Place { level: 0, layer: 0 };

/// Whether one is the plain and the other the sRGB form of the same bytes.
pub fn differ_in_srgb(a: &Texture, b: &Texture) -> bool {
    matches!(
        (a.format, b.format),
        (sdl::FORMAT_RGBA8, sdl::FORMAT_RGBA8_SRGB) | (sdl::FORMAT_RGBA8_SRGB, sdl::FORMAT_RGBA8)
    )
}

impl Renderer {
    pub fn convert(
        &mut self,
        source: TextureId,
        destination: TextureId,
        select: [u8; 4],
    ) -> Result<(), String> {
        if let Some(recording) = self.recorder() {
            recording.convert(source, destination, select, None);
        }
        let from = self.store.get(source).ok_or("no source texture")?;
        let to = self
            .store
            .get(destination)
            .ok_or("no destination texture")?;
        let same_size = from.width == to.width && from.height == to.height;
        let recoded = differ_in_srgb(&from, &to);
        if (recoded || !select_is_identity(from.format, select)) && !from.depth {
            return self.swizzle_level(source, 0, destination, FIRST, select);
        }
        if same_size && from.format == to.format {
            self.copy(&from, &to);
        } else if from.depth || to.depth {
            return Err("depth buffers cannot be converted".to_owned());
        } else {
            self.blit(
                from.raw,
                (from.width, from.height),
                to.raw,
                (to.width, to.height),
            );
        }
        Ok(())
    }

    fn copy(&mut self, from: &Texture, to: &Texture) {
        self.batch.end_pass();
        let commands = self.batch.commands();
        let at = |texture| sdl::TextureLocation {
            texture,
            mip_level: 0,
            layer: 0,
            x: 0,
            y: 0,
            z: 0,
        };
        unsafe {
            let pass = sdl::SDL_BeginGPUCopyPass(commands);
            sdl::SDL_CopyGPUTextureToTexture(
                pass,
                &at(from.raw),
                &at(to.raw),
                to.width,
                to.height,
                1,
                false,
            );
            sdl::SDL_EndGPUCopyPass(pass);
        }
    }

    pub fn blit(&mut self, from: Handle, from_size: (u32, u32), to: Handle, to_size: (u32, u32)) {
        self.batch.end_pass();
        let commands = self.batch.commands();
        let region = |texture, (w, h)| sdl::BlitRegion {
            texture,
            mip_level: 0,
            layer_or_depth_plane: 0,
            x: 0,
            y: 0,
            w,
            h,
        };
        let info = sdl::BlitInfo {
            source: region(from, from_size),
            destination: region(to, to_size),
            load_op: sdl::DONT_CARE,
            clear_color: sdl::Color::default(),
            flip_mode: 0,
            filter: sdl::FILTER_LINEAR,
            cycle: false,
            padding1: 0,
            padding2: 0,
            padding3: 0,
        };
        unsafe { sdl::SDL_BlitGPUTexture(commands, &info) };
    }

    pub(crate) fn fill_pipeline(
        &mut self,
        fragment: Handle,
        format: i32,
    ) -> Result<Handle, String> {
        if let Some(&pipeline) = self.pipelines.fills.get(&(fragment, format)) {
            return Ok(pipeline);
        }
        let target = sdl::ColorTargetDescription {
            format,
            blend_state: Default::default(),
        };
        let pipeline = self.gpu.pipeline(&sdl::GraphicsPipelineCreateInfo {
            vertex_shader: self.pipelines.swizzle_vertex,
            fragment_shader: fragment,
            vertex_input_state: sdl::VertexInputState {
                vertex_buffer_descriptions: std::ptr::null(),
                num_vertex_buffers: 0,
                vertex_attributes: std::ptr::null(),
                num_vertex_attributes: 0,
            },
            primitive_type: 0,
            rasterizer_state: Default::default(),
            multisample_state: Default::default(),
            depth_stencil_state: Default::default(),
            target_info: sdl::GraphicsPipelineTargetInfo {
                color_target_descriptions: &target,
                num_color_targets: 1,
                depth_stencil_format: sdl::FORMAT_INVALID,
                has_depth_stencil_target: false,
                padding1: 0,
                padding2: 0,
                padding3: 0,
            },
            props: 0,
        })?;
        self.pipelines.fills.insert((fragment, format), pipeline);
        Ok(pipeline)
    }

    /// Draws one level of `destination` from the same level of `source`, the
    /// channels picked by `select`.
    pub fn swizzle_level(
        &mut self,
        source: TextureId,
        source_level: u32,
        destination: TextureId,
        place: Place,
        select: [u8; 4],
    ) -> Result<(), String> {
        self.fill_level((source, source_level), None, destination, place, select)
    }

    /// Draws one level of `destination` from the blocks in `source`'s texels.
    pub fn unpack_blocks(
        &mut self,
        source: TextureId,
        blocks: Blocks,
        destination: TextureId,
        place: Place,
        select: [u8; 4],
    ) -> Result<(), String> {
        self.fill_level((source, 0), Some(blocks), destination, place, select)
    }

    fn fill_level(
        &mut self,
        (source, source_level): (TextureId, u32),
        blocks: Option<Blocks>,
        destination: TextureId,
        place: Place,
        select: [u8; 4],
    ) -> Result<(), String> {
        let from = self.store.get(source).ok_or("no source texture")?;
        let to = self
            .store
            .get(destination)
            .ok_or("no destination texture")?;
        if place.level >= to.levels {
            return Err("no such level in the destination".into());
        }
        let fragment = match blocks {
            Some(_) => self.pipelines.block_fragment,
            None => self.pipelines.swizzle_fragment,
        };
        let pipeline = self.fill_pipeline(fragment, to.format)?;
        let sampler = self.pipelines.sampler(self.gpu, &LEVEL_SAMPLER, false)?;
        let width = (to.width >> place.level).max(1) as f32;
        let height = (to.height >> place.level).max(1) as f32;
        let mut parameters = [0u32; 12];
        parameters[..4].copy_from_slice(&select.map(u32::from));
        parameters[4..8]
            .copy_from_slice(&[width, height, source_level as f32, 0.0].map(f32::to_bits));
        let flags = match blocks {
            Some(blocks) => (is_srgb(to.format), blocks == Blocks::Bc1),
            None if differ_in_srgb(&from, &to) => (is_srgb(to.format), is_srgb(from.format)),
            None => (false, false),
        };
        (parameters[8], parameters[9]) = (flags.0.into(), flags.1.into());
        self.batch.end_pass();
        let commands = self.batch.commands();
        let info = sdl::ColorTargetInfo {
            layer_or_depth_plane: place.layer,
            ..color_attachment(to.raw, place.level, sdl::DONT_CARE, sdl::Color::default())
        };
        let binding = sdl::TextureSamplerBinding {
            texture: from.raw,
            sampler,
        };
        unsafe {
            sdl::SDL_PushGPUFragmentUniformData(
                commands,
                0,
                parameters.as_ptr().cast(),
                std::mem::size_of_val(&parameters) as u32,
            );
            let pass = sdl::SDL_BeginGPURenderPass(commands, &info, 1, null_mut());
            sdl::SDL_BindGPUGraphicsPipeline(pass, pipeline);
            sdl::SDL_BindGPUFragmentSamplers(pass, 0, &binding, 1);
            sdl::SDL_DrawGPUPrimitives(pass, 3, 1, 0, 0);
            sdl::SDL_EndGPURenderPass(pass);
        }
        Ok(())
    }
}
