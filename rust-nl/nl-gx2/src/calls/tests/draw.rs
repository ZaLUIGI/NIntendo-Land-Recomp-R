//! Draws, clears and the buffers they read.

use super::{DATA, Title};

const INDICES: u32 = DATA;
const BUFFER: u32 = DATA + 0x1000;
const IMAGE: u32 = DATA + 0x1100;
const DEPTH: u32 = DATA + 0x2000;
const QUADS: u32 = 0x13;
const INDEX_U16: u32 = 4;

/// A 2x2 RGBA8 colour buffer.
fn color_buffer(title: &mut Title) {
    for (offset, value) in [
        (0x04, 2),
        (0x08, 2),
        (0x0C, 1),
        (0x10, 1),
        (0x14, 0x1A),
        (0x20, 16),
        (0x24, IMAGE),
        (0x30, 16),
        (0x3C, 2),
        (0x7C, 1),
    ] {
        title.game.set_word(BUFFER + offset, value);
    }
}

#[test]
fn indexed_draw_is_recorded() {
    let mut title = Title::new();
    title
        .call("GX2DrawIndexedEx", &[QUADS, 4, INDEX_U16, INDICES, 0, 1])
        .unwrap();
    title.state(|state| {
        let draw = &state.last_draw;
        assert!(draw.valid && draw.indexed);
        assert_eq!(
            [
                draw.mode,
                draw.count,
                draw.index_type,
                draw.indices,
                draw.instances
            ],
            [QUADS, 4, INDEX_U16, INDICES, 1]
        );
        assert_eq!(state.draw_count, 1);
    });
}

#[test]
fn attribute_buffer_keeps_its_data_and_stride() {
    let mut title = Title::new();
    title
        .call("GX2SetAttribBuffer", &[2, 0x20, 8, DATA])
        .unwrap();
    title.state(|state| {
        let buffer = &state.attribute_buffers[2];
        assert!(buffer.valid);
        assert_eq!(
            [buffer.address, buffer.size, buffer.stride],
            [DATA, 0x20, 8]
        );
    });
}

#[test]
fn null_texture_unbinds_the_unit() {
    let mut title = Title::new();
    title.call("GX2SetPixelTexture", &[DATA, 3]).unwrap();
    assert_eq!(title.state(|state| state.pixel_texture_addresses[3]), DATA);
    title.call("GX2SetPixelTexture", &[0, 3]).unwrap();
    assert_eq!(title.state(|state| state.pixel_texture_addresses[3]), 0);
}

#[test]
fn uniform_registers_are_copied_from_the_game() {
    let mut title = Title::new();
    let values = [0x3F80_0000, 0x4000_0000, 0x4040_0000, 0x4080_0000];
    title.set_words(DATA, &values);
    title
        .call("GX2SetVertexUniformReg", &[28, 4, DATA])
        .unwrap();
    title.state(|state| {
        assert!(state.vertex_uniforms_valid);
        assert_eq!(state.vertex_uniform_registers[28..32], values);
    });
}

#[test]
fn uniform_block_keeps_its_buffer() {
    let mut title = Title::new();
    title
        .call("GX2SetVertexUniformBlock", &[3, 64, DATA])
        .unwrap();
    title.state(|state| {
        let block = &state.vertex_uniform_blocks[3];
        assert!(block.valid);
        assert_eq!([block.address, block.size], [DATA, 64]);
    });
}

#[test]
fn shader_mode_keeps_the_resource_split() {
    let mut title = Title::new();
    let split = [0, 48, 64, 0, 0, 200, 192];
    title.call("GX2SetShaderModeEx", &split).unwrap();
    title.state(|state| {
        assert!(state.shader_mode.valid);
        assert_eq!(state.shader_mode.args, split);
    });
}

#[test]
fn color_clear_fills_the_buffer_and_is_recorded() {
    let mut title = Title::new();
    color_buffer(&mut title);
    let color = [0.25f32, 0.5, 0.75, 1.0];
    title.set_floats(&color);
    title.call("GX2ClearColor", &[BUFFER]).unwrap();
    title.state(|state| {
        let [red, green, blue, alpha] = color.map(f32::to_bits);
        assert!(state.last_color_clear.valid);
        assert_eq!(
            state.last_color_clear.args,
            [BUFFER, red, green, blue, alpha]
        );
        assert_eq!(state.color_clear_count, 1);
    });
    let pixel = [64, 128, 191, 255];
    assert_eq!(title.game.bytes(IMAGE, 16), pixel.repeat(4));
}

#[test]
fn depth_clear_is_recorded() {
    let mut title = Title::new();
    title.set_floats(&[0.75]);
    title
        .call("GX2ClearDepthStencilEx", &[DEPTH, 0x1A5, 3])
        .unwrap();
    title.state(|state| {
        assert!(state.last_depth_stencil_clear.valid);
        assert_eq!(
            state.last_depth_stencil_clear.args,
            [DEPTH, 0.75f32.to_bits(), 0xA5, 3]
        );
        assert_eq!(state.depth_stencil_clear_count, 1);
    });
}

#[test]
fn clearing_both_buffers_records_both_clears() {
    let mut title = Title::new();
    color_buffer(&mut title);
    let values = [0.125f32, 0.25, 0.5, 1.0, 0.75];
    title.set_floats(&values);
    title
        .call("GX2ClearBuffersEx", &[BUFFER, DEPTH, 0x5A, 3])
        .unwrap();
    title.state(|state| {
        let [red, green, blue, alpha, depth] = values.map(f32::to_bits);
        assert_eq!(
            state.last_color_clear.args,
            [BUFFER, red, green, blue, alpha]
        );
        assert_eq!(state.last_depth_stencil_clear.args, [DEPTH, depth, 0x5A, 3]);
        assert_eq!(
            (state.color_clear_count, state.depth_stencil_clear_count),
            (1, 1)
        );
    });
}
