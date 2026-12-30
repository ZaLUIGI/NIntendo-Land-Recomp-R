//! What a frame had the GPU do, kept to be done again partway to the next
//! frame.

use crate::api::NlStageParameters;
use crate::blend::distance;
use crate::fast_hash::FastMap;
use crate::pipelines::{MAX_COLOR_TARGETS, SmallList};
use crate::renderer::TextureId;
use crate::sdl::{self, Handle};
use crate::state::Blocks;

pub const REGISTER_WORDS: usize = 1024;

#[derive(Clone)]
pub struct Attachments {
    /// Texture and whether the guest has a buffer at this place.
    pub colors: [(TextureId, bool); MAX_COLOR_TARGETS],
    pub color_count: usize,
    pub depth: Option<TextureId>,
    pub width: u32,
    pub height: u32,
}

impl Attachments {
    pub fn colors(&self) -> &[(TextureId, bool)] {
        &self.colors[..self.color_count]
    }
}

#[derive(Clone, Copy, Default)]
pub struct VertexData {
    pub binding: sdl::BufferBinding,
    /// Of floats in the arena; zero for anything else.
    pub float_bytes: u32,
}

impl VertexData {
    /// Offset and length of the floats.
    pub fn place(&self) -> (u32, u32) {
        (self.binding.offset, self.float_bytes)
    }
}

#[derive(Clone)]
pub struct StageData {
    /// The block bases count from the start of `buffer`.
    pub parameters: NlStageParameters,
    pub buffer: Handle,
    pub blocks: Option<(u32, u32)>,
    /// Textures with their samplers.
    pub(crate) textures: SmallList<(TextureId, usize), 16>,
}

/// One draw with everything it needs already on its way to the GPU.
#[derive(Clone)]
pub struct DrawStep {
    /// The same for the draws of two frames that show the same thing.
    pub key: u64,
    pub attachments: Attachments,
    pub pipeline: Handle,
    pub viewport: sdl::Viewport,
    pub scissor: sdl::Rect,
    pub blend_constant: sdl::Color,
    pub stencil_reference: u8,
    pub(crate) vertices: SmallList<VertexData, 16>,
    pub indices: sdl::BufferBinding,
    pub index_count: u32,
    pub instance_count: u32,
    /// The vertex and the pixel stage.
    pub stages: [Option<StageData>; 2],
}

pub enum Step {
    /// With the places of each stage's registers in the recording.
    Draw(Box<DrawStep>, [usize; 2]),
    ClearColor(TextureId, sdl::Color),
    ClearDepth {
        texture: TextureId,
        depth: f32,
        stencil: u8,
        clears: (bool, bool),
    },
    Convert {
        source: TextureId,
        destination: TextureId,
        select: [u8; 4],
        blocks: Option<Blocks>,
    },
}

impl Step {
    pub fn for_each_texture(&mut self, mut change: impl FnMut(&mut TextureId)) {
        match self {
            Self::Draw(draw, _) => {
                let attachments = &mut draw.attachments;
                let colors = &mut attachments.colors[..attachments.color_count];
                colors.iter_mut().for_each(|(id, _)| change(id));
                attachments.depth.iter_mut().for_each(&mut change);
                for stage in draw.stages.iter_mut().flatten() {
                    let textures = stage.textures.as_mut_slice();
                    textures.iter_mut().for_each(|(id, _)| change(id));
                }
            }
            Self::ClearColor(texture, _) | Self::ClearDepth { texture, .. } => change(texture),
            Self::Convert {
                source,
                destination,
                ..
            } => {
                change(source);
                change(destination);
            }
        }
    }
}

#[derive(Default)]
pub struct Recording {
    pub steps: Vec<Step>,
    pub registers: Vec<u32>,
    /// Where the last draw's are, one for each stage.
    last_registers: [usize; 2],
    /// The arena of the frame, that the draws' offsets lead into.
    pub bytes: Vec<u8>,
    /// Textures the frame wrote to, and whether it went on from what was there.
    pub written: FastMap<TextureId, bool>,
    /// Textures the game is done with, which the steps may still need.
    pub released: Vec<TextureId>,
    /// The steps of the draws with a key, in order.
    draws: FastMap<u64, Vec<usize>>,
}

impl Recording {
    pub fn clear(&mut self) {
        self.steps.clear();
        self.registers.clear();
        self.last_registers = [0; 2];
        self.bytes.clear();
        self.written.clear();
        self.released.clear();
        self.draws.clear();
    }

    pub fn draw(&mut self, step: DrawStep, registers: [&[u32]; 2]) {
        for &(texture, _) in step.attachments.colors() {
            self.written.entry(texture).or_insert(true);
        }
        if let Some(depth) = step.attachments.depth {
            self.written.entry(depth).or_insert(true);
        }
        let same = self.draws.entry(step.key).or_default();
        same.push(self.steps.len());
        for (slot, words) in registers.into_iter().enumerate() {
            self.keep_registers(slot, words);
        }
        self.steps
            .push(Step::Draw(Box::new(step), self.last_registers));
    }

    /// Most draws have the registers of the one ahead of them.
    fn keep_registers(&mut self, slot: usize, words: &[u32]) {
        if self.registers_at(self.last_registers[slot]) != words {
            self.last_registers[slot] = self.registers.len();
            self.registers.extend_from_slice(words);
        }
    }

    pub fn clear_color(&mut self, texture: TextureId, color: sdl::Color) {
        self.written.entry(texture).or_insert(false);
        self.steps.push(Step::ClearColor(texture, color));
    }

    pub fn clear_depth(
        &mut self,
        texture: TextureId,
        depth: f32,
        stencil: u8,
        clears: (bool, bool),
    ) {
        self.written.entry(texture).or_insert(!clears.0);
        self.steps.push(Step::ClearDepth {
            texture,
            depth,
            stencil,
            clears,
        });
    }

    pub fn convert(
        &mut self,
        source: TextureId,
        destination: TextureId,
        select: [u8; 4],
        blocks: Option<Blocks>,
    ) {
        self.written.entry(destination).or_insert(false);
        self.steps.push(Step::Convert {
            source,
            destination,
            select,
            blocks,
        });
    }

    /// The draws of `older` that show what this frame's draws show, one for
    /// each step. With one more or fewer of the same kind there is no telling
    /// which is which.
    pub fn partners(&self, older: &Self) -> Vec<Option<usize>> {
        let mut partners = vec![None; self.steps.len()];
        for (key, steps) in &self.draws {
            let Some(others) = older.draws.get(key) else {
                continue;
            };
            if others.len() == steps.len() {
                self.pair_nearest(steps, older, others.clone(), &mut partners);
            }
        }
        partners
    }

    /// Things that look the same may come in another order in each frame, so
    /// the partner is the one that is the nearest.
    fn pair_nearest(
        &self,
        steps: &[usize],
        older: &Self,
        mut others: Vec<usize>,
        partners: &mut [Option<usize>],
    ) {
        for (at, &step) in steps.iter().enumerate() {
            let mut least = f32::INFINITY;
            // The one at the same place in the order wins a tie.
            for other in at..others.len() {
                let apart = match others.len() {
                    1 => 0.0,
                    _ => distance(older.placement(others[other]), self.placement(step)),
                };
                if apart < least {
                    least = apart;
                    others.swap(at, other);
                }
                if least == 0.0 {
                    break;
                }
            }
            partners[step] = Some(others[at]);
        }
    }

    /// The data that places a draw in the scene.
    fn placement(&self, index: usize) -> &[u8] {
        let vertex_stage = self
            .draw_at(index)
            .and_then(|(draw, _)| draw.stages[0].as_ref());
        vertex_stage
            .and_then(|stage| stage.blocks)
            .map_or(&[], |place| self.part(place))
    }

    pub fn draw_at(&self, index: usize) -> Option<(&DrawStep, [usize; 2])> {
        match self.steps.get(index)? {
            Step::Draw(draw, registers) => Some((draw, *registers)),
            _ => None,
        }
    }

    pub fn part(&self, (offset, length): (u32, u32)) -> &[u8] {
        let start = offset as usize;
        self.bytes
            .get(start..start + length as usize)
            .unwrap_or(&[])
    }

    pub fn registers_at(&self, place: usize) -> &[u32] {
        self.registers
            .get(place..place + REGISTER_WORDS)
            .unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    fn draw(key: u64) -> DrawStep {
        DrawStep {
            key,
            attachments: Attachments {
                colors: [(1, true); MAX_COLOR_TARGETS],
                color_count: 1,
                depth: None,
                width: 1,
                height: 1,
            },
            pipeline: null_mut(),
            viewport: sdl::Viewport {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                min_depth: 0.0,
                max_depth: 1.0,
            },
            scissor: sdl::Rect {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            blend_constant: sdl::Color::default(),
            stencil_reference: 0,
            vertices: SmallList::new(),
            indices: sdl::BufferBinding::default(),
            index_count: 3,
            instance_count: 1,
            stages: [None, None],
        }
    }

    fn recording(keys: &[u64]) -> Recording {
        let mut recording = Recording::default();
        for &key in keys {
            recording.draw(draw(key), [&[], &[]]);
        }
        recording
    }

    #[test]
    fn draws_find_their_like_in_the_older_frame() {
        let older = recording(&[7, 8, 7]);
        let newer = recording(&[8, 7, 7, 9]);
        assert_eq!(newer.partners(&older), [Some(1), Some(0), Some(2), None]);
    }

    /// A frame with the same thing at several places.
    fn placed(places: &[f32]) -> Recording {
        let mut recording = Recording::default();
        for place in places {
            let start = recording.bytes.len() as u32;
            recording.bytes.extend(place.to_le_bytes());
            let mut step = draw(7);
            step.stages[0] = Some(StageData {
                parameters: NlStageParameters {
                    block_base: [0; 16],
                    values: [0.0; 4],
                },
                buffer: null_mut(),
                blocks: Some((start, 4)),
                textures: SmallList::new(),
            });
            recording.draw(step, [&[], &[]]);
        }
        recording
    }

    #[test]
    fn things_that_look_the_same_pair_with_the_nearest() {
        let older = placed(&[100.0, -50.0, 3.0]);
        let newer = placed(&[4.0, 101.0, -51.0]);
        assert_eq!(newer.partners(&older), [Some(2), Some(0), Some(1)]);
    }

    #[test]
    fn draws_of_another_number_have_no_partners() {
        let older = recording(&[7, 7, 8]);
        let newer = recording(&[7, 7, 7, 8]);
        assert_eq!(newer.partners(&older), [None, None, None, Some(2)]);
    }

    #[test]
    fn a_target_that_is_drawn_to_before_a_clear_goes_on() {
        let mut recording = recording(&[7]);
        recording.clear_color(1, sdl::Color::default());
        recording.clear_color(2, sdl::Color::default());
        assert!(recording.written[&1]);
        assert!(!recording.written[&2]);
    }

    #[test]
    fn registers_are_kept_once_while_they_stay_the_same() {
        let words = vec![5; REGISTER_WORDS];
        let mut recording = Recording::default();
        recording.draw(draw(7), [&words, &words]);
        recording.draw(draw(7), [&words, &words]);
        assert_eq!(recording.registers.len(), REGISTER_WORDS);
    }
}
