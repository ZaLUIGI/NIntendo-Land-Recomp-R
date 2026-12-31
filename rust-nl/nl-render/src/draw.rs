//! One draw: its targets, pipeline, data and bindings.

use crate::api::{NlDraw, NlImage, NlStage, NlVertexStream};
use crate::arena::{ARENA_BYTES, word_bytes};
use crate::between::draw_keys;
use crate::pipelines::{MAX_COLOR_TARGETS, PipelineKey, SmallList};
use crate::recording::{Attachments, DrawStep, REGISTER_WORDS, StageData, VertexData};
use crate::rects;
use crate::renderer::{Renderer, TextureId, slice};
use crate::sdl::{self, Handle};
use crate::state::{clip_scissor, override_sampler};
use crate::targets::{ViewKey, color_attachment, depth_attachment, pair_scale_percent};
use crate::textures::{KIND_ARRAY, KIND_DEPTH_COMPARE, suits_kind};
use nl_settings::TextureFiltering;
use std::borrow::Cow;
use std::ptr::{null, null_mut};

const CULL_EVERYTHING: u8 = 3;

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

fn scale_scissor(scissor: [u32; 4], guest: (u32, u32), scaled: (u32, u32)) -> [u32; 4] {
    if guest == scaled {
        return scissor;
    }
    let scale = |value: u32, from: u32, to: u32| {
        let from = u64::from(from.max(1));
        ((u64::from(value) * u64::from(to) + from / 2) / from).min(u64::from(u32::MAX)) as u32
    };
    [
        scale(scissor[0], guest.0, scaled.0),
        scale(scissor[1], guest.1, scaled.1),
        scale(scissor[2], guest.0, scaled.0),
        scale(scissor[3], guest.1, scaled.1),
    ]
}

impl Renderer {
    fn attachments(&mut self, draw: &NlDraw) -> Result<(Attachments, (u32, u32)), String> {
        let used = &draw.colors[..MAX_COLOR_TARGETS];
        let count = used.iter().rposition(|c| c.bound).map_or(0, |i| i + 1);
        let first = used.iter().find(|c| c.bound).copied();
        let depth_opt = draw.depth.bound.then_some(&draw.depth);
        let tv_scale = self.settings.graphics.render_scale_percent;
        let pad_scale = self.settings.graphics.gamepad_render_scale_percent;
        let frag_coord = draw.pixel.shader.code.count != 0
            && self.pipelines.pixel_uses_frag_coord(&draw.pixel.shader.id);
        let forced = first
            .and_then(|image| self.forced_scale(&image))
            .or_else(|| depth_opt.and_then(|image| self.forced_scale(image)));
        let shared = if frag_coord {
            100
        } else if let Some(pct) = forced {
            pct
        } else {
            pair_scale_percent(&used[..count], depth_opt, tv_scale, pad_scale)
        };
        let remember_pair = frag_coord || (first.is_some() && depth_opt.is_some());
        let mut colors = [(0, false); MAX_COLOR_TARGETS];
        let mut color_count = 0;
        let mut guest_size = (0, 0);
        for (slot, image) in used[..count].iter().enumerate() {
            let texture = match (image.bound, first) {
                (true, _) => self.target_scaled(image, shared, remember_pair)?,
                // SDL takes no gaps, so a stand-in fills one.
                (false, Some(like)) => self.target_scaled(
                    &NlImage {
                        address: 0,
                        slice: slot as u32,
                        mip: 0,
                        ..like
                    },
                    shared,
                    false,
                )?,
                (false, None) => continue,
            };
            if color_count == 0 {
                let source = if image.bound {
                    *image
                } else {
                    first.unwrap_or(*image)
                };
                guest_size = (source.width.max(1), source.height.max(1));
            }
            colors[color_count] = (texture, image.bound);
            color_count += 1;
        }
        let depth = if draw.depth.bound {
            Some(self.target_scaled(&draw.depth, shared, remember_pair)?)
        } else {
            None
        };
        if color_count == 0 && draw.depth.bound {
            guest_size = (draw.depth.width.max(1), draw.depth.height.max(1));
        }
        let size = (color_count != 0)
            .then_some(colors[0].0)
            .or(depth)
            .and_then(|id| self.store.get(id))
            .map_or((0, 0), |t| (t.width, t.height));
        Ok((
            Attachments {
                colors,
                color_count,
                depth,
                width: size.0,
                height: size.1,
            },
            guest_size,
        ))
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
    ) -> Result<SmallList<(TextureId, usize), 16>, String> {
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
            self.store.get(id).ok_or("no texture to bind")?;
            let sampler_state = override_sampler(
                binding.sampler,
                self.settings.graphics.anisotropy,
                self.settings.graphics.texture_filtering == TextureFiltering::Linear,
                compare,
            );
            let sampler = self.pipelines.sampler(self.gpu, &sampler_state, compare)?;
            bound.push((id, sampler as usize));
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
        self.pushed.iter_mut().for_each(Vec::clear);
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
        let (attachments, guest_size) = self.attachments(draw)?;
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

        let vertices = self.push_vertices(&geometry);
        let indices = sdl::BufferBinding {
            buffer: self.batch.buffer(),
            offset: self.batch.push(word_bytes(geometry.indices())),
        };
        let streams = unsafe { slice(draw.streams, draw.stream_count as usize) };
        let [x, y, w, h, near, far] = draw.viewport;
        let scaled = (attachments.width, attachments.height);
        let (x, y, w, h) = if scaled == guest_size {
            (x, y, w, h)
        } else {
            let sx = scaled.0 as f32 / guest_size.0.max(1) as f32;
            let sy = scaled.1 as f32 / guest_size.1.max(1) as f32;
            (x * sx, y * sy, w * sx, h * sy)
        };
        let scissor = scale_scissor(draw.scissor, guest_size, scaled);
        let [r, g, b, a] = draw.blend_constant;
        let step = DrawStep {
            keys: draw_keys(draw, streams, [&vertex_textures, &pixel_textures]),
            pipeline,
            viewport: sdl::Viewport {
                x,
                y,
                w,
                h,
                min_depth: near.clamp(0.0, 1.0),
                max_depth: far.clamp(0.0, 1.0),
            },
            scissor: clip_scissor(scissor, attachments.width, attachments.height),
            blend_constant: sdl::Color { r, g, b, a },
            stencil_reference: draw.stencil_reference,
            vertices,
            indices,
            index_count: geometry.indices().len() as u32,
            instance_count: draw.instance_count,
            stages: [
                self.push_stage(&draw.vertex, vertex_textures),
                self.push_stage(&draw.pixel, pixel_textures),
            ],
            attachments,
        };
        let registers = [&draw.vertex, &draw.pixel]
            .map(|stage| unsafe { slice(stage.registers, REGISTER_WORDS) });
        self.issue(&step, registers);
        let attachments = step.attachments.clone();
        if let Some(recording) = self.recorder() {
            recording.draw(step, registers);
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

    fn push_vertices(&mut self, geometry: &Geometry) -> SmallList<VertexData, 16> {
        let buffer = self.batch.buffer();
        let mut vertices = SmallList::new();
        match geometry {
            Geometry::Direct { streams, .. } => {
                for s in *streams {
                    if s.kept {
                        vertices.push(VertexData {
                            binding: sdl::BufferBinding {
                                buffer: self.kept_vertices.buffer,
                                offset: s.place,
                            },
                            float_bytes: 0,
                        });
                        continue;
                    }
                    let words = unsafe { slice(s.words, s.element_count as usize * 4) };
                    vertices.push(self.push_floats(buffer, words, !s.integer));
                }
            }
            Geometry::Expanded { streams, .. } => {
                for (words, _, _) in streams {
                    vertices.push(self.push_floats(buffer, words, false));
                }
            }
        }
        vertices
    }

    fn push_floats(&mut self, buffer: Handle, words: &[u32], floats: bool) -> VertexData {
        let bytes = word_bytes(words);
        VertexData {
            binding: sdl::BufferBinding {
                buffer,
                offset: self.batch.push(bytes),
            },
            float_bytes: if floats { bytes.len() as u32 } else { 0 },
        }
    }

    fn push_stage(
        &mut self,
        stage: &NlStage,
        textures: SmallList<(TextureId, usize), 16>,
    ) -> Option<StageData> {
        if stage.shader.code.count == 0 {
            return None;
        }
        let mut parameters = stage.parameters;
        let blocks = (stage.shader.storage_count != 0).then(|| {
            let blocks = unsafe { slice(stage.blocks, stage.block_bytes) };
            let offset = self.batch.push(blocks);
            // Storage buffers bind whole, so the blocks' place in the
            // arena goes into their bases, counted in vec4s.
            let base = (offset / 16) as i32;
            parameters.block_base = parameters.block_base.map(|b| b + base);
            (offset, blocks.len() as u32)
        });
        Some(StageData {
            parameters,
            buffer: self.batch.buffer(),
            blocks,
            textures,
        })
    }

    /// Has the GPU do a draw whose data is in its buffers.
    pub(crate) fn issue(&mut self, step: &DrawStep, registers: [&[u32]; 2]) {
        self.begin_pass(&step.attachments);
        let vertex_buffers: SmallList<sdl::BufferBinding, 16> =
            SmallList::from_exact(step.vertices.iter().map(|data| data.binding));
        let pass = self.batch.pass();
        unsafe {
            sdl::SDL_BindGPUGraphicsPipeline(pass, step.pipeline);
            sdl::SDL_SetGPUViewport(pass, &step.viewport);
            sdl::SDL_SetGPUScissor(pass, &step.scissor);
            sdl::SDL_SetGPUBlendConstants(pass, step.blend_constant);
            sdl::SDL_SetGPUStencilReference(pass, step.stencil_reference);
            if !vertex_buffers.is_empty() {
                sdl::SDL_BindGPUVertexBuffers(
                    pass,
                    0,
                    vertex_buffers.as_ptr(),
                    vertex_buffers.len() as u32,
                );
            }
            sdl::SDL_BindGPUIndexBuffer(pass, &step.indices, sdl::INDEX_32BIT);
        }
        for (slot, stage) in step.stages.iter().enumerate() {
            if let Some(stage) = stage {
                self.bind_stage(stage, slot, registers[slot]);
            }
        }
        unsafe {
            sdl::SDL_DrawGPUIndexedPrimitives(pass, step.index_count, step.instance_count, 0, 0, 0);
        }
    }

    fn bind_stage(&mut self, stage: &StageData, slot: usize, registers: &[u32]) {
        let pass = self.batch.pass();
        let commands = self.batch.commands();
        let textures: SmallList<sdl::TextureSamplerBinding, 16> =
            SmallList::from_exact(stage.textures.iter().map(|&(id, sampler)| {
                sdl::TextureSamplerBinding {
                    texture: self.store.get(id).map_or(null_mut(), |t| t.raw),
                    sampler: sampler as Handle,
                }
            }));
        let count = textures.len() as u32;
        let (push, samplers, storage): (PushUniform, BindSamplers, BindStorage) = if slot == 0 {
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
            if self.pushed[slot] != registers {
                self.pushed[slot].clear();
                self.pushed[slot].extend_from_slice(registers);
                push(
                    commands,
                    0,
                    registers.as_ptr().cast(),
                    size_of_val(registers) as u32,
                );
            }
            push(
                commands,
                1,
                std::ptr::from_ref(&stage.parameters).cast(),
                size_of_val(&stage.parameters) as u32,
            );
            if count != 0 {
                samplers(pass, 0, textures.as_ptr(), count);
            }
            if stage.blocks.is_some() {
                storage(pass, 0, &stage.buffer, 1);
            }
        }
    }
}

type PushUniform = unsafe extern "C" fn(Handle, u32, *const std::ffi::c_void, u32);
type BindSamplers = unsafe extern "C" fn(Handle, u32, *const sdl::TextureSamplerBinding, u32);
type BindStorage = unsafe extern "C" fn(Handle, u32, *const Handle, u32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_scissor_keeps_100_exact_and_scales_cleanly() {
        assert_eq!(
            scale_scissor([10, 20, 1270, 700], (1280, 720), (1280, 720)),
            [10, 20, 1270, 700]
        );
        assert_eq!(
            scale_scissor([10, 20, 1270, 700], (1280, 720), (2560, 1440)),
            [20, 40, 2540, 1400]
        );
        let clipped = clip_scissor(
            scale_scissor([10, 700, 16384, 16384], (1280, 720), (2560, 1440)),
            2560,
            1440,
        );
        assert_eq!(
            (clipped.x, clipped.y, clipped.w, clipped.h),
            (20, 1400, 2540, 40)
        );
    }
}
