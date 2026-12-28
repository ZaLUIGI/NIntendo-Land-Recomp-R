//! The vertex attributes of one draw, converted for the renderer.

use crate::guest::{read_words, slice_or_read};
use crate::primitives::MAX_VERTICES;
use crate::state::{NlAttributeBuffer, NlDrawState};
use nl_guest::Memory;
use nl_shader::{
    NlVertexInput, NlVertexSlot, convert_into, format_layout, is_integer, parse_fetch_shader,
};

const FETCH_SIZE_OFFSET: u32 = 0x08;
const FETCH_DIVISORS_OFFSET: u32 = 0x18;
const LARGEST_FETCH_SHADER: u32 = 64 * 1024;
const ELEMENT_WORDS: usize = 4;

#[derive(Default)]
pub struct Stream {
    pub location: u32,
    pub per_instance: bool,
    pub integer: bool,
    pub words: Vec<u32>,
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

/// One stream for each input of the shader. An input that no attribute feeds
/// reads as zero.
#[cfg(test)]
pub fn read(
    memory: &dyn Memory,
    state: &NlDrawState,
    slots: &[NlVertexSlot],
    inputs: &[NlVertexInput],
    range: (u32, u32),
) -> Result<Vec<Stream>, String> {
    let mut streams = Vec::new();
    let mut scratch = Vec::new();
    let count = read_into(
        memory,
        state,
        slots,
        inputs,
        range,
        &mut streams,
        &mut scratch,
    )?;
    streams.truncate(count);
    Ok(streams)
}

/// Populates `pool[..len]` in place, retaining inner vector capacities across
/// draws, and returns `len`.
pub fn read_into(
    memory: &dyn Memory,
    state: &NlDrawState,
    slots: &[NlVertexSlot],
    inputs: &[NlVertexInput],
    (first, count): (u32, u32),
    pool: &mut Vec<Stream>,
    instance_scratch: &mut Vec<u32>,
) -> Result<usize, String> {
    if count > MAX_VERTICES || state.instances > MAX_VERTICES {
        return Err("draw is too large".into());
    }
    if pool.len() < slots.len() {
        pool.resize_with(slots.len(), Stream::default);
    }
    for (dst, slot) in pool.iter_mut().zip(slots) {
        let input = inputs.iter().find(|input| input.semantic == slot.semantic);
        match input {
            None => {
                dst.words.clear();
                dst.words.resize(count as usize * ELEMENT_WORDS, 0);
            }
            Some(input) => {
                let buffer = state.attribute_buffers.get(input.buffer as usize);
                let buffer = buffer.ok_or("attribute buffer index is out of range")?;
                if input.per_instance {
                    instances_into(
                        memory,
                        input,
                        buffer,
                        state.instances,
                        &mut dst.words,
                        instance_scratch,
                    )?;
                } else {
                    elements_into(memory, input, buffer, first, count, &mut dst.words)?;
                }
            }
        }
        dst.location = slot.slot;
        dst.per_instance = input.is_some_and(|input| input.per_instance);
        dst.integer = input.is_some_and(is_integer);
    }
    Ok(slots.len())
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
