//! The vertex attributes of one draw, converted for the renderer.

use crate::guest::{read_words, slice_or_read};
use crate::primitives::MAX_VERTICES;
use crate::state::{ATTRIBUTE_BUFFERS, NlAttributeBuffer, NlDrawState};
use nl_guest::Memory;
use nl_render::{FastMap, Renderer, hash_bytes};
use nl_shader::{
    NlVertexInput, NlVertexSlot, convert_into, format_layout, is_integer, parse_fetch_shader,
};

const FETCH_SIZE_OFFSET: u32 = 0x08;
const FETCH_DIVISORS_OFFSET: u32 = 0x18;
const LARGEST_FETCH_SHADER: u32 = 64 * 1024;
const ELEMENT_WORDS: usize = 4;
/// More streams than any scene draws; past them all are looked at afresh.
const MOST_KNOWN: usize = 1 << 16;

#[derive(Default)]
pub struct Stream {
    pub location: u32,
    pub per_instance: bool,
    pub integer: bool,
    pub words: Vec<u32>,
    /// Where the renderer keeps the vertices. The words are not up to date then.
    pub place: Option<u32>,
}

/// The attributes of the fetch shader whose structure is at `address`.
pub fn read_fetch_shader(memory: &dyn Memory, address: u32) -> Result<Vec<NlVertexInput>, String> {
    let what = "fetch shader";
    let [size, program] = read_words(memory, address.wrapping_add(FETCH_SIZE_OFFSET), what)?;
    let divisors = read_words(memory, address.wrapping_add(FETCH_DIVISORS_OFFSET), what)?;
    if size > LARGEST_FETCH_SHADER {
        return Err("fetch shader is too large".into());
    }
    parse_fetch_shader(
        &slice_or_read(memory, program, size as usize, what)?,
        divisors,
    )
}

/// Keeps converted vertices from one frame to the next.
pub trait Keeper {
    fn frame(&self) -> u64;
    /// Places from another generation are void.
    fn generation(&self) -> u64;
    /// The place of `words`, or nothing if there is no room for them.
    fn keep(&mut self, words: &[u32]) -> Option<u32>;
}

impl Keeper for Renderer {
    fn frame(&self) -> u64 {
        self.frame
    }

    fn generation(&self) -> u64 {
        self.kept_generation()
    }

    fn keep(&mut self, words: &[u32]) -> Option<u32> {
        self.keep_vertices(words)
    }
}

/// What the words of a stream are made from, besides the bytes.
#[derive(PartialEq, Eq, Hash)]
struct Source {
    buffer: NlAttributeBuffer,
    first: u32,
    count: u32,
    input: NlVertexInput,
}

struct Known {
    hash: u64,
    /// The frame in which the bytes were first seen as they are.
    since: u64,
    place: Option<u32>,
}

#[derive(Default)]
struct KnownStreams {
    by_source: FastMap<Source, Known>,
    generation: u64,
}

impl KnownStreams {
    /// Fills `out` with a place if the bytes have not changed since an
    /// earlier frame, and with words if they have.
    fn read(
        &mut self,
        keeper: &mut dyn Keeper,
        source: Source,
        hash: u64,
        out: &mut Stream,
        convert: impl FnOnce(&mut Vec<u32>) -> Result<(), String>,
    ) -> Result<(), String> {
        let generation = keeper.generation();
        if self.generation != generation || self.by_source.len() >= MOST_KNOWN {
            self.by_source.clear();
            self.generation = generation;
        }
        let frame = keeper.frame();
        let fresh = || Known {
            hash,
            since: frame,
            place: None,
        };
        let known = self.by_source.entry(source).or_insert_with(fresh);
        if known.hash != hash {
            *known = fresh();
        }
        if known.place.is_none() {
            convert(&mut out.words)?;
            if known.since != frame {
                known.place = keeper.keep(&out.words);
            }
        }
        out.place = known.place;
        Ok(())
    }
}

/// The streams of the last draw, whose memory the next one uses again.
#[derive(Default)]
pub struct Streams {
    pool: Vec<Stream>,
    instance_scratch: Vec<u32>,
    known: KnownStreams,
}

impl Streams {
    /// One stream for each input of the shader. An input that no attribute
    /// feeds reads as zero.
    pub fn read<K: Keeper>(
        &mut self,
        memory: &dyn Memory,
        state: &NlDrawState,
        slots: &[NlVertexSlot],
        inputs: &[NlVertexInput],
        range: (u32, u32),
        mut keeper: Option<&mut K>,
    ) -> Result<&[Stream], String> {
        let (_, count) = range;
        if count > MAX_VERTICES || state.instances > MAX_VERTICES {
            return Err("draw is too large".into());
        }
        if self.pool.len() < slots.len() {
            self.pool.resize_with(slots.len(), Stream::default);
        }
        let mut hashes = [None; ATTRIBUTE_BUFFERS];
        for (dst, slot) in self.pool.iter_mut().zip(slots) {
            let input = inputs.iter().find(|input| input.semantic == slot.semantic);
            dst.place = None;
            dst.location = slot.slot;
            dst.per_instance = input.is_some_and(|input| input.per_instance);
            dst.integer = input.is_some_and(is_integer);
            let Some(input) = input else {
                dst.words.clear();
                dst.words.resize(count as usize * ELEMENT_WORDS, 0);
                continue;
            };
            let index = input.buffer as usize;
            let buffer = state.attribute_buffers.get(index);
            let buffer = buffer.ok_or("attribute buffer index is out of range")?;
            if input.per_instance {
                let scratch = &mut self.instance_scratch;
                instances_into(
                    memory,
                    input,
                    buffer,
                    state.instances,
                    &mut dst.words,
                    scratch,
                )?;
                continue;
            }
            let (first, count) = range;
            let convert =
                |words: &mut Vec<u32>| elements_into(memory, input, buffer, first, count, words);
            let Some(keeper) = keeper.as_deref_mut() else {
                convert(&mut dst.words)?;
                continue;
            };
            let hash = *hashes[index].get_or_insert_with(|| hash(memory, buffer, range));
            match hash.filter(|_| fits_stride(input, buffer)) {
                None => convert(&mut dst.words)?,
                Some(hash) => {
                    let source = Source {
                        buffer: *buffer,
                        first,
                        count,
                        input: *input,
                    };
                    self.known.read(keeper, source, hash, dst, convert)?;
                }
            }
        }
        Ok(&self.pool[..slots.len()])
    }
}

/// Whether a vertex holds the whole attribute, as `hash` takes for granted.
fn fits_stride(input: &NlVertexInput, buffer: &NlAttributeBuffer) -> bool {
    format_layout(input.data_format)
        .is_ok_and(|layout| u64::from(input.offset) + layout.bytes as u64 <= buffer.stride.into())
}

/// The hash of the vertices of a draw, or nothing if not all can be read.
fn hash(
    memory: &dyn Memory,
    buffer: &NlAttributeBuffer,
    (first, count): (u32, u32),
) -> Option<u64> {
    let stride = u64::from(buffer.stride);
    let start = u64::from(first) * stride;
    let length = (u64::from(count) * stride).min(u64::from(buffer.size).saturating_sub(start));
    let address = buffer.address.wrapping_add(start as u32);
    let bytes = slice_or_read(memory, address, length as usize, "vertex data").ok()?;
    Some(hash_bytes(0, &bytes))
}

/// Reads no more of the buffer than the elements cover.
fn elements_into(
    memory: &dyn Memory,
    input: &NlVertexInput,
    buffer: &NlAttributeBuffer,
    first: u32,
    count: u32,
    out: &mut Vec<u32>,
) -> Result<(), String> {
    let stride = u64::from(buffer.stride);
    let start = u64::from(first) * stride;
    let element = u64::from(input.offset) + format_layout(input.data_format)?.bytes as u64;
    let wanted = u64::from(count.saturating_sub(1)) * stride + element;
    let length = wanted.min(u64::from(buffer.size).saturating_sub(start));
    let address = buffer.address.wrapping_add(start as u32);
    let bytes = slice_or_read(memory, address, length as usize, "vertex data")?;
    convert_into(input, &bytes, buffer.stride, count, out)
}

/// The renderer steps once for each instance, so a slower rate is spread out.
fn instances_into(
    memory: &dyn Memory,
    input: &NlVertexInput,
    buffer: &NlAttributeBuffer,
    instances: u32,
    out: &mut Vec<u32>,
    scratch: &mut Vec<u32>,
) -> Result<(), String> {
    let count = instances.div_ceil(input.step_rate);
    elements_into(memory, input, buffer, 0, count, scratch)?;
    let elements = scratch.as_chunks::<ELEMENT_WORDS>().0;
    let repeated = elements
        .iter()
        .flat_map(|element| std::iter::repeat_n(element, input.step_rate as usize));
    out.clear();
    out.reserve(instances as usize * ELEMENT_WORDS);
    out.extend(repeated.take(instances as usize).flatten().copied());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{DATA, TestGame, UNMAPPED};

    const BYTES: NlVertexInput = NlVertexInput {
        semantic: 7,
        buffer: 1,
        offset: 0,
        data_format: 1,
        num_format: 1,
        is_signed: false,
        select: [0, 4, 4, 4],
        endian: 0,
        per_instance: false,
        step_rate: 1,
    };
    const SLOT: NlVertexSlot = NlVertexSlot {
        slot: 3,
        semantic: 7,
    };

    fn game() -> TestGame {
        let mut game = TestGame::new();
        game.write(DATA, &[10, 11, 12, 13, 14, 15]);
        game.state.attribute_buffers[1] = NlAttributeBuffer {
            address: DATA,
            size: 5,
            stride: 1,
        };
        game
    }

    /// Keeps streams at 0, 1 and so on.
    struct Shelf {
        frame: u64,
        generation: u64,
        kept: Vec<Vec<u32>>,
    }

    impl Keeper for Shelf {
        fn frame(&self) -> u64 {
            self.frame
        }

        fn generation(&self) -> u64 {
            self.generation
        }

        fn keep(&mut self, words: &[u32]) -> Option<u32> {
            self.kept.push(words.to_vec());
            Some(self.kept.len() as u32 - 1)
        }
    }

    fn read(
        memory: &dyn Memory,
        state: &NlDrawState,
        slots: &[NlVertexSlot],
        inputs: &[NlVertexInput],
        range: (u32, u32),
    ) -> Result<Vec<Stream>, String> {
        let mut streams = Streams::default();
        streams.read::<Shelf>(memory, state, slots, inputs, range, None)?;
        streams.pool.truncate(slots.len());
        Ok(streams.pool)
    }

    #[test]
    fn vertices_are_kept_until_they_change() {
        let mut game = game();
        let mut streams = Streams::default();
        let mut shelf = Shelf {
            frame: 1,
            generation: 1,
            kept: Vec::new(),
        };
        let mut place = |game: &TestGame, shelf: &mut Shelf, frame, generation| {
            (shelf.frame, shelf.generation) = (frame, generation);
            let read = streams.read(
                &game.ram,
                &game.state,
                &[SLOT],
                &[BYTES],
                (1, 2),
                Some(shelf),
            );
            read.unwrap()[0].place
        };
        assert_eq!(place(&game, &mut shelf, 1, 1), None);
        assert_eq!(place(&game, &mut shelf, 1, 1), None);
        assert_eq!(place(&game, &mut shelf, 2, 1), Some(0));
        assert_eq!(place(&game, &mut shelf, 2, 1), Some(0));
        game.write(DATA + 2, &[99]);
        assert_eq!(place(&game, &mut shelf, 2, 1), None);
        assert_eq!(place(&game, &mut shelf, 3, 1), Some(1));
        assert_eq!(shelf.kept[1], [11, 0, 0, 0, 99, 0, 0, 0]);
        assert_eq!(place(&game, &mut shelf, 4, 2), None);
    }

    fn firsts(stream: &Stream) -> Vec<u32> {
        stream
            .words
            .iter()
            .step_by(ELEMENT_WORDS)
            .copied()
            .collect()
    }

    #[test]
    fn slots_find_their_attribute_by_semantic() {
        let unfed = NlVertexSlot {
            slot: 4,
            semantic: 9,
        };
        let game = game();
        let streams = read(&game.ram, &game.state, &[SLOT, unfed], &[BYTES], (3, 3)).unwrap();
        assert_eq!(
            (streams[0].location, firsts(&streams[0])),
            (3, vec![13, 14, 0])
        );
        assert!(streams[0].integer && !streams[1].integer);
        assert_eq!((streams[1].location, firsts(&streams[1])), (4, vec![0; 3]));
    }

    #[test]
    fn a_slow_instance_rate_is_spread_out() {
        let mut game = game();
        game.state.instances = 5;
        let input = NlVertexInput {
            per_instance: true,
            step_rate: 2,
            ..BYTES
        };
        let streams = read(&game.ram, &game.state, &[SLOT], &[input], (0, 1)).unwrap();
        assert!(streams[0].per_instance);
        assert_eq!(firsts(&streams[0]), [10, 10, 11, 11, 12]);
    }

    #[test]
    fn a_buffer_that_is_not_set_reads_as_zero() {
        let mut game = game();
        game.state.attribute_buffers[1] = Default::default();
        let input = NlVertexInput {
            select: [0, 4, 4, 5],
            ..BYTES
        };
        let streams = read(&game.ram, &game.state, &[SLOT], &[input], (2, 1)).unwrap();
        assert_eq!(streams[0].words, [0, 0, 0, 1]);
    }

    #[test]
    fn bad_buffers_are_refused() {
        let mut game = game();
        let error = |game: &TestGame, input| {
            let read = read(&game.ram, &game.state, &[SLOT], &[input], (0, 1));
            read.err().unwrap()
        };
        let far = NlVertexInput {
            buffer: 16,
            ..BYTES
        };
        assert_eq!(error(&game, far), "attribute buffer index is out of range");
        game.state.attribute_buffers[1].address = UNMAPPED;
        assert_eq!(error(&game, BYTES), "vertex data is not readable");
        game.state.instances = MAX_VERTICES + 1;
        assert_eq!(error(&game, BYTES), "draw is too large");
    }

    #[test]
    fn the_fetch_shader_is_read_through_its_structure() {
        let mut game = TestGame::new();
        game.write_words(DATA + FETCH_SIZE_OFFSET, &[8, DATA]);
        let error = |game: &TestGame| read_fetch_shader(&game.ram, DATA).unwrap_err();
        assert_eq!(error(&game), "truncated fetch shader");
        game.write_words(DATA + FETCH_SIZE_OFFSET, &[LARGEST_FETCH_SHADER + 1]);
        assert_eq!(error(&game), "fetch shader is too large");
    }
}
