//! Puts a draw together and gives it to the renderer.

use crate::drawn::DrawnMemory;
use crate::fixed::{self, DEPTH_ADJUSTMENT, Fixed};
use crate::primitives::{self, Indices};
use crate::stages::{self, Stage};
use crate::state::{NlDrawState, StageShader, arguments};
use crate::streams::{self, Stream, Streams};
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

#[derive(Default)]
struct TextureScratch {
    image: Vec<u8>,
    mips: Vec<u8>,
}

#[derive(Default)]
pub struct Drawer {
    /// By address, with the frame they were read in; read again once a frame.
    fetch_shaders: FastMap<u32, (u64, Rc<[NlVertexInput]>)>,
    tex_scratch: TextureScratch,
    drawn: DrawnMemory,
    indices: Indices,
    index_scratch: Vec<u32>,
    streams: Streams,
    stream_descs: Vec<NlVertexStream>,
    vertex_stage: Stage,
    pixel_stage: Stage,
    vertex_bindings: Vec<NlBinding>,
    pixel_bindings: Vec<NlBinding>,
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
        let restart = unsafe { arguments(state.restart_index) }.map(|[index]| index);
        primitives::build_into(
            memory,
            state,
            restart,
            &mut self.indices,
            &mut self.index_scratch,
        )?;
        if self.indices.list.is_empty() || state.instances == 0 {
            return Ok(false);
        }
        let inputs = self.fetch_shader(frame, memory, state.fetch_shader)?;
        let vertices = (self.indices.first, self.indices.vertex_count);
        let outputs = pixel.map_or(&[][..], |shader| &shader.interface.outputs);
        let fixed = unsafe { fixed::read(memory, state, self.indices.topology, outputs) }?;
        for image in fixed.colors.iter().chain([&fixed.depth]) {
            if image.bound {
                self.drawn.note(frame, memory, image);
            }
        }
        let slots = &vertex.interface.slots;
        // The renderer needs the words of rectangles to find their last corner.
        let keeper = (!self.indices.rects).then_some(&mut *renderer);
        let streams = self
            .streams
            .read(memory, state, slots, &inputs, vertices, keeper)?;
        unsafe {
            stages::read_into(memory, &state.vertex, vertex, &mut self.vertex_stage)?;
            if let Some(shader) = pixel {
                stages::read_into(memory, &state.pixel, shader, &mut self.pixel_stage)?;
            }
        }

        fill_bindings(
            &mut self.tex_scratch,
            &mut self.drawn,
            &self.vertex_stage,
            &mut self.vertex_bindings,
            renderer,
            memory,
            note,
        );
        if pixel.is_some() {
            fill_bindings(
                &mut self.tex_scratch,
                &mut self.drawn,
                &self.pixel_stage,
                &mut self.pixel_bindings,
                renderer,
                memory,
                note,
            );
        } else {
            self.pixel_bindings.clear();
        }
        self.stream_descs.clear();
        self.stream_descs.extend(streams.iter().map(stream));
        let Fixed { alpha_test, .. } = fixed;
        let draw = NlDraw {
            vertex: stage(
                Some(&self.vertex_stage),
                state.vertex.registers,
                &self.vertex_bindings,
                DEPTH_ADJUSTMENT,
            ),
            pixel: stage(
                pixel.is_some().then_some(&self.pixel_stage),
                state.pixel.registers,
                &self.pixel_bindings,
                alpha_test,
            ),
            pipeline: fixed.pipeline,
            streams: self.stream_descs.as_ptr(),
            stream_count: self.stream_descs.len() as u32,
            indices: self.indices.list.as_ptr(),
            index_count: self.indices.list.len() as u32,
            rects: self.indices.rects,
            instance_count: state.instances,
            viewport: fixed.viewport,
            scissor: fixed.scissor,
            blend_constant: fixed.blend_constant,
            stencil_reference: fixed.stencil_reference,
            colors: fixed.colors,
            depth: fixed.depth,
        };
        unsafe { renderer.draw(&draw) }.map(|()| true)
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

    /// Remembers a place the game fills on the GPU without a draw.
    pub fn note_drawn(&mut self, frame: u64, memory: &dyn Memory, image: &NlImage) {
        self.drawn.note(frame, memory, image);
    }

    /// The renderer's texture for a view; zero when there is none to be had.
    pub fn texture(
        &mut self,
        renderer: &mut Renderer,
        memory: &dyn Memory,
        view: &View,
        note: Note,
    ) -> u64 {
        let (scratch, drawn) = (&mut self.tex_scratch, &mut self.drawn);
        texture_with(scratch, drawn, renderer, memory, view, note)
    }
}

fn fill_bindings(
    scratch: &mut TextureScratch,
    drawn: &mut DrawnMemory,
    stage: &Stage,
    out: &mut Vec<NlBinding>,
    renderer: &mut Renderer,
    memory: &dyn Memory,
    note: Note,
) {
    out.clear();
    out.reserve(stage.units.len());
    for unit in &stage.units {
        out.push(NlBinding {
            texture: match &unit.view {
                Some(view) => texture_with(scratch, drawn, renderer, memory, view, note),
                None => 0,
            },
            kind: unit.kind.into(),
            sampler: unit.sampler,
        });
    }
}

fn texture_with(
    scratch: &mut TextureScratch,
    drawn: &mut DrawnMemory,
    renderer: &mut Renderer,
    memory: &dyn Memory,
    view: &View,
    note: Note,
) -> u64 {
    if view.surface.image_address == 0 {
        return 0;
    }
    let address = view.surface.image_address;
    if drawn.is_replaced(renderer.frame, memory, address) {
        renderer.forget_targets(address);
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
            if !scratch.read_picture(memory, view) {
                note("texture: data is not readable");
                return 0;
            }
            answer = renderer.check_texture(&view.key, &scratch.image, &scratch.mips);
        }
    }
    if answer.state != NlTextureState::NeedData {
        return answer.handle;
    }
    let (img, mips) = direct.unwrap_or((&scratch.image, &scratch.mips));
    let (texture, decoded) = renderer.decode_texture(&view.key, &view.surface, img, mips);
    if let Err(why) = decoded {
        note(&format!("texture: {why}"));
    }
    texture
}

impl TextureScratch {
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

fn stream(stream: &Stream) -> NlVertexStream {
    NlVertexStream {
        words: stream.words.as_ptr(),
        element_count: stream.words.len() as u32 / 4,
        location: stream.location,
        per_instance: stream.per_instance,
        integer: stream.integer,
        kept: stream.place.is_some(),
        place: stream.place.unwrap_or(0),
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
