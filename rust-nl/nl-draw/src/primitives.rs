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

pub fn build(
    memory: &dyn Memory,
    draw: &NlDrawState,
    restart: Option<u32>,
) -> Result<Indices, String> {
    if draw.count > MAX_VERTICES {
        return Err("draw has too many vertices".into());
    }
    let mode = draw.primitive;
    let topology = topology(mode).ok_or_else(|| format!("unsupported primitive mode {mode}"))?;
    let mut list = Vec::new();
    if draw.indexed {
        let values = read_indices(memory, draw)?;
        let narrow = matches!(draw.index_type, INDEX_U16 | INDEX_U16_LITTLE);
        let restart = restart.unwrap_or(NO_RESTART) & if narrow { 0xFFFF } else { u32::MAX };
        if matches!(mode, LINE_STRIP | LINE_LOOP | TRIANGLE_STRIP | TRIANGLE_FAN) {
            for run in values.split(|&index| index == restart) {
                append(mode, run, &mut list);
            }
        } else {
            append(mode, &values, &mut list);
        }
    } else {
        let values: Vec<u32> = (0..draw.count).collect();
        append(mode, &values, &mut list);
    }
    for index in &mut list {
        *index = index.wrapping_add(draw.base_vertex);
    }
    let first = list.iter().copied().min().unwrap_or(0);
    let last = list.iter().copied().max().unwrap_or(0);
    for index in &mut list {
        *index -= first;
    }
    Ok(Indices {
        topology,
        rects: mode == RECTS,
        list,
        first,
        vertex_count: (last - first).saturating_add(1),
    })
}

fn topology(mode: u32) -> Option<u8> {
    match mode {
        POINTS => Some(0),
        LINES | LINE_STRIP | LINE_LOOP => Some(1),
        TRIANGLES | TRIANGLE_FAN | TRIANGLE_STRIP | RECTS | QUADS | QUAD_STRIP => Some(2),
        _ => None,
    }
}

fn read_indices(memory: &dyn Memory, draw: &NlDrawState) -> Result<Vec<u32>, String> {
    let size = match draw.index_type {
        INDEX_U16 | INDEX_U16_LITTLE => 2,
        INDEX_U32 | INDEX_U32_LITTLE => 4,
        _ => return Err("invalid index type".into()),
    };
    let length = draw.count as usize * size;
    let bytes = slice_or_read(memory, draw.indices, length, "index buffer")?;
    let (halves, words) = (bytes.as_chunks::<2>().0, bytes.as_chunks::<4>().0);
    Ok(match draw.index_type {
        INDEX_U16 => halves
            .iter()
            .map(|&b| u16::from_be_bytes(b).into())
            .collect(),
        INDEX_U16_LITTLE => halves
            .iter()
            .map(|&b| u16::from_le_bytes(b).into())
            .collect(),
        INDEX_U32 => words.iter().map(|&b| u32::from_be_bytes(b)).collect(),
        _ => words.iter().map(|&b| u32::from_le_bytes(b)).collect(),
    })
}

/// Adds one run of vertices, free of restarts. The rotation of each triangle
/// keeps the winding and the first vertex.
fn append(mode: u32, run: &[u32], list: &mut Vec<u32>) {
    let whole = |size: usize| &run[..run.len() - run.len() % size];
    match mode {
        LINES => list.extend_from_slice(whole(2)),
        TRIANGLES | RECTS => list.extend_from_slice(whole(3)),
        LINE_STRIP | LINE_LOOP => {
            list.extend(run.windows(2).flatten());
            if let (LINE_LOOP, [first, .., last]) = (mode, run) {
                list.extend([last, first]);
            }
        }
        TRIANGLE_STRIP => {
            for (number, corners) in run.windows(3).enumerate() {
                let odd = number & 1;
                list.extend([corners[0], corners[1 + odd], corners[2 - odd]]);
            }
        }
        TRIANGLE_FAN => {
            for edge in run.get(1..).unwrap_or_default().windows(2) {
                list.extend([edge[0], edge[1], run[0]]);
            }
        }
        QUADS => {
            for &[a, b, c, d] in run.as_chunks::<4>().0 {
                list.extend([a, b, c, a, c, d]);
            }
        }
        QUAD_STRIP => {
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
