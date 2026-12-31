//! Strips, fans, loops and quads become lists, which is all a PC draws.

use crate::guest::slice_or_read;
use crate::state::NlDrawState;
use nl_guest::Memory;

/// The largest vertex or index count one draw may ask for.
pub const MAX_VERTICES: u32 = 1 << 22;

const POINTS: u32 = 1;
const LINES: u32 = 2;
const LINE_STRIP: u32 = 3;
const TRIANGLES: u32 = 4;
const TRIANGLE_FAN: u32 = 5;
const TRIANGLE_STRIP: u32 = 6;
const RECTS: u32 = 0x11;
const LINE_LOOP: u32 = 0x12;
const QUADS: u32 = 0x13;
const QUAD_STRIP: u32 = 0x14;

const INDEX_U16_LITTLE: u32 = 0;
const INDEX_U32_LITTLE: u32 = 1;
const INDEX_U16: u32 = 4;
const INDEX_U32: u32 = 9;

const NO_RESTART: u32 = u32::MAX;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Indices {
    /// Numbered as in `NlPipelineState`.
    pub topology: u8,
    /// Every three indices are a rectangle missing its fourth corner.
    pub rects: bool,
    /// Counted from `first`.
    pub list: Vec<u32>,
    pub first: u32,
    pub vertex_count: u32,
}

#[cfg(test)]
pub fn build(
    memory: &dyn Memory,
    draw: &NlDrawState,
    restart: Option<u32>,
) -> Result<Indices, String> {
    let mut indices = Indices::default();
    let mut scratch = Vec::new();
    build_into(memory, draw, restart, &mut indices, &mut scratch)?;
    Ok(indices)
}

/// Fills `out`, reusing its buffer and `values_scratch`.
pub fn build_into(
    memory: &dyn Memory,
    draw: &NlDrawState,
    restart: Option<u32>,
    out: &mut Indices,
    values_scratch: &mut Vec<u32>,
) -> Result<(), String> {
    if draw.count > MAX_VERTICES {
        return Err("draw has too many vertices".into());
    }
    let mode = draw.primitive;
    let topology = topology(mode).ok_or_else(|| format!("unsupported primitive mode {mode}"))?;
    let list = &mut out.list;
    list.clear();
    if draw.indexed {
        let narrow = matches!(draw.index_type, INDEX_U16 | INDEX_U16_LITTLE);
        let restart = restart.unwrap_or(NO_RESTART) & if narrow { 0xFFFF } else { u32::MAX };
        if matches!(mode, POINTS | LINES | TRIANGLES | RECTS) {
            read_indices_into(memory, draw, list)?;
            let size = match mode {
                LINES => 2,
                TRIANGLES | RECTS => 3,
                _ => 1,
            };
            list.truncate(list.len() - list.len() % size);
        } else {
            read_indices_into(memory, draw, values_scratch)?;
            if matches!(mode, LINE_STRIP | LINE_LOOP | TRIANGLE_STRIP | TRIANGLE_FAN) {
                list.reserve(values_scratch.len().saturating_mul(2));
                for run in values_scratch.split(|&index| index == restart) {
                    append(mode, run, list);
                }
            } else {
                append(mode, values_scratch, list);
            }
        }
    } else {
        append_linear(mode, draw.count, list);
    }
    let (mut first, mut last) = (u32::MAX, 0);
    if draw.base_vertex != 0 {
        for index in list.iter_mut() {
            let value = index.wrapping_add(draw.base_vertex);
            *index = value;
            first = first.min(value);
            last = last.max(value);
        }
    } else {
        for &index in list.iter() {
            first = first.min(index);
            last = last.max(index);
        }
    }
    if list.is_empty() {
        first = 0;
    } else if first != 0 {
        for index in list.iter_mut() {
            *index -= first;
        }
    }
    out.topology = topology;
    out.rects = mode == RECTS;
    out.first = first;
    out.vertex_count = (last - first).saturating_add(1);
    Ok(())
}

fn topology(mode: u32) -> Option<u8> {
    match mode {
        POINTS => Some(0),
        LINES | LINE_STRIP | LINE_LOOP => Some(1),
        TRIANGLES | TRIANGLE_FAN | TRIANGLE_STRIP | RECTS | QUADS | QUAD_STRIP => Some(2),
        _ => None,
    }
}

fn read_indices_into(
    memory: &dyn Memory,
    draw: &NlDrawState,
    out: &mut Vec<u32>,
) -> Result<(), String> {
    let size = match draw.index_type {
        INDEX_U16 | INDEX_U16_LITTLE => 2,
        INDEX_U32 | INDEX_U32_LITTLE => 4,
        _ => return Err("invalid index type".into()),
    };
    let length = draw.count as usize * size;
    let bytes = slice_or_read(memory, draw.indices, length, "index buffer")?;
    let (halves, words) = (bytes.as_chunks::<2>().0, bytes.as_chunks::<4>().0);
    out.clear();
    match draw.index_type {
        INDEX_U16 => {
            out.reserve(halves.len());
            out.extend(halves.iter().map(|&b| u32::from(u16::from_be_bytes(b))));
        }
        INDEX_U16_LITTLE => {
            out.reserve(halves.len());
            out.extend(halves.iter().map(|&b| u32::from(u16::from_le_bytes(b))));
        }
        INDEX_U32 => {
            out.reserve(words.len());
            out.extend(words.iter().map(|&b| u32::from_be_bytes(b)));
        }
        _ => {
            out.reserve(words.len());
            out.extend(words.iter().map(|&b| u32::from_le_bytes(b)));
        }
    }
    Ok(())
}

/// Appends a non-indexed `0..count` sequence without an intermediate index buffer.
fn append_linear(mode: u32, count: u32, list: &mut Vec<u32>) {
    let whole = |size: u32| count - count % size;
    match mode {
        LINES => list.extend(0..whole(2)),
        TRIANGLES | RECTS => list.extend(0..whole(3)),
        LINE_STRIP | LINE_LOOP => {
            if count >= 2 {
                let extra = usize::from(mode == LINE_LOOP);
                list.reserve((count as usize - 1) * 2 + extra * 2);
                for i in 0..count - 1 {
                    list.extend([i, i + 1]);
                }
                if mode == LINE_LOOP {
                    list.extend([count - 1, 0]);
                }
            }
        }
        TRIANGLE_STRIP => {
            if count >= 3 {
                list.reserve((count as usize - 2) * 3);
                for i in 0..count - 2 {
                    let odd = i & 1;
                    list.extend([i, i + 1 + odd, i + 2 - odd]);
                }
            }
        }
        TRIANGLE_FAN => {
            if count >= 3 {
                list.reserve((count as usize - 2) * 3);
                for i in 1..count - 1 {
                    list.extend([i, i + 1, 0]);
                }
            }
        }
        QUADS => {
            let quads = count / 4;
            list.reserve(quads as usize * 6);
            for q in 0..quads {
                let a = q * 4;
                list.extend([a, a + 1, a + 2, a, a + 2, a + 3]);
            }
        }
        QUAD_STRIP => {
            if count >= 4 {
                let pairs = (count - 4) / 2 + 1;
                list.reserve(pairs as usize * 6);
                for p in 0..pairs {
                    let i = p * 2;
                    list.extend([i, i + 1, i + 2, i + 2, i + 1, i + 3]);
                }
            }
        }
        _ => list.extend(0..count),
    }
}

/// Adds one run of vertices, free of restarts. The rotation of each triangle
/// keeps the winding and the first vertex.
fn append(mode: u32, run: &[u32], list: &mut Vec<u32>) {
    let whole = |size: usize| &run[..run.len() - run.len() % size];
    match mode {
        LINES => list.extend_from_slice(whole(2)),
        TRIANGLES | RECTS => list.extend_from_slice(whole(3)),
        LINE_STRIP | LINE_LOOP => {
            list.reserve(run.len().saturating_mul(2));
            list.extend(run.windows(2).flatten());
            if let (LINE_LOOP, [first, .., last]) = (mode, run) {
                list.extend([last, first]);
            }
        }
        TRIANGLE_STRIP => {
            if run.len() >= 3 {
                list.reserve((run.len() - 2) * 3);
            }
            for (number, corners) in run.windows(3).enumerate() {
                let odd = number & 1;
                list.extend([corners[0], corners[1 + odd], corners[2 - odd]]);
            }
        }
        TRIANGLE_FAN => {
            if run.len() >= 3 {
                list.reserve((run.len() - 2) * 3);
            }
            for edge in run.get(1..).unwrap_or_default().windows(2) {
                list.extend([edge[0], edge[1], run[0]]);
            }
        }
        QUADS => {
            let chunks = run.as_chunks::<4>().0;
            list.reserve(chunks.len() * 6);
            for &[a, b, c, d] in chunks {
                list.extend([a, b, c, a, c, d]);
            }
        }
        QUAD_STRIP => {
            if run.len() >= 4 {
                list.reserve(((run.len() - 4) / 2 + 1) * 6);
            }
            for quad in run.windows(4).step_by(2) {
                list.extend([quad[0], quad[1], quad[2], quad[2], quad[1], quad[3]]);
            }
        }
        _ => list.extend_from_slice(run),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{DATA, TestGame};

    fn whole(primitive: u32, count: u32, base_vertex: u32) -> Indices {
        let mut game = TestGame::new();
        game.state.primitive = primitive;
        game.state.count = count;
        game.state.base_vertex = base_vertex;
        build(&game.ram, &game.state, None).unwrap()
    }

    fn indexed(game: &mut TestGame, primitive: u32, count: u32, index_type: u32) -> Vec<u32> {
        game.state.primitive = primitive;
        game.state.count = count;
        game.state.indexed = true;
        game.state.index_type = index_type;
        game.state.indices = DATA;
        let built = build(&game.ram, &game.state, None).unwrap();
        built.list.iter().map(|index| index + built.first).collect()
    }

    #[test]
    fn every_primitive_becomes_a_list() {
        assert_eq!(whole(TRIANGLE_FAN, 5, 0).list, [1, 2, 0, 2, 3, 0, 3, 4, 0]);
        assert_eq!(
            whole(QUAD_STRIP, 6, 0).list,
            [0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]
        );
        assert_eq!(whole(TRIANGLE_STRIP, 4, 0).list, [0, 1, 2, 1, 3, 2]);
        assert_eq!(whole(LINE_LOOP, 3, 0).list, [0, 1, 1, 2, 2, 0]);
        assert_eq!(whole(LINE_STRIP, 3, 0).list, [0, 1, 1, 2]);
        assert_eq!(whole(TRIANGLES, 5, 0).list, [0, 1, 2]);
        let rects = whole(RECTS, 3, 0);
        assert!(rects.rects && rects.list == [0, 1, 2]);
    }

    #[test]
    fn the_range_starts_at_the_base_vertex() {
        let quads = whole(QUADS, 9, 10);
        assert_eq!(quads.list, [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]);
        assert_eq!((quads.first, quads.vertex_count), (10, 8));
    }

    #[test]
    fn a_restart_index_cuts_a_strip() {
        let mut game = TestGame::new();
        for (at, index) in [7u16, 8, 9, 0xFFFF, 1, 2, 3].iter().enumerate() {
            game.write(DATA + at as u32 * 2, &index.to_be_bytes());
        }
        let strip = indexed(&mut game, TRIANGLE_STRIP, 7, INDEX_U16);
        assert_eq!(strip, [7, 8, 9, 1, 2, 3]);
    }

    #[test]
    fn index_types_have_their_size_and_byte_order() {
        let mut game = TestGame::new();
        game.write(DATA, &[1, 2, 3, 4]);
        assert_eq!(indexed(&mut game, POINTS, 2, INDEX_U16), [0x0102, 0x0304]);
        assert_eq!(
            indexed(&mut game, POINTS, 2, INDEX_U16_LITTLE),
            [0x0201, 0x0403]
        );
        assert_eq!(indexed(&mut game, POINTS, 1, INDEX_U32), [0x0102_0304]);
        assert_eq!(
            indexed(&mut game, POINTS, 1, INDEX_U32_LITTLE),
            [0x0403_0201]
        );
    }

    #[test]
    fn bad_draws_are_refused_with_a_reason() {
        let mut game = TestGame::new();
        game.state.primitive = 99;
        let error = |game: &TestGame| build(&game.ram, &game.state, None).unwrap_err();
        assert_eq!(error(&game), "unsupported primitive mode 99");
        game.state.primitive = TRIANGLES;
        game.state.indexed = true;
        game.state.index_type = 7;
        assert_eq!(error(&game), "invalid index type");
        game.state.index_type = INDEX_U16;
        game.state.indices = 0x2000_0000;
        assert_eq!(error(&game), "index buffer is not readable");
        game.state.count = MAX_VERTICES + 1;
        assert_eq!(error(&game), "draw has too many vertices");
    }
}
