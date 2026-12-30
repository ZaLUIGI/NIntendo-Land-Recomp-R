//! What a frame had the GPU do, kept to be done again partway to the next
//! frame.

use crate::api::NlStageParameters;
use crate::fast_hash::FastMap;
use crate::pairing::{Placements, pair};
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

/// What tells a draw from the others of its frame.
#[derive(Clone, Copy, Default)]
pub struct DrawKeys {
    /// The same for the draws of two frames that show the same thing.
    pub whole: u64,
    /// Without the meshes and how often they are drawn, if there are textures.
    pub by_textures: Option<u64>,
    /// Without the textures, if the meshes are known.
    pub by_meshes: Option<u64>,
}

/// One draw with everything it needs already on its way to the GPU.
#[derive(Clone)]
pub struct DrawStep {
    pub keys: DrawKeys,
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
        let same = self.draws.entry(step.keys.whole).or_default();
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
    /// each step. Things that look the same may come in another order.
    pub fn partners(&self, older: &Self) -> Vec<Option<usize>> {
        let mut partners = vec![None; self.steps.len()];
        for (key, steps) in &self.draws {
            if let Some(others) = older.draws.get(key) {
                self.pair_draws(older, steps, others, &mut partners);
            }
        }
        // A thing may get other textures, or a mesh that is new to the renderer.
        for look in [
            |keys: DrawKeys| keys.by_textures,
            |keys: DrawKeys| keys.by_meshes,
        ] {
            let left = self.draws_by(look, |step, key| {
                partners[step].is_none() && !older.draws.contains_key(&key)
            });
            let gone = older.draws_by(look, |_, key| !self.draws.contains_key(&key));
            for (key, steps) in &left {
                if let Some(others) = gone.get(key) {
                    self.pair_draws(older, steps, others, &mut partners);
                }
            }
        }
        partners
    }

    fn draws_by(
        &self,
        look: fn(DrawKeys) -> Option<u64>,
        wanted: impl Fn(usize, u64) -> bool,
    ) -> FastMap<u64, Vec<usize>> {
        let mut found = FastMap::<_, Vec<_>>::default();
        for (key, steps) in &self.draws {
            for &step in steps.iter().filter(|&&step| wanted(step, *key)) {
                let keys = self.draw_at(step).map(|(draw, _)| draw.keys);
                if let Some(key) = keys.and_then(look) {
                    found.entry(key).or_default().push(step);
                }
            }
        }
        found
    }

    /// Finds the partners of `steps` among the draws `others` of `older`.
    fn pair_draws(
        &self,
        older: &Self,
        steps: &[usize],
        others: &[usize],
        partners: &mut [Option<usize>],
    ) {
        let pairs = if (steps.len(), others.len()) == (1, 1) {
            vec![Some(0)]
        } else {
            let new = steps.iter().map(|&step| self.placement(step));
            let old = others.iter().map(|&step| older.placement(step));
            let placements = Placements::new(&new.chain(old).collect::<Vec<_>>());
            pair(steps.len(), others.len(), |new, old| {
                placements.distance(new, steps.len() + old)
            })
        };
        for (&step, other) in steps.iter().zip(pairs) {
            partners[step] = other.map(|other| others[other]);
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

    fn draw(keys: DrawKeys) -> DrawStep {
        DrawStep {
            keys,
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

    fn whole(whole: u64) -> DrawKeys {
        DrawKeys {
            whole,
            ..DrawKeys::default()
        }
    }

    fn recording(keys: &[u64]) -> Recording {
        recording_of(&keys.iter().copied().map(whole).collect::<Vec<_>>())
    }

    fn recording_of(keys: &[DrawKeys]) -> Recording {
        let mut recording = Recording::default();
        for &keys in keys {
            recording.draw(draw(keys), [&[], &[]]);
        }
        recording
    }

    #[test]
    fn a_thing_with_another_texture_or_mesh_finds_itself() {
        let keys = |whole, by_textures, by_meshes| DrawKeys {
            whole,
            by_textures: Some(by_textures),
            by_meshes: Some(by_meshes),
        };
        let older = recording_of(&[keys(1, 10, 100), keys(2, 20, 200), keys(3, 30, 300)]);
        let newer = recording_of(&[keys(4, 20, 201), keys(5, 11, 100), keys(6, 31, 301)]);
        assert_eq!(newer.partners(&older), [Some(1), Some(0), None]);
    }

    #[test]
    fn a_draw_with_a_partner_is_not_given_to_another() {
        let keys = |whole| DrawKeys {
            by_textures: Some(10),
            ..self::whole(whole)
        };
        let older = recording_of(&[keys(1)]);
        let newer = recording_of(&[keys(1), keys(2)]);
        assert_eq!(newer.partners(&older), [Some(0), None]);
    }

    #[test]
    fn draws_find_their_like_in_the_older_frame() {
        let older = recording(&[7, 8, 7]);
        let newer = recording(&[8, 7, 7, 9]);
        assert_eq!(newer.partners(&older), [Some(1), Some(0), Some(2), None]);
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
        recording.draw(draw(whole(7)), [&words, &words]);
        recording.draw(draw(whole(7)), [&words, &words]);
        assert_eq!(recording.registers.len(), REGISTER_WORDS);
    }
}
