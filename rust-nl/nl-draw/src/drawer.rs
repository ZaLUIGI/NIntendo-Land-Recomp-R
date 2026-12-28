//! Puts a draw together and gives it to the renderer.

use crate::fixed::{self, DEPTH_ADJUSTMENT, Fixed};
use crate::primitives::{self, Indices};
use crate::stages::{self, Stage};
use crate::state::{NlDrawState, StageShader, arguments};
use crate::streams::{self, Stream};
use crate::textures::View;
use nl_guest::Memory;
use nl_render::api::{
    NlBinding, NlDraw, NlImage, NlShader, NlSpirv, NlStage, NlStageParameters, NlTextureState,
    NlVertexStream,
};
use nl_render::{FastMap, Renderer};
use nl_shader::NlVertexInput;
use std::ptr::null;
use std::rc::Rc;

/// Tells the host about something that was left out of the picture.
pub type Note<'a> = &'a mut dyn FnMut(&str);

/// What a draw needs, read from the game's memory.
struct Parts {
    indices: Indices,
    fixed: Fixed,
    streams: Vec<Stream>,
    vertex: Stage,
    pixel: Option<Stage>,
}

#[derive(Default)]
pub struct Drawer {
    /// By address, with the frame they were read in; read again once a frame.
    fetch_shaders: FastMap<u32, (u64, Rc<[NlVertexInput]>)>,
    image: Vec<u8>,
    mips: Vec<u8>,
}

impl Drawer {
    /// False when there was nothing to draw.
    ///
    /// # Safety
    /// The pointers in `state` must be as its fields say.
    pub unsafe fn draw(
        &mut self,
        renderer: &mut Renderer,
        memory: &dyn Memory,
        state: &NlDrawState,
        (vertex, pixel): (&StageShader, Option<&StageShader>),
        note: Note,
    ) -> Result<bool, String> {
        let frame = renderer.frame;
        let Some(parts) = (unsafe { self.read(frame, memory, state, (vertex, pixel)) })? else {
            return Ok(false);
        };
        let mut bind = |stage: &Stage| -> Vec<NlBinding> {
            let units = stage.units.iter();
            units
                .map(|unit| NlBinding {
                    texture: match &unit.view {
                        Some(view) => self.texture(renderer, memory, view, note),
                        None => 0,
                    },
                    kind: unit.kind.into(),
                    sampler: unit.sampler,
                })
                .collect()
        };
        let vertex_bindings = bind(&parts.vertex);
        let pixel_bindings = parts.pixel.as_ref().map(&mut bind).unwrap_or_default();
        let streams: Vec<_> = parts.streams.iter().map(stream).collect();
        let Fixed { alpha_test, .. } = parts.fixed;
        let draw = NlDraw {
            vertex: stage(
                Some(&parts.vertex),
                state.vertex.registers,
                &vertex_bindings,
                DEPTH_ADJUSTMENT,
            ),
            pixel: stage(
                parts.pixel.as_ref(),
                state.pixel.registers,
                &pixel_bindings,
                alpha_test,
            ),
            pipeline: parts.fixed.pipeline,
            streams: streams.as_ptr(),
            stream_count: streams.len() as u32,
            indices: parts.indices.list.as_ptr(),
            index_count: parts.indices.list.len() as u32,
            rects: parts.indices.rects,
            instance_count: state.instances,
            viewport: parts.fixed.viewport,
            scissor: parts.fixed.scissor,
            blend_constant: parts.fixed.blend_constant,
            stencil_reference: parts.fixed.stencil_reference,
            colors: parts.fixed.colors,
            depth: parts.fixed.depth,
        };
        unsafe { renderer.draw(&draw) }.map(|()| true)
    }

    unsafe fn read(
        &mut self,
        frame: u64,
        memory: &dyn Memory,
        state: &NlDrawState,
        (vertex, pixel): (&StageShader, Option<&StageShader>),
    ) -> Result<Option<Parts>, String> {
        let restart = unsafe { arguments(state.restart_index) }.map(|[index]| index);
        let indices = primitives::build(memory, state, restart)?;
        if indices.list.is_empty() || state.instances == 0 {
            return Ok(None);
        }
        let inputs = self.fetch_shader(frame, memory, state.fetch_shader)?;
        let vertices = (indices.first, indices.vertex_count);
        unsafe {
            let mut fixed = fixed::read(memory, state, indices.topology)?;
            let outputs = pixel.map_or(&[][..], |shader| &shader.interface.outputs);
            keep_written(&mut fixed.colors, outputs);
            let slots = &vertex.interface.slots;
            Ok(Some(Parts {
                streams: streams::read(memory, state, slots, &inputs, vertices)?,
                vertex: stages::read(memory, &state.vertex, vertex)?,
                pixel: pixel
                    .map(|shader| stages::read(memory, &state.pixel, shader))
                    .transpose()?,
                indices,
                fixed,
            }))
        }
    }

    fn fetch_shader(
        &mut self,
        frame: u64,
        memory: &dyn Memory,
        address: u32,
    ) -> Result<Rc<[NlVertexInput]>, String> {
        if let Some((read, inputs)) = self.fetch_shaders.get(&address)
            && *read == frame
        {
            return Ok(inputs.clone());
        }
        let inputs: Rc<[_]> = streams::read_fetch_shader(memory, address)?.into();
        self.fetch_shaders.insert(address, (frame, inputs.clone()));
        Ok(inputs)
    }

    /// The renderer's texture for a view; zero when there is none to be had.
    pub fn texture(
        &mut self,
        renderer: &mut Renderer,
        memory: &dyn Memory,
        view: &View,
        note: Note,
    ) -> u64 {
        if view.surface.image_address == 0 {
            return 0;
        }
        let mut answer = renderer.find_texture(&view.key);
        let mut direct: Option<(&[u8], &[u8])> = None;
        if answer.state == NlTextureState::NeedBytes {
            let surface = &view.surface;
            let mip_size = if surface.mip_address == 0 {
                0
            } else {
                surface.mip_size as usize
            };
            let img_len = surface.image_size as usize;
            let img_slice = memory.slice(surface.image_address, img_len);
            let mip_slice = if mip_size == 0 {
                Some(&[][..])
            } else {
                memory.slice(surface.mip_start(), mip_size)
            };
            if let (Some(img), Some(mips)) = (img_slice, mip_slice) {
                answer = renderer.check_texture(&view.key, img, mips);
                direct = Some((img, mips));
            } else {
                if !self.read_picture(memory, view) {
                    note("texture: data is not readable");
                    return 0;
                }
                answer = renderer.check_texture(&view.key, &self.image, &self.mips);
            }
        }
        if answer.state != NlTextureState::NeedData {
            return answer.handle;
        }
        let (img, mips) = direct.unwrap_or((&self.image, &self.mips));
        let (texture, decoded) = renderer.decode_texture(&view.key, &view.surface, img, mips);
        if let Err(why) = decoded {
            note(&format!("texture: {why}"));
        }
        texture
    }

    fn read_picture(&mut self, memory: &dyn Memory, view: &View) -> bool {
        let surface = &view.surface;
        let mip_size = if surface.mip_address == 0 {
            0
        } else {
            surface.mip_size
        };
        self.image.resize(surface.image_size as usize, 0);
        self.mips.resize(mip_size as usize, 0);
        let read =
            |address, bytes: &mut Vec<u8>| bytes.is_empty() || memory.read(address, bytes).is_ok();
        read(surface.image_address, &mut self.image) && read(surface.mip_start(), &mut self.mips)
    }
}

/// Only the buffers the pixel shader writes are attached.
fn keep_written(colors: &mut [NlImage], outputs: &[u32]) {
    for (index, image) in colors.iter_mut().enumerate() {
        if !outputs.contains(&(index as u32)) {
            *image = NlImage::default();
        }
    }
}

fn stream(stream: &Stream) -> NlVertexStream {
    NlVertexStream {
        words: stream.words.as_ptr(),
        element_count: stream.words.len() as u32 / 4,
        location: stream.location,
        per_instance: stream.per_instance,
        integer: stream.integer,
    }
}

const NO_SHADER: NlShader = NlShader {
    code: NlSpirv {
        words: null(),
        count: 0,
    },
    id: [0; 16],
    sampler_count: 0,
    storage_count: 0,
};

fn stage(
    stage: Option<&Stage>,
    registers: *const u32,
    bindings: &[NlBinding],
    values: [f32; 4],
) -> NlStage {
    let blocks = stage.map_or(&[][..], |stage| &stage.blocks);
    NlStage {
        shader: stage.map_or(NO_SHADER, |stage| stage.shader),
        registers,
        parameters: NlStageParameters {
            block_base: stage.map_or(Default::default(), |stage| stage.block_base),
            values,
        },
        blocks: blocks.as_ptr(),
        block_bytes: blocks.len(),
        bindings: bindings.as_ptr(),
        binding_count: bindings.len() as u32,
    }
}
