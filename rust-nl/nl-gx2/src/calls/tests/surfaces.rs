//! Surface layouts and copies, and the colour and depth buffers.

use nl_guest::{Fault, NlAccess};

use super::{DATA, Title, Watched};

const SURFACE_BYTES: u32 = 0x74;
const OTHER_SURFACE: u32 = DATA + 0x100;
const SOURCE: u32 = DATA + 0x1000;
const DESTINATION: u32 = DATA + 0x2000;
const LINEAR_SPECIAL: u32 = 16;
const DEPTH: u32 = DATA;

fn fields(title: &mut Title, structure: u32, fields: &[(u32, u32)]) {
    for &(offset, value) in fields {
        title.game.set_word(structure + offset, value);
    }
}

fn small_surface(title: &mut Title, dimension: u32, depth: u32, format: u32) {
    let surface = [
        (0x00, dimension),
        (0x04, 4),
        (0x08, 4),
        (0x0C, depth),
        (0x10, 1),
        (0x14, format),
        (0x1C, 1),
    ];
    fields(title, DATA, &surface);
}

/// The micro-tiled place of a pixel inside its 8x8 tile.
fn micro_index(x: u32, y: u32) -> u32 {
    (x & 1) | (x & 2) | ((y & 1) << 2) | ((x & 4) << 1) | ((y & 2) << 3) | ((y & 4) << 3)
}

/// Copies a picture whose words name their own place into a tiled surface.
fn copy_words(width: u32, height: u32, format: u32, tile_mode: u32, alignment: u32) -> Title {
    let mut title = Title::new();
    let bytes = width * height * 4;
    for (surface, pixels, tile_mode) in [
        (DATA, SOURCE, LINEAR_SPECIAL),
        (OTHER_SURFACE, DESTINATION, tile_mode),
    ] {
        let linear = tile_mode == LINEAR_SPECIAL;
        let surface_fields = [
            (0x00, 1),
            (0x04, width),
            (0x08, height),
            (0x0C, 1),
            (0x10, 1),
            (0x14, format),
            (0x1C, 1),
            (0x20, bytes),
            (0x24, pixels),
            (0x30, tile_mode),
            (0x38, if linear { 1 } else { alignment }),
            (0x3C, width),
        ];
        fields(&mut title, surface, &surface_fields);
    }
    for y in 0..height {
        for x in 0..width {
            title
                .game
                .set_word(SOURCE + (y * width + x) * 4, y << 16 | x);
        }
    }
    title
        .call("GX2CopySurface", &[DATA, 0, 0, OTHER_SURFACE, 0, 0])
        .unwrap();
    title
}

#[test]
fn small_surface_is_laid_out_in_one_micro_tile() {
    let mut title = Title::new();
    small_surface(&mut title, 1, 1, 0x1A);
    title
        .call("GX2CalcSurfaceSizeAndAlignment", &[DATA])
        .unwrap();
    let word = |title: &mut Title, offset| title.game.word(DATA + offset);
    for (offset, value) in [
        (0x10, 1),
        (0x20, 256),
        (0x28, 0),
        (0x30, 2),
        (0x34, 0),
        (0x38, 256),
        (0x3C, 8),
        (0x40, 0),
    ] {
        assert_eq!(word(&mut title, offset), value, "{offset:#x}");
    }
}

#[test]
fn cube_is_sized_for_six_faces() {
    let mut title = Title::new();
    small_surface(&mut title, 3, 6, 0x1A);
    title
        .call("GX2CalcSurfaceSizeAndAlignment", &[DATA])
        .unwrap();
    for (offset, value) in [(0x20, 1536), (0x30, 2), (0x38, 256), (0x3C, 8)] {
        assert_eq!(title.game.word(DATA + offset), value, "{offset:#x}");
    }
}

#[test]
fn surface_layout_needs_the_whole_structure_writable() {
    let mut title = Title::new();
    small_surface(&mut title, 1, 1, 0x1A);
    let mut watched = Watched {
        unmapped: std::iter::once(DATA + 0x38..DATA + 0x100).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2CalcSurfaceSizeAndAlignment", &[DATA]);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!(
        (refusal.address, refusal.length, refusal.access),
        (DATA, SURFACE_BYTES, NlAccess::Write)
    );
    assert_eq!(title.game.word(DATA + 0x20), 0);
}

#[test]
fn unknown_surface_format_writes_no_size() {
    let mut title = Title::new();
    small_surface(&mut title, 1, 1, 0x24);
    let result = title.call("GX2CalcSurfaceSizeAndAlignment", &[DATA]);
    assert_eq!(result, Err(Fault));
    assert_eq!(title.game.word(DATA + 0x20), 0);
}

#[test]
fn hiz_buffer_is_sized_from_the_depth_buffer() {
    let mut title = Title::new();
    fields(&mut title, DEPTH, &[(0x08, 1024), (0x0C, 3), (0x3C, 1024)]);
    let outputs = DATA + 0x100;
    title
        .call("GX2CalcDepthBufferHiZInfo", &[DEPTH, outputs, outputs + 4])
        .unwrap();
    assert_eq!(title.game.word(DEPTH + 0x84), 0x30000);
    assert_eq!(title.words(outputs), [0x30000, 0x200]);
}

#[test]
fn swizzle_replaces_only_its_byte() {
    let mut title = Title::new();
    title.game.set_word(DATA + 0x34, 0xAABB_CCDD);
    title.call("GX2SetSurfaceSwizzle", &[DATA, 0x5A]).unwrap();
    assert_eq!(title.game.word(DATA + 0x34), 0xAABB_5ADD);
}

#[test]
fn hiz_enable_changes_only_its_bit() {
    let mut title = Title::new();
    title.game.set_word(DEPTH + 0x98, 0xA5A5_A5A5);
    title
        .call("GX2InitDepthBufferHiZEnable", &[DEPTH, u32::MAX])
        .unwrap();
    assert_eq!(title.game.word(DEPTH + 0x98), 0xA5A5_A5A5 | 1 << 25);
    title
        .call("GX2InitDepthBufferHiZEnable", &[DEPTH, 0])
        .unwrap();
    assert_eq!(title.game.word(DEPTH + 0x98), 0xA5A5_A5A5);
}

#[test]
fn clear_values_are_kept_in_the_depth_buffer() {
    let mut title = Title::new();
    title.set_floats(&[0.75]);
    title
        .call("GX2SetClearDepthStencil", &[DEPTH, 0x5A])
        .unwrap();
    assert_eq!(title.words(DEPTH + 0x88), [0.75f32.to_bits(), 0x5A]);
}

#[test]
fn depth_buffer_registers_are_packed_and_bound() {
    let mut title = Title::new();
    let buffer = [
        (0x00, 1),
        (0x04, 1920),
        (0x08, 1080),
        (0x0C, 1),
        (0x10, 1),
        (0x14, 0x80E),
        (0x1C, 4),
        (0x20, 0x7F8000),
        (0x30, 4),
        (0x34, 0xD0100),
        (0x38, 0x800),
        (0x3C, 1920),
        (0x7C, 1),
        (0x80, 0x2D00_0000),
    ];
    fields(&mut title, DEPTH, &buffer);
    title.call("GX2InitDepthBufferRegs", &[DEPTH]).unwrap();
    title.call("GX2SetDepthBuffer", &[DEPTH]).unwrap();
    assert_eq!(
        title.words(DEPTH + 0x90),
        [0x01FD_FCEF, 0, 0x0202_000E, 0xB, 0x86, 0x213C_0000, 0x1E9]
    );
    assert_eq!(title.state(|state| state.depth_buffer_address), DEPTH);
}

#[test]
fn color_registers_follow_the_selected_mip_level() {
    let mut title = Title::new();
    let buffer = [
        (0x00, 1),
        (0x04, 480),
        (0x08, 270),
        (0x0C, 1),
        (0x10, 4),
        (0x14, 0x816),
        (0x1C, 2),
        (0x30, 4),
        (0x34, 0xD0000),
        (0x74, 1),
        (0x7C, 1),
    ];
    fields(&mut title, DATA, &buffer);
    title.call("GX2InitColorBufferRegs", &[DATA]).unwrap();
    assert_eq!(title.words(DATA + 0x88), [0x0008_FC1F, 0x0A00_7458]);
}

#[test]
fn color_registers_of_a_1080p_buffer() {
    let mut title = Title::new();
    let buffer = [
        (0x00, 1),
        (0x04, 1920),
        (0x08, 1080),
        (0x0C, 1),
        (0x10, 1),
        (0x14, 0x19),
        (0x1C, 2),
        (0x20, 0x7F8000),
        (0x30, 4),
        (0x34, 0xD0000),
        (0x38, 0x800),
        (0x3C, 1920),
        (0x7C, 1),
    ];
    fields(&mut title, DATA, &buffer);
    title.call("GX2InitColorBufferRegs", &[DATA]).unwrap();
    assert_eq!(title.words(DATA + 0x88), [0x01FD_FCEF, 0x0802_046C, 0, 0]);
}

#[test]
fn color_registers_of_an_rgba8_buffer() {
    let mut title = Title::new();
    let buffer = [
        (0x00, 1),
        (0x04, 4),
        (0x08, 4),
        (0x0C, 1),
        (0x10, 1),
        (0x14, 0x1A),
        (0x1C, 2),
        (0x20, 256),
        (0x30, 2),
        (0x38, 256),
        (0x3C, 8),
        (0x78, 2),
        (0x7C, 3),
    ];
    fields(&mut title, DATA, &buffer);
    title.call("GX2InitColorBufferRegs", &[DATA]).unwrap();
    assert_eq!(title.words(DATA + 0x88), [0, 0x0800_0268, 0x0000_8002]);
}

#[test]
fn color_buffers_are_bound_by_target() {
    let mut title = Title::new();
    title.call("GX2SetColorBufferRegs", &[DATA, 3]).unwrap();
    title.call("GX2SetColorBuffer", &[DATA, 4]).unwrap();
    title.state(|state| {
        for target in [3, 4] {
            let bound = &state.color_buffers[target];
            assert!(bound.valid);
            assert_eq!(bound.args, [DATA, target as u32]);
        }
    });
}

#[test]
fn copy_into_a_micro_tiled_surface() {
    let mut title = copy_words(16, 8, 0x1A, 2, 0x100);
    for y in 0..8 {
        for x in 0..16 {
            let offset = (x >> 3) * 0x100 + micro_index(x, y) * 4;
            assert_eq!(title.game.word(DESTINATION + offset), y << 16 | x);
        }
    }
}

#[test]
fn copy_into_a_macro_tiled_surface() {
    let mut title = copy_words(32, 16, 0x080E, 4, 0);
    for y in 0..16u32 {
        for x in 0..32 {
            let pipe = ((y >> 3) ^ (x >> 3)) & 1;
            let bank = (((y >> 5) ^ (x >> 3)) & 1) | ((((y >> 4) ^ (x >> 4)) & 1) << 1);
            let total = micro_index(x & 7, y & 7) * 4;
            let offset = ((total & !0xFF) << 3) | (bank << 9) | (pipe << 8) | (total & 0xFF);
            assert_eq!(title.game.word(DESTINATION + offset), y << 16 | x);
        }
    }
}

#[test]
fn copy_keeps_two_byte_pixels() {
    let mut title = Title::new();
    for (surface, pixels, tile_mode, bytes, pitch) in [
        (DATA, SOURCE, LINEAR_SPECIAL, 0x20, 4),
        (OTHER_SURFACE, DESTINATION, 2, 0x100, 16),
    ] {
        let surface_fields = [
            (0x00, 1),
            (0x04, 4),
            (0x08, 4),
            (0x10, 3),
            (0x14, 0x07),
            (0x20, bytes),
            (0x24, pixels),
            (0x30, tile_mode),
            (0x3C, pitch),
        ];
        fields(&mut title, surface, &surface_fields);
    }
    for pixel in 0..16u16 {
        let place = title.game.bytes(SOURCE + u32::from(pixel) * 2, 2);
        place.copy_from_slice(&(pixel + 1).to_be_bytes());
    }
    title
        .call("GX2CopySurface", &[DATA, 0, 0, OTHER_SURFACE, 0, 0])
        .unwrap();
    for y in 0..4u32 {
        for x in 0..4u32 {
            let place = title.game.bytes(DESTINATION + (x | y << 3) * 2, 2);
            assert_eq!(place, (y as u16 * 4 + x as u16 + 1).to_be_bytes());
        }
    }
}
