//! Samplers and texture registers.

use nl_guest::{Fault, NlAccess};

use super::{DATA, Title, Watched};

const SAMPLER_BYTES: u32 = 0x0C;
const TEXTURE_BYTES: u32 = 0x9C;
/// Width of a 4x4 RGBA8 texture and the other fields that are not zero.
const SMALL_TEXTURE: [(u32, u32); 11] = [
    (0x00, 1),
    (0x04, 4),
    (0x08, 4),
    (0x0C, 1),
    (0x10, 1),
    (0x14, 0x1A),
    (0x1C, 1),
    (0x30, 2),
    (0x3C, 8),
    (0x78, 1),
    (0x80, 1),
];

/// Runs `symbol` on a sampler whose first word is all ones and returns it.
fn replaced_field(symbol: &str, fields: &[u32]) -> u32 {
    let mut title = Title::new();
    title.game.set_word(DATA, u32::MAX);
    let arguments: Vec<u32> = std::iter::once(DATA)
        .chain(fields.iter().copied())
        .collect();
    title.call(symbol, &arguments).unwrap();
    title.game.word(DATA)
}

fn lod(min: f32, max: f32, bias: f32, before: u32) -> u32 {
    let mut title = Title::new();
    title.game.set_word(DATA + 4, before);
    title.set_floats(&[min, max, bias]);
    title.call("GX2InitSamplerLOD", &[DATA]).unwrap();
    title.game.word(DATA + 4)
}

#[test]
fn sampler_starts_with_the_clamp_and_filter_given() {
    let mut title = Title::new();
    title.set_words(DATA, &[0x5A5A_5A5A; 3]);
    title.call("GX2InitSampler", &[DATA, 2, 1]).unwrap();
    assert_eq!(title.words(DATA), [0x0000_1292, 0x000F_FC00, 0x8000_0000]);
}

#[test]
fn sampler_fields_take_all_three_bits() {
    let mut title = Title::new();
    title.call("GX2InitSampler", &[DATA, 7, 0]).unwrap();
    assert_eq!(title.game.word(DATA), 0x1FF);
    title.call("GX2InitSampler", &[DATA, 0, 7]).unwrap();
    assert_eq!(title.game.word(DATA), 0x7E00);
}

#[test]
fn sampler_setters_replace_only_their_field() {
    let cases: [(&str, &[u32], u32); 5] = [
        ("GX2InitSamplerClamping", &[2, 3, 4], 0xFFFF_FF1A),
        ("GX2InitSamplerXYFilter", &[1, 1, 0], 0xFFC7_93FF),
        ("GX2InitSamplerZMFilter", &[0, 2], 0xFFFC_7FFF),
        ("GX2InitSamplerDepthCompare", &[6], 0xFBFF_FFFF),
        ("GX2InitSamplerBorderType", &[1], 0xFF7F_FFFF),
    ];
    for (symbol, fields, expected) in cases {
        assert_eq!(replaced_field(symbol, fields), expected, "{symbol}");
    }
}

#[test]
fn sampler_levels_of_detail_are_fixed_point() {
    assert_eq!(lod(0.0, 14.0, 0.0, 0x000F_FC00), 0x000E_0000);
    assert_eq!(lod(0.25, 1.5, -1.0, 0), 0xFC01_8010);
}

#[test]
fn unmapped_sampler_is_refused_before_any_write() {
    for (symbol, length) in [
        ("GX2InitSampler", Some(SAMPLER_BYTES)),
        ("GX2InitSamplerClamping", None),
    ] {
        let mut title = Title::new();
        let mut watched = Watched {
            unmapped: std::iter::once(DATA..DATA + 0x100).collect(),
            ..Watched::default()
        };
        let result = title.call_watched(&mut watched, symbol, &[DATA, 2, 2, 2]);
        assert_eq!(result, Err(Fault), "{symbol}");
        let refusal = watched.refusal();
        assert_eq!((refusal.address, refusal.access), (DATA, NlAccess::Write));
        if let Some(length) = length {
            assert_eq!(refusal.length, length, "{symbol}");
        }
    }
}

#[test]
fn texture_registers_are_packed_from_the_surface() {
    let mut title = Title::new();
    for (offset, value) in SMALL_TEXTURE {
        title.game.set_word(DATA + offset, value);
    }
    title.game.set_word(DATA + 0x84, 0x0001_0203);
    title.call("GX2InitTextureRegs", &[DATA]).unwrap();
    assert_eq!(
        title.words(DATA + 0x88),
        [0x0018_0011, 0x6800_0003, 0x0688_8000, 0, 0x8000_00F0]
    );
}

#[test]
fn short_texture_is_refused_before_any_register_write() {
    let mut title = Title::new();
    for (offset, value) in SMALL_TEXTURE {
        title.game.set_word(DATA + offset, value);
    }
    let mut watched = Watched {
        unmapped: std::iter::once(DATA + 0x88..DATA + 0x100).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2InitTextureRegs", &[DATA]);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!(
        (refusal.address, refusal.length, refusal.access),
        (DATA, TEXTURE_BYTES, NlAccess::Write)
    );
}

#[test]
fn smallest_bias_reaches_its_lowest_bit() {
    assert_eq!(lod(0.0, 0.0, 1.0 / 64.0, 0), 0x0010_0000);
}

#[test]
fn the_last_level_counts_every_mip_of_the_view() {
    let mut title = Title::new();
    for (offset, value) in SMALL_TEXTURE {
        title.game.set_word(DATA + offset, value);
    }
    title.game.set_word(DATA + 0x78, 2);
    title.call("GX2InitTextureRegs", &[DATA]).unwrap();
    assert_eq!(title.words::<5>(DATA + 0x88)[3], 1);
}
