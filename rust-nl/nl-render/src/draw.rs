//! One draw: its targets, pipeline, data and bindings.

use crate::api::{NlDraw, NlImage, NlStage, NlVertexStream};
use crate::arena::{ARENA_BYTES, word_bytes};
use crate::pipelines::{MAX_COLOR_TARGETS, PipelineKey, SmallList};
use crate::rects;
use crate::renderer::{Renderer, TextureId, slice};
use crate::sdl::{self, Handle};
use crate::state::{clip_scissor, override_sampler};
use crate::targets::{ViewKey, color_attachment, depth_attachment};
use crate::textures::{KIND_ARRAY, KIND_DEPTH_COMPARE, suits_kind};
use nl_settings::TextureFiltering;
use std::borrow::Cow;
use std::ptr::null;

const CULL_EVERYTHING: u8 = 3;

struct Attachments {
    /// Texture and whether the guest has a buffer at this place.
    colors: [(TextureId, bool); MAX_COLOR_TARGETS],
    color_count: usize,
    depth: Option<TextureId>,
    width: u32,
    height: u32,
}

impl Attachments {
    fn colors(&self) -> &[(TextureId, bool)] {
        &self.colors[..self.color_count]
    }
}

enum Geometry<'a> {
    Direct {
        streams: &'a [NlVertexStream],
        indices: &'a [u32],
    },
    Expanded {
        /// Words, location and whether it steps per instance.
        streams: Vec<(Cow<'a, [u32]>, u32, bool)>,
        indices: Vec<u32>,
    },
}

impl Geometry<'_> {
    fn indices(&self) -> &[u32] {
        match self {
            Self::Direct { indices, .. } => indices,
            Self::Expanded { indices, .. } => indices.as_slice(),
        }
    }

    fn bytes(&self) -> usize {
        let streams: usize = match self {
            Self::Direct { streams, .. } => streams
                .iter()
                .map(|s| s.element_count as usize * 16 + 16)
                .sum(),
            Self::Expanded { streams, .. } => streams.iter().map(|s| s.0.len() * 4 + 16).sum(),
        };
        streams + self.indices().len() * 4 + 16
    }

    fn attributes(&self) -> SmallList<(u32, bool), 16> {
        match self {
            Self::Direct { streams, .. } => {
                SmallList::from_exact(streams.iter().map(|s| (s.location, s.per_instance)))
            }
            Self::Expanded { streams, .. } => {
                SmallList::from_exact(streams.iter().map(|s| (s.1, s.2)))
            }
        }
    }
}

unsafe fn geometry(draw: &NlDraw) -> Geometry<'_> {
    let streams: &[NlVertexStream] = unsafe { slice(draw.streams, draw.stream_count as usize) };
    let indices = unsafe { slice(draw.indices, draw.index_count as usize) };
    if !draw.rects {
        return Geometry::Direct { streams, indices };
    }
    let words: Vec<&[u32]> = streams
        .iter()
        .map(|s| unsafe { slice(s.words, s.element_count as usize * 4) })
        .collect();
    let inputs: Vec<rects::Stream> = streams
        .iter()
        .zip(&words)
        .filter(|(s, _)| !s.per_instance)
        .map(|(s, words)| rects::Stream {
            words,
            integer: s.integer,
        })
        .collect();
    let position = inputs.iter().position(|s| !s.integer);
    let (expanded, indices) = rects::expand(&inputs, position, indices);
    let mut expanded = expanded.into_iter();
    Geometry::Expanded {
        streams: streams
            .iter()
            .zip(words)
            .map(|(s, words)| {
                let words = if s.per_instance {
                    Cow::Borrowed(words)
                } else {
                    Cow::Owned(expanded.next().unwrap_or_default())
                };
                (words, s.location, s.per_instance)
            })
            .collect(),
        indices,
    }
}

impl Renderer {
    fn attachments(&mut self, draw: &NlDraw) -> Result<Attachments, String> {
        let used = &draw.colors[..MAX_COLOR_TARGETS];
        let count = used.iter().rposition(|c| c.bound).map_or(0, |i| i + 1);
        let first = used.iter().find(|c| c.bound).copied();
        let mut colors = [(0, false); MAX_COLOR_TARGETS];
        let mut color_count = 0;
        for (slot, image) in used[..count].iter().enumerate() {
            let texture = match (image.bound, first) {
                (true, _) => self.target(image)?,
                // SDL takes no gaps, so a stand-in fills one.
                (false, Some(like)) => self.target(&NlImage {
                    address: 0,
                    slice: slot as u32,
                    mip: 0,
                    ..like
                })?,
                (false, None) => continue,
            };
            colors[color_count] = (texture, image.bound);
            color_count += 1;
        }
        let depth = if draw.depth.bound {
            Some(self.target(&draw.depth)?)
        } else {
            None
        };
        let size = (color_count != 0)
            .then_some(colors[0].0)
            .or(depth)
            .and_then(|id| self.store.get(id))
            .map_or((0, 0), |t| (t.width, t.height));
        Ok(Attachments {
            colors,
            color_count,
            depth,
            width: size.0,
            height: size.1,
        })
    }

    fn pipeline_key(
        &self,
        draw: &NlDraw,
        geometry: &Geometry,
        attachments: &Attachments,
    ) -> PipelineKey {
        let format = |id| self.store.get(id).map_or(sdl::FORMAT_INVALID, |t| t.format);
        let mut state = draw.pipeline;
        let depth = attachments.depth.map(format);
        if depth.is_none() {
            state.depth_test = false;
            state.depth_write = false;
            state.stencil_test = false;
        }
        let mut colors = [(0, false); MAX_COLOR_TARGETS];
        for (dst, &(id, used)) in colors.iter_mut().zip(attachments.colors()) {
            *dst = (format(id), used);
        }
        PipelineKey {
            vertex: draw.vertex.shader.id,
            pixel: (draw.pixel.shader.code.count != 0).then_some(draw.pixel.shader.id),
            state,
            attributes: geometry.attributes(),
            colors,
            color_count: attachments.color_count as u8,
            depth,
        }
    }

    /// Textures and samplers of one stage, in binding order.
    fn bindings(
        &mut self,
        stage: &NlStage,
        attachments: &Attachments,
    ) -> Result<SmallList<sdl::TextureSamplerBinding, 16>, String> {
        let bindings = unsafe { slice(stage.bindings, stage.binding_count as usize) };
        let mut bound = SmallList::new();
        for binding in bindings {
            let compare = binding.kind == KIND_DEPTH_COMPARE;
            let fits = |t: &crate::renderer::Texture| {
                suits_kind(t.view, binding.kind) && (!compare || t.depth)
            };
            let mut id = binding.texture;
            if !self.store.get(id).is_some_and(|t| fits(&t)) {
                id = self.cache.fallbacks[binding.kind.min(KIND_ARRAY) as usize];
            }
            let attached = attachments.depth == Some(id)
                || attachments.colors().iter().any(|&(color, _)| color == id);
            if attached {
                id = self.snapshot(id)?;
            }
            let texture = self.store.get(id).ok_or("no texture to bind")?;
            let sampler_state = override_sampler(
                binding.sampler,
                self.settings.graphics.anisotropy,
                self.settings.graphics.texture_filtering == TextureFiltering::Linear,
                compare,
            );
            let sampler = self.pipelines.sampler(self.gpu, &sampler_state, compare)?;
            bound.push(sdl::TextureSamplerBinding {
                texture: texture.raw,
                sampler,
            });
        }
        Ok(bound)
    }

    /// A draw cannot sample what it renders to, so it samples a copy.
    fn snapshot(&mut self, id: TextureId) -> Result<TextureId, String> {
        let texture = self.store.get(id).ok_or("no texture to copy")?;
        if texture.depth {
            return Ok(self.cache.fallbacks[KIND_DEPTH_COMPARE as usize]);
        }
        let key = ViewKey {
            source: id,
            format: texture.format,
            width: texture.width,
            height: texture.height,
            select: [0, 1, 2, 3],
            blocks: None,
        };
        let written = self.targets.tick();
        self.view(key, written)
    }

    fn begin_pass(&mut self, attachments: &Attachments) {
        let mut colors: [sdl::ColorTargetInfo; MAX_COLOR_TARGETS] = std::array::from_fn(|_| {
            color_attachment(std::ptr::null_mut(), 0, sdl::LOAD, sdl::Color::default())
        });
        let mut color_count = 0;
        let mut key_buf = [std::ptr::null_mut(); MAX_COLOR_TARGETS + 1];
        let mut key_len = 0;
        for &(id, _) in attachments.colors() {
            if let Some(t) = self.store.get(id) {
                colors[color_count] = color_attachment(t.raw, 0, sdl::LOAD, sdl::Color::default());
                color_count += 1;
                key_buf[key_len] = t.raw;
                key_len += 1;
            }
        }
        let depth = attachments
            .depth
            .and_then(|id| self.store.get(id))
            .map(depth_attachment);
        if let Some(d) = &depth {
            key_buf[key_len] = d.texture;
            key_len += 1;
        }
        if !self.batch.pass().is_null() && self.pass_key == key_buf[..key_len] {
            return;
        }
        self.batch.end_pass();
        let commands = self.batch.commands();
        let pass = unsafe {
            sdl::SDL_BeginGPURenderPass(
                commands,
                colors.as_ptr(),
                color_count as u32,
                depth.as_ref().map_or(null(), std::ptr::from_ref),
            )
        };
        self.batch.set_pass(pass);
        self.pass_key.clear();
        self.pass_key.extend_from_slice(&key_buf[..key_len]);
    }

    /// # Safety
    /// Every pointer in `draw` must be readable for its length.
    pub unsafe fn draw(&mut self, draw: &NlDraw) -> Result<(), String> {
        if draw.pipeline.cull == CULL_EVERYTHING || draw.instance_count == 0 {
            return Ok(());
        }
        let geometry = unsafe { geometry(draw) };
        if geometry.indices().is_empty() {
            return Ok(());
        }
        unsafe {
            let gpu = self.gpu;
            self.pipelines
                .shader(gpu, &draw.vertex.shader, sdl::STAGE_VERTEX)?;
            if draw.pixel.shader.code.count != 0 {
                self.pipelines
                    .shader(gpu, &draw.pixel.shader, sdl::STAGE_FRAGMENT)?;
            }
        }
        let attachments = self.attachments(draw)?;
        if attachments.color_count == 0 && attachments.depth.is_none() {
            return Ok(());
        }
        let key = self.pipeline_key(draw, &geometry, &attachments);
        let pipeline = self.pipelines.pipeline(self.gpu, &key)?;

        let bytes = geometry.bytes() + draw.vertex.block_bytes + draw.pixel.block_bytes + 32;
        if bytes > ARENA_BYTES {
            return Err("draw data is larger than the upload arena".to_owned());
        }
        if !self.batch.room_for(bytes) {
            self.batch.submit(false);
        }
        let vertex_textures = self.bindings(&draw.vertex, &attachments)?;
        let pixel_textures = self.bindings(&draw.pixel, &attachments)?;

        self.begin_pass(&attachments);
        self.record(draw, pipeline, &geometry, &attachments);
        self.bind_stages(draw, &vertex_textures, &pixel_textures);
        unsafe {
            sdl::SDL_DrawGPUIndexedPrimitives(
                self.batch.pass(),
                geometry.indices().len() as u32,
                draw.instance_count,
                0,
                0,
                0,
            );
        }
        for &(id, used) in attachments.colors() {
            if used {
                self.targets.mark_written(id);
            }
        }
        if let Some(depth) = attachments.depth
            && (key.state.depth_write || key.state.stencil_test)
        {
            self.targets.mark_written(depth);
        }
        Ok(())
    }

    /// The pipeline, fixed-function values and geometry of the draw.
    fn record(
        &mut self,
        draw: &NlDraw,
        pipeline: Handle,
        geometry: &Geometry,
        attachments: &Attachments,
    ) {
        let buffer = self.batch.buffer();
        let mut vertex_buffers: SmallList<sdl::BufferBinding, 16> = SmallList::new();
        match geometry {
            Geometry::Direct { streams, .. } => {
                for s in *streams {
                    if s.kept {
                        vertex_buffers.push(sdl::BufferBinding {
                            buffer: self.kept_vertices.buffer,
                            offset: s.place,
                        });
                        continue;
                    }
                    let words = unsafe { slice(s.words, s.element_count as usize * 4) };
                    vertex_buffers.push(sdl::BufferBinding {
                        buffer,
                        offset: self.batch.push(word_bytes(words)),
                    });
                }
            }
            Geometry::Expanded { streams, .. } => {
                for (words, _, _) in streams {
                    vertex_buffers.push(sdl::BufferBinding {
                        buffer,
                        offset: self.batch.push(word_bytes(words)),
                    });
                }
            }
        }
        let index_buffer = sdl::BufferBinding {
            buffer,
            offset: self.batch.push(word_bytes(geometry.indices())),
        };
        let [x, y, w, h, near, far] = draw.viewport;
        let viewport = sdl::Viewport {
            x,
            y,
            w,
            h,
            min_depth: near.clamp(0.0, 1.0),
            max_depth: far.clamp(0.0, 1.0),
        };
        let scissor = clip_scissor(draw.scissor, attachments.width, attachments.height);
        let [r, g, b, a] = draw.blend_constant;
        let pass = self.batch.pass();
        unsafe {
            sdl::SDL_BindGPUGraphicsPipeline(pass, pipeline);
            sdl::SDL_SetGPUViewport(pass, &viewport);
            sdl::SDL_SetGPUScissor(pass, &scissor);
            sdl::SDL_SetGPUBlendConstants(pass, sdl::Color { r, g, b, a });
            sdl::SDL_SetGPUStencilReference(pass, draw.stencil_reference);
            if !vertex_buffers.is_empty() {
                sdl::SDL_BindGPUVertexBuffers(
                    pass,
                    0,
                    vertex_buffers.as_ptr(),
                    vertex_buffers.len() as u32,
                );
            }
            sdl::SDL_BindGPUIndexBuffer(pass, &index_buffer, sdl::INDEX_32BIT);
        }
    }

    fn bind_stages(
        &mut self,
        draw: &NlDraw,
        vertex_textures: &[sdl::TextureSamplerBinding],
        pixel_textures: &[sdl::TextureSamplerBinding],
    ) {
        let pass = self.batch.pass();
        let commands = self.batch.commands();
        let buffer = self.batch.buffer();
        for (stage, textures, vertex) in [
            (&draw.vertex, vertex_textures, true),
            (&draw.pixel, pixel_textures, false),
        ] {
            if stage.shader.code.count == 0 {
                continue;
            }
            let mut parameters = stage.parameters;
            if stage.shader.storage_count != 0 {
                let blocks = unsafe { slice(stage.blocks, stage.block_bytes) };
                // Storage buffers bind whole, so the blocks' place in the
                // arena goes into their bases, counted in vec4s.
                let base = (self.batch.push(blocks) / 16) as i32;
                parameters.block_base = parameters.block_base.map(|b| b + base);
            }
            let count = textures.len() as u32;
            let (push, samplers, storage): (PushUniform, BindSamplers, BindStorage) = if vertex {
                (
                    sdl::SDL_PushGPUVertexUniformData,
                    sdl::SDL_BindGPUVertexSamplers,
                    sdl::SDL_BindGPUVertexStorageBuffers,
                )
            } else {
                (
                    sdl::SDL_PushGPUFragmentUniformData,
                    sdl::SDL_BindGPUFragmentSamplers,
                    sdl::SDL_BindGPUFragmentStorageBuffers,
                )
            };
            unsafe {
                push(commands, 0, stage.registers.cast(), REGISTER_BYTES);
                push(
                    commands,
                    1,
                    std::ptr::from_ref(&parameters).cast(),
                    std::mem::size_of_val(&parameters) as u32,
                );
                if count != 0 {
                    samplers(pass, 0, textures.as_ptr(), count);
                }
                if stage.shader.storage_count != 0 {
                    storage(pass, 0, &buffer, 1);
                }
            }
        }
    }
}

const REGISTER_BYTES: u32 = 4096;

type PushUniform = unsafe extern "C" fn(Handle, u32, *const std::ffi::c_void, u32);
type BindSamplers = unsafe extern "C" fn(Handle, u32, *const sdl::TextureSamplerBinding, u32);
type BindStorage = unsafe extern "C" fn(Handle, u32, *const Handle, u32);
