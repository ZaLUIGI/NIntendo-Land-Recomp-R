//! Recording display lists and calling them.

use nl_guest::testing::BASE;
use nl_guest::{Fault, NlAccess};

use super::{DATA, LIST, Title, Watched};
use crate::runtime::call_display_list;

const LIST_BYTES: u32 = 0x200;
const OTHER_LIST: u32 = LIST + 0x100;
const INDICES: u32 = DATA;
const SAMPLER: u32 = DATA + 0x200;
const TEXTURE: u32 = DATA + 0x400;
const COPIES: u32 = DATA + 0x800;

fn begin(title: &mut Title, list: u32, capacity: u32) {
    title
        .call("GX2BeginDisplayListEx", &[list, capacity, 0])
        .unwrap();
}

/// Records one call of `command` with `arguments`.
fn record(title: &mut Title, command: u32, arguments: &[u32]) {
    title.game.gpr[3..3 + arguments.len()].copy_from_slice(arguments);
    assert!(title.record(command));
}

fn end(title: &mut Title) -> u32 {
    title.call("GX2EndDisplayList", &[]).unwrap()
}

#[test]
fn begin_tracks_the_buffer() {
    let mut title = Title::new();
    title
        .call("GX2BeginDisplayListEx", &[LIST, LIST_BYTES, 1])
        .unwrap();
    title.state(|state| {
        let list = &state.display_lists[0];
        assert!(list.active && list.profiling);
        assert_eq!(
            [list.address, list.capacity, list.size],
            [LIST, LIST_BYTES, 0]
        );
    });
}

#[test]
fn ending_the_outer_list_clears_it() {
    let mut title = Title::new();
    begin(&mut title, LIST, LIST_BYTES);
    assert_eq!(end(&mut title), 0);
    title.state(|state| {
        let list = &state.display_lists[0];
        assert!(!list.active);
        assert_eq!([list.address, list.capacity, list.size], [0; 3]);
    });
}

#[test]
fn part_of_a_list_replays_only_its_commands() {
    let mut title = Title::new();
    let flush = title.register("GX2Flush");
    begin(&mut title, LIST, LIST_BYTES);
    record(&mut title, flush, &[]);
    record(&mut title, flush, &[]);
    assert_eq!(end(&mut title), 8);
    title.replay(LIST, 4);
    assert_eq!(title.state(|state| state.flush_count), 1);
}

#[test]
fn copied_lists_outlive_their_buffer() {
    let mut title = Title::new();
    let flush = title.register("GX2Flush");
    let mut copied = 0;
    for flushes in [1, 2] {
        begin(&mut title, LIST, 0x100);
        for _ in 0..flushes {
            record(&mut title, flush, &[]);
        }
        let size = end(&mut title);
        title.game.ram.0.copy_within(
            (LIST - BASE) as usize..(LIST - BASE + size) as usize,
            (COPIES - BASE + copied) as usize,
        );
        copied += size;
    }
    begin(&mut title, LIST, 0x100);
    end(&mut title);
    title.replay(COPIES, copied);
    assert_eq!(title.state(|state| state.flush_count), 3);
}

#[test]
fn indices_are_captured_when_the_draw_is_recorded() {
    let mut title = Title::new();
    let draw = title.register("GX2DrawIndexedEx");
    title.set_words(INDICES, &[0x0000_0001, 0x0002_0003]);
    begin(&mut title, LIST, LIST_BYTES);
    record(&mut title, draw, &[0x13, 4, 4, INDICES, 0, 1]);
    let size = end(&mut title);
    title.game.set_word(INDICES, 0xFFFF_0001);
    let (indices, bytes) = title.replay(LIST, size);
    assert_ne!(indices, INDICES);
    assert_eq!(bytes[..4], [0, 0, 0, 1]);
    assert_eq!(title.state(|state| state.draw_count), 1);
}

#[test]
fn recording_a_list_again_retires_its_old_data() {
    const INDEX_COUNT: u32 = 0x8_0000;
    let mut title = Title::new();
    let draw = title.register("GX2DrawIndexedEx");
    title.grow(0x20_0000);
    let mut size = 0;
    for _ in 0..257 {
        begin(&mut title, LIST, LIST_BYTES);
        record(
            &mut title,
            draw,
            &[0x13, INDEX_COUNT, 4, BASE + 0x10_0000, 0, 1],
        );
        size = end(&mut title);
    }
    title.replay(LIST, size);
    assert_eq!(title.state(|state| state.draw_count), 1);
}

#[test]
fn uniforms_are_captured_when_they_are_recorded() {
    let mut title = Title::new();
    let uniforms = title.register("GX2SetVertexUniformReg");
    let values = [0x3F80_0000, 0x4000_0000, 0x4040_0000, 0x4080_0000];
    title.set_words(DATA, &values);
    begin(&mut title, LIST, LIST_BYTES);
    record(&mut title, uniforms, &[28, 4, DATA]);
    let size = end(&mut title);
    title.set_words(DATA, &[0; 4]);
    title.replay(LIST, size);
    title.state(|state| assert_eq!(state.vertex_uniform_registers[28..32], values));
}

#[test]
fn vertex_bindings_are_recorded_and_replayed_apart_from_pixel_ones() {
    let mut title = Title::new();
    let texture = title.register("GX2SetVertexTexture");
    let sampler = title.register("GX2SetVertexSampler");
    title.set_words(SAMPLER, &[0x1292, 0, 0]);
    title.call("GX2SetVertexTexture", &[TEXTURE, 1]).unwrap();
    title.call("GX2SetVertexSampler", &[SAMPLER, 1]).unwrap();
    title.state(|state| {
        assert_eq!(state.vertex_texture_addresses[1], TEXTURE);
        assert_eq!(state.vertex_sampler_addresses[1], SAMPLER);
        assert_eq!(state.pixel_texture_addresses[1], 0);
    });
    begin(&mut title, LIST, 0x100);
    record(&mut title, texture, &[TEXTURE, 2]);
    record(&mut title, sampler, &[SAMPLER, 2]);
    let size = end(&mut title);
    title.state(|state| {
        assert_eq!(state.vertex_texture_addresses[2], 0);
        assert_eq!(state.vertex_sampler_addresses[2], 0);
    });
    title.replay(LIST, size);
    title.state(|state| {
        assert_ne!(state.vertex_texture_addresses[2], 0);
        assert_ne!(state.vertex_sampler_addresses[2], 0);
    });
}

#[test]
fn replayed_data_is_not_overwritten_by_later_lists() {
    let mut title = Title::new();
    let texture = title.register("GX2SetPixelTexture");
    let mut first = (0, Vec::new());
    for (list, unit, image) in [(LIST, 3, 0x1234_5678), (OTHER_LIST, 4, 0x8765_4321)] {
        title.game.set_word(TEXTURE + 0x34, image);
        begin(&mut title, list, 0x100);
        record(&mut title, texture, &[TEXTURE, unit]);
        let size = end(&mut title);
        let replayed = title.replay(list, size);
        if unit == 3 {
            first = replayed;
        } else {
            assert_ne!(replayed.0, first.0);
        }
    }
    assert_ne!(first.0, TEXTURE);
    assert_eq!(first.1[0x34..0x38], 0x1234_5678u32.to_be_bytes());
    assert_eq!(
        title.state(|state| state.pixel_texture_addresses[3]),
        first.0
    );
}

#[test]
fn mapped_bytes_without_a_list_are_accepted() {
    let mut title = Title::new();
    call_display_list(&title.calls.0, &mut title.game.ram, LIST, 0x18, &mut |_| {
        true
    })
    .unwrap();
}

#[test]
fn calling_an_unmapped_list_is_refused() {
    let title = Title::new();
    let mut watched = Watched {
        unmapped: std::iter::once(LIST..LIST + 0x10).collect(),
        ..Watched::default()
    };
    let result = call_display_list(&title.calls.0, &mut watched, LIST, 0x10, &mut |_| true);
    assert_eq!(result, Err(Fault));
    assert_eq!(watched.refusal().access, NlAccess::Read);
}

#[test]
fn recording_captures_structures_and_stack_arguments() {
    let mut title = Title::new();
    let color = title.register("GX2SetColorControlReg");
    let depth = title.register("GX2SetDepthStencilControl");
    let arguments = [1, 0, 3, 1, 1, 1, 3, 4, 2, 5, 7, 1, 6];
    begin(&mut title, LIST, LIST_BYTES);
    title.game.set_word(DATA, 0xCC << 16);
    record(&mut title, color, &[DATA]);
    title.game.set_word(DATA, 0);
    title.game.gpr[1] = SAMPLER;
    title.set_words(SAMPLER + 8, &arguments[8..]);
    record(&mut title, depth, &arguments[..8]);
    title.set_words(SAMPLER + 8, &[0; 5]);
    let size = end(&mut title);
    title.replay(LIST, size);
    title.state(|state| {
        assert_eq!(state.color_control.args[0], 0xCC);
        assert_eq!(state.depth_stencil.args, arguments);
    });
}
