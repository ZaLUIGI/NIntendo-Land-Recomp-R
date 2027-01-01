//! Pictures between two of the game's frames. The newer frame is drawn again
//! into textures of its own, with everything that moved partway there.

use std::time::{Duration, Instant};

use crate::api::{NlDraw, NlImage, NlVertexStream};
use crate::arena::{Batch, FRAMES_IN_FLIGHT, word_bytes};
use crate::blend::{blend, picks_another};
use crate::convert::FIRST;
use crate::fast_hash::FastMap;
use crate::gpu::{Gpu, TextureShape, View};
use crate::pace::{Extras, Pace};
use crate::pipelines::SmallList;
use crate::recording::{DrawKeys, DrawStep, Recording, Step, VertexData};
use crate::renderer::{Renderer, TextureId};
use crate::sdl;

/// How long the console's screen shows a picture.
pub const REFRESH: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Room for what moved in one picture.
const MOVED_BYTES: usize = 8 << 20;
const IDENTITY: [u8; 4] = [0, 1, 2, 3];
/// With fewer of its draws found in the older frame, the scene is another.
const LEAST_PARTNERS: usize = 2;
/// How much of the way to the game's own timing each frame goes.
const TIMING_WEIGHT: f64 = 0.1;
/// What a picture between frames may take without holding up the game.
const UNNOTICED: Duration = Duration::from_millis(5);
/// How long the game has the display to itself after a picture that took
/// longer, in times of what was too much.
const REST: u32 = 4;
/// Pictures that take longer push out the game's own frames.
const TOO_SLOW: Duration = Duration::from_millis(8);
/// So many in a row are no accident.
const SLOW_IN_A_ROW: u32 = 5;
const UNTIL_NEXT_TRY: Duration = Duration::from_secs(1);

pub struct Between {
    /// The frame that is being drawn.
    pub now: Recording,
    newer: Recording,
    older: Recording,
    partners: Vec<Option<usize>>,
    /// One for each step of the newer frame.
    moves: Vec<Moves>,
    /// Where the pictures are drawn in place of the game's textures, with the
    /// frame each was last written in.
    stand_ins: FastMap<TextureId, (TextureId, u64)>,
    batch: Batch,
    playable: bool,
    /// The newer frame went to the GPU in one part.
    whole: bool,
    /// Places in the buffer of kept vertices are good for one generation.
    generation: u64,
    started: Option<Instant>,
    length: Duration,
    next_picture: Instant,
    interval: Duration,
    slow_pictures: u32,
    /// No pictures between frames until then.
    paused_until: Option<Instant>,
    pace: Pace,
    extra_limit: u32,
    extras_shown: u32,
    last_finish_cost: Duration,
    /// The newer frame itself has been shown.
    finished: bool,
    /// The newer frame takes the next slot, as its own time is too close to
    /// the last picture.
    frame_waits: bool,
}

impl Between {
    pub fn new(gpu: Gpu) -> Result<Self, String> {
        Ok(Self {
            now: Recording::default(),
            newer: Recording::default(),
            older: Recording::default(),
            partners: Vec::new(),
            moves: Vec::new(),
            stand_ins: FastMap::default(),
            batch: Batch::new(gpu, MOVED_BYTES)?,
            playable: false,
            whole: false,
            generation: 0,
            started: None,
            length: Duration::ZERO,
            next_picture: Instant::now(),
            interval: Duration::ZERO,
            slow_pictures: 0,
            paused_until: None,
            pace: Pace::new(),
            extra_limit: u32::MAX,
            extras_shown: 0,
            last_finish_cost: Duration::ZERO,
            finished: true,
            frame_waits: false,
        })
    }

    pub fn release(&mut self) {
        self.batch.release();
    }

    /// Sets when the way to the newer frame begins. The game's frames come a
    /// little early or late, which the motion should not show.
    fn start(&mut self, now: Instant, length: Duration) {
        let expected = self.started.map(|started| started + self.length);
        self.started = Some(match expected {
            Some(expected) if now > expected && now - expected < length / 2 => {
                expected + (now - expected).mul_f64(TIMING_WEIGHT)
            }
            Some(expected) if expected >= now && expected - now < length / 2 => {
                expected - (expected - now).mul_f64(TIMING_WEIGHT)
            }
            _ => now,
        });
        self.length = length;
    }

    /// Pauses the pictures between frames when the PC is too slow for them.
    fn note_cost(&mut self, took: Duration, now: Instant) {
        self.slow_pictures = match took > TOO_SLOW {
            true => self.slow_pictures + 1,
            false => 0,
        };
        let too_many = self.slow_pictures >= SLOW_IN_A_ROW;
        self.paused_until = too_many.then(|| now + UNTIL_NEXT_TRY);
    }

    /// How much of the way to the newer frame is over.
    fn part(&self, now: Instant) -> f32 {
        let Some(started) = self.started else {
            return 1.0;
        };
        let gone = now.saturating_duration_since(started).as_secs_f32();
        (gone / self.length.as_secs_f32()).min(1.0)
    }
}

impl Renderer {
    pub fn recorder(&mut self) -> Option<&mut Recording> {
        self.between.as_mut().map(|between| &mut between.now)
    }

    /// When the next picture is due and whether it must be shown even if the
    /// game has more to draw, or none if there is nothing new to show.
    pub fn next_picture(&self) -> Option<(Instant, bool)> {
        let between = self.between.as_ref()?;
        let frame_due = between.started.map(|started| started + between.length);
        let sooner = frame_due.filter(|_| !between.frame_waits);
        let due = sooner.map_or(between.next_picture, |due| due.min(between.next_picture));
        // A picture between two frames costs as much as a frame. The frame
        // itself is ready and only has to go to the screens.
        let is_frame = between.part(Instant::now()) >= 1.0;
        if !is_frame && between.extras_shown >= between.extra_limit {
            return frame_due
                .filter(|_| !between.finished)
                .map(|due| (due, true));
        }
        (!between.finished).then_some((due, is_frame))
    }

    /// Whether the screen shows more than one picture in `length`.
    pub(crate) fn fills_between(&mut self, length: Duration) -> bool {
        const TOLERANCE: f32 = 1.05;
        let cap = self.settings.display.frame_cap;
        let (_, mut rate) = self.fastest_window();
        if cap > 0 {
            rate = rate.min(cap as f32);
        }
        let Some(between) = &mut self.between else {
            return false;
        };
        let base_interval = Duration::from_secs_f32(1.0 / rate);
        let paused = between.paused_until.is_some_and(|end| Instant::now() < end);
        let work = between.now.steps.len();
        let extras = between.pace.extras(Instant::now(), length, work);
        (between.interval, between.extra_limit) = match extras {
            Extras::All => (base_interval, u32::MAX),
            Extras::One => (base_interval.max(length / 2), 1),
            Extras::Off => (base_interval, 0),
        };
        !paused && extras != Extras::Off && base_interval.mul_f32(TOLERANCE) < length
    }

    /// Takes the frame that has just been submitted as the newer one, which
    /// the game shows for `length`. It is on the screens already unless it
    /// has to be `shown` later.
    pub(crate) fn finish_recording(&mut self, length: Duration, shown: bool) {
        let generation = self.kept_vertices.generation;
        // The offsets of a frame that went in parts lead into several arenas.
        let whole = std::mem::take(&mut self.batch.submits) == 1;
        let Some(between) = self.between.as_mut() else {
            return;
        };
        std::mem::swap(&mut between.older, &mut between.newer);
        std::mem::swap(&mut between.newer, &mut between.now);
        between.now.clear();
        std::mem::swap(&mut between.newer.bytes, &mut self.batch.sent);
        let same_whole = whole && between.whole && between.generation == generation;
        between.whole = whole;
        between.generation = generation;
        between.finished = !shown;
        between.frame_waits = false;
        between.extras_shown = 0;
        between.start(Instant::now(), length);
        let finish_started = Instant::now();
        if shown && same_whole {
            between.partners = between.newer.partners(&between.older);
            let draws = between.partners.iter().zip(&between.newer.steps);
            let draws = draws.filter(|(_, step)| matches!(step, Step::Draw(..)));
            let found = between.partners.iter().flatten().count();
            between.playable = found * LEAST_PARTNERS > draws.count();
        } else {
            between.playable = false;
        }
        for texture in std::mem::take(&mut between.older.released) {
            let stand_in = self
                .between
                .as_mut()
                .and_then(|between| between.stand_ins.remove(&texture))
                .map(|(stand_in, _)| stand_in);
            self.free_texture(texture);
            if let Some(stand_in) = stand_in {
                self.free_texture(stand_in);
            }
        }
        self.touch_stand_ins(shown);
        self.drop_old_stand_ins();
        if let Some(between) = self.between.as_mut().filter(|between| between.playable) {
            between.prepare();
        }
        if let Some(between) = self.between.as_mut() {
            between.last_finish_cost = if shown {
                finish_started.elapsed()
            } else {
                Duration::ZERO
            };
        }
    }

    fn touch_stand_ins(&mut self, create: bool) {
        let frame = self.frame;
        let Some(between) = &mut self.between else {
            return;
        };
        let mut missing = Vec::new();
        for &id in between.newer.written.keys() {
            match between.stand_ins.get_mut(&id) {
                Some((_, last)) => *last = frame,
                None if create => missing.push(id),
                None => {}
            }
        }
        for id in missing {
            let made = self.make_stand_in(id);
            let Some(between) = self.between.as_mut() else {
                return;
            };
            match made {
                Some(stand_in) => {
                    between.stand_ins.insert(id, (stand_in, frame));
                }
                None => between.playable = false,
            }
        }
    }

    /// Frees stand-ins whose targets have not been written recently.
    fn drop_old_stand_ins(&mut self) {
        const IDLE_FRAMES: u64 = 600;
        let frame = self.frame;
        if !frame.is_multiple_of(60) {
            return;
        }
        let Some(between) = self.between.as_mut() else {
            return;
        };
        let mut stale = Vec::new();
        between.stand_ins.retain(|_, &mut (stand_in, last)| {
            let keep = frame.saturating_sub(last) <= IDLE_FRAMES;
            if !keep {
                stale.push(stand_in);
            }
            keep
        });
        for stand_in in stale {
            self.free_texture(stand_in);
        }
    }

    fn make_stand_in(&mut self, id: TextureId) -> Option<TextureId> {
        let like = self.store.get(id)?;
        let attachment = if like.depth {
            sdl::USAGE_DEPTH_TARGET
        } else {
            sdl::USAGE_COLOR_TARGET
        };
        let shape = TextureShape {
            format: like.format,
            usage: sdl::USAGE_SAMPLER | attachment,
            width: like.width,
            height: like.height,
            levels: 1,
            view: View::Flat,
        };
        self.create_texture(&shape).ok()
    }

    /// Shows the way to the newer frame as far as it is over by now.
    pub fn show_picture(&mut self) {
        // The game's own frame has used the arena that the draws are in.
        let overtaken = self.batch.submits >= FRAMES_IN_FLIGHT - 1;
        let Some(mut between) = self.between.take() else {
            return;
        };
        let started = Instant::now();
        let part = between.part(started);
        let frame_due = between.started.map(|at| at + between.length);
        std::mem::swap(&mut self.batch, &mut between.batch);
        let pass_key = std::mem::take(&mut self.pass_key);
        let mut took = Duration::ZERO;
        let mut showed_frame = false;
        let mut presented = false;
        if part >= 1.0 {
            self.present_screens();
            between.finished = true;
            showed_frame = true;
            presented = true;
        } else if between.playable && !overtaken {
            self.replay(&between, part);
            took = started.elapsed();
            let now = Instant::now();
            between.note_cost(took, now);
            between.extras_shown += 1;
            let work = between.newer.steps.len();
            between
                .pace
                .note_cost(now, work, took, between.last_finish_cost);
            let pictures = self.screens.pictures();
            self.screens
                .set_pictures(pictures.map(|id| between.stand_in(id)));
            self.present_screens();
            self.screens.set_pictures(pictures);
            presented = true;
        }
        self.batch.submit(false);
        self.pass_key = pass_key;
        self.pushed.iter_mut().for_each(Vec::clear);
        std::mem::swap(&mut self.batch, &mut between.batch);
        let now = Instant::now();
        let (due, waits) = next_slot(
            between.next_picture,
            started,
            now,
            between.interval,
            rest_after(took),
            showed_frame,
            (presented && between.extra_limit == u32::MAX)
                .then_some(frame_due)
                .flatten(),
        );
        between.next_picture = due;
        between.frame_waits = waits;
        self.between = Some(between);
    }

    fn replay(&mut self, between: &Between, part: f32) {
        for (&id, &goes_on) in &between.newer.written {
            if goes_on {
                // A texture that cannot be copied starts as it was left.
                let _ = self.convert(id, between.stand_in(id), IDENTITY);
            }
        }
        let mut scratch = Vec::new();
        for (index, step) in between.newer.steps.iter().enumerate() {
            match step {
                Step::Draw(..) => self.replay_draw(between, index, part, &mut scratch),
                Step::ClearColor(texture, color) => self.clear_color_texture(*texture, *color),
                Step::ClearDepth {
                    texture,
                    depth,
                    stencil,
                    clears,
                } => self.clear_depth_texture(*texture, *depth, *stencil, clears.0, clears.1),
                Step::Convert {
                    source,
                    destination,
                    select,
                    blocks,
                } => {
                    // It worked for the frame itself.
                    let _ = match blocks {
                        Some(blocks) => {
                            self.unpack_blocks(*source, *blocks, *destination, FIRST, *select)
                        }
                        None => self.convert(*source, *destination, *select),
                    };
                }
            }
        }
    }

    fn replay_draw(&mut self, between: &Between, index: usize, part: f32, scratch: &mut Vec<u8>) {
        let Some((draw, places)) = between.newer.draw_at(index) else {
            return;
        };
        let registers = places.map(|place| between.newer.registers_at(place));
        let room = moved_bytes(draw);
        if !self.batch.room_for(room) {
            self.batch.submit(false);
        }
        let older = between.partners[index].and_then(|at| between.older.draw_at(at));
        let (Some((older, older_places)), true) = (older, self.batch.room_for(room)) else {
            return self.issue(draw, registers);
        };
        let moves = &between.moves[index];
        if !moves.any() {
            return self.issue(draw, registers);
        }
        let mut draw = draw.clone();
        let buffer = self.batch.buffer();
        if moves.vertices {
            let pairs = older.vertices.iter().zip(draw.vertices.iter());
            let blended = pairs.map(|(from, to)| {
                if to.float_bytes == 0 {
                    return *to;
                }
                let (from, new) = between.parts(from.place(), to.place());
                blend(from, new, part, scratch);
                VertexData {
                    binding: sdl::BufferBinding {
                        buffer,
                        offset: self.batch.push(scratch),
                    },
                    ..*to
                }
            });
            draw.vertices = SmallList::from_exact(blended);
        }
        for (slot, stage) in draw.stages.iter_mut().enumerate() {
            let from = older.stages[slot].as_ref().and_then(|stage| stage.blocks);
            let (Some(stage), Some(from), true) = (stage, from, moves.blocks[slot]) else {
                continue;
            };
            let Some(to) = stage.blocks else {
                continue;
            };
            let (from, new) = between.parts(from, to);
            blend(from, new, part, scratch);
            let by = (self.batch.push(scratch) / 16) as i32 - (to.0 / 16) as i32;
            stage.parameters.block_base = stage.parameters.block_base.map(|base| base + by);
            stage.buffer = buffer;
        }
        let blended: [Vec<u32>; 2] = std::array::from_fn(|slot| {
            if !moves.registers[slot] {
                return Vec::new();
            }
            let from = between.older.registers_at(older_places[slot]);
            blend(word_bytes(from), word_bytes(registers[slot]), part, scratch);
            let words = scratch.as_chunks::<4>().0.iter();
            words.map(|word| u32::from_le_bytes(*word)).collect()
        });
        let registers = std::array::from_fn(|slot| match moves.registers[slot] {
            true => blended[slot].as_slice(),
            false => registers[slot],
        });
        self.issue(&draw, registers);
    }
}

fn rest_after(took: Duration) -> Duration {
    took.saturating_sub(UNNOTICED) * REST
}

fn advance_picture(
    next: Instant,
    started: Instant,
    now: Instant,
    interval: Duration,
    rest: Duration,
    showed_frame: bool,
) -> Instant {
    let half = interval / 2;
    let due = if showed_frame && next > started + half {
        next
    } else {
        // Keep the grid phase across small draw delays, without bursting after long pauses.
        (next + interval).max(started + half)
    };
    due.max(now + rest)
}

fn next_slot(
    next: Instant,
    started: Instant,
    now: Instant,
    interval: Duration,
    rest: Duration,
    showed_frame: bool,
    frame_due: Option<Instant>,
) -> (Instant, bool) {
    let due = advance_picture(next, started, now, interval, rest, showed_frame);
    let waits = frame_due.is_some_and(|frame_due| due >= frame_due);
    let due = if waits {
        due.max(now + interval / 2)
    } else {
        due
    };
    (due, waits)
}

/// Which of a draw's data differ from the older frame's.
#[derive(Default)]
struct Moves {
    vertices: bool,
    blocks: [bool; 2],
    registers: [bool; 2],
}

impl Moves {
    fn any(&self) -> bool {
        self.vertices || self.blocks != [false; 2] || self.registers != [false; 2]
    }
}

/// Room for all of a draw's data that may have to be sent again.
fn moved_bytes(draw: &DrawStep) -> usize {
    let vertices = draw.vertices.iter().map(|data| data.float_bytes);
    let stages = draw.stages.iter().flatten();
    let blocks = stages
        .filter_map(|stage| stage.blocks)
        .map(|(_, size)| size);
    vertices.chain(blocks).map(|size| size as usize + 16).sum()
}

/// Can be blended, and is worth it.
fn moved<T: PartialEq>((from, to): (&[T], &[T])) -> bool {
    from.len() == to.len() && from != to
}

impl Between {
    /// The texture itself if the frame only reads it.
    fn stand_in(&self, id: TextureId) -> TextureId {
        if self.newer.written.contains_key(&id) {
            self.stand_ins
                .get(&id)
                .map_or(id, |&(stand_in, _)| stand_in)
        } else {
            id
        }
    }

    /// The same data in the older and the newer frame.
    fn parts(&self, from: (u32, u32), to: (u32, u32)) -> (&[u8], &[u8]) {
        (self.older.part(from), self.newer.part(to))
    }

    /// Does the work that all pictures on the way to the newer frame share.
    fn prepare(&mut self) {
        let moves = self.partners.iter().enumerate();
        self.moves = moves
            .map(|(index, partner)| {
                partner.map_or_else(Moves::default, |partner| self.moves(partner, index))
            })
            .collect();
        let mut steps = std::mem::take(&mut self.newer.steps);
        for step in &mut steps {
            step.for_each_texture(|id| *id = self.stand_in(*id));
        }
        self.newer.steps = steps;
    }

    fn moves(&self, partner: usize, index: usize) -> Moves {
        let older = self.older.draw_at(partner);
        let (Some((from, from_places)), Some((to, to_places))) = (older, self.newer.draw_at(index))
        else {
            return Moves::default();
        };
        let streams = || {
            let pairs = from.vertices.iter().zip(to.vertices.iter());
            pairs
                .filter(|(_, to)| to.float_bytes != 0)
                .map(|(from, to)| self.parts(from.place(), to.place()))
        };
        let blocks = |slot: usize| {
            let from = from.stages[slot].as_ref()?.blocks?;
            Some(moved(self.parts(from, to.stages[slot].as_ref()?.blocks?)))
        };
        Moves {
            vertices: streams().any(moved)
                && streams().all(|(from, to)| from.len() == to.len() && !picks_another(from, to)),
            blocks: std::array::from_fn(|slot| blocks(slot).unwrap_or(false)),
            registers: std::array::from_fn(|slot| {
                let from = self.older.registers_at(from_places[slot]);
                moved((from, self.newer.registers_at(to_places[slot])))
            }),
        }
    }
}

pub fn draw_keys(
    draw: &NlDraw,
    streams: &[NlVertexStream],
    textures: [&[(TextureId, usize)]; 2],
) -> DrawKeys {
    use std::hash::{Hash, Hasher};
    let mut look = std::hash::DefaultHasher::new();
    (draw.vertex.shader.id, draw.pixel.shader.id).hash(&mut look);
    draw.index_count.hash(&mut look);
    let address = |image: &NlImage| image.bound.then_some(image.address);
    for image in &draw.colors {
        address(image).hash(&mut look);
    }
    address(&draw.depth).hash(&mut look);
    let mut by_textures = look.clone();
    textures.hash(&mut by_textures);
    // Shadows have no textures, only their meshes tell them apart.
    let mut whole = by_textures.clone();
    let kept = || streams.iter().filter(|stream| stream.kept);
    for stream in kept() {
        stream.place.hash(&mut look);
        stream.place.hash(&mut whole);
    }
    draw.instance_count.hash(&mut whole);
    let has_textures = textures.iter().any(|stage| !stage.is_empty());
    DrawKeys {
        whole: whole.finish(),
        by_textures: has_textures.then(|| by_textures.finish()),
        by_meshes: kept().next().map(|_| look.finish()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_slow_pictures_leave_the_display_to_the_game() {
        let rest = |took| rest_after(Duration::from_millis(took)).as_millis();
        assert_eq!(rest(2), 0);
        assert_eq!(rest(5), 0);
        assert_eq!(rest(10), 20);
    }

    #[test]
    fn finishing_a_frame_keeps_the_next_grid_slot_without_double_stepping() {
        let start = Instant::now();
        let interval = Duration::from_millis(10);
        let zero = Duration::ZERO;
        // Grid slot already far enough ahead: keep it as-is.
        assert_eq!(
            advance_picture(
                start + Duration::from_millis(8),
                start,
                start,
                interval,
                zero,
                true
            ),
            start + Duration::from_millis(8)
        );
        // Grid slot too close after a finished frame: advance one interval.
        assert_eq!(
            advance_picture(
                start + Duration::from_millis(2),
                start,
                start,
                interval,
                zero,
                true
            ),
            start + Duration::from_millis(12)
        );
        // Falling behind during a pause resets near `started` instead of bursting.
        assert_eq!(
            advance_picture(
                start,
                start + Duration::from_millis(40),
                start + Duration::from_millis(40),
                interval,
                zero,
                false
            ),
            start + Duration::from_millis(45)
        );
        // A small delay keeps the grid phase instead of drifting later.
        assert_eq!(
            advance_picture(
                start + Duration::from_millis(10),
                start + Duration::from_millis(12),
                start + Duration::from_millis(14),
                interval,
                zero,
                false
            ),
            start + Duration::from_millis(20)
        );
        // While the frame waits, a slow picture keeps half an interval after `now`.
        assert_eq!(
            next_slot(
                start + Duration::from_millis(6),
                start + Duration::from_millis(10),
                start + Duration::from_millis(14),
                Duration::from_millis(6),
                zero,
                false,
                Some(start + Duration::from_millis(13)),
            ),
            (start + Duration::from_millis(17), true)
        );
    }
}
