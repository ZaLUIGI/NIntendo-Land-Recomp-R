//! Shader structures and the fetch shaders built from attribute streams.

use nl_guest::{Fault, NlAccess};

use super::{DATA, Title, Watched};

const SHADER: u32 = DATA;
const PROGRAM: u32 = DATA + 0x100;
const STREAMS: u32 = DATA + 0x200;
const SHADER_BYTES: u32 = 0x20;
const STREAM_BYTES: u32 = 0x20;

/// Location, buffer, offset, format, type, divisor, mask and endian swap.
type Stream = [u32; 8];

const PER_VERTEX: [Stream; 3] = [
    [0, 0, 0x00, 0x811, 0, 0, 0x0001_0203, 3],
    [1, 0, 0x0C, 0x80D, 0, 0, 0x0001_0405, 3],
    [2, 1, 0x14, 0x00A, 0, 0, 0x0302_0100, 0],
];

fn with_streams(streams: &[Stream]) -> Title {
    let mut title = Title::new();
    for (index, stream) in streams.iter().enumerate() {
        title.set_words(STREAMS + index as u32 * STREAM_BYTES, stream);
    }
    title
}

fn init(title: &mut Title, count: u32) -> Result<u32, Fault> {
    title.call(
        "GX2InitFetchShaderEx",
        &[SHADER, PROGRAM, count, STREAMS, 0, 0],
    )
}

fn little_endian(title: &mut Title, address: u32) -> u32 {
    title.game.word(address).swap_bytes()
}

#[test]
fn fetch_shader_size_follows_the_clause_count() {
    for (attributes, size) in [(3, 0x40), (16, 0x110), (17, 304)] {
        let mut title = Title::new();
        let answer = title.call("GX2CalcFetchShaderSizeEx", &[attributes, 0, 0]);
        assert_eq!(answer, Ok(size), "{attributes}");
    }
}

#[test]
fn tessellated_fetch_shader_has_no_size() {
    let mut title = Title::new();
    let answer = title.call("GX2CalcFetchShaderSizeEx", &[3, 1, 0]);
    assert_eq!(answer, Err(Fault));
}

#[test]
fn fetch_shader_program_and_structure_are_written() {
    let mut title = with_streams(&PER_VERTEX);
    title.set_words(SHADER, &[0xA5A5_A5A5; 8]);
    init(&mut title, 3).unwrap();
    let expected = [
        0x0000_0002,
        0x0180_0800,
        0,
        0x8A00_0000,
        0x2C00_A001,
        0x2C0D_1000,
        0x000A_0000,
        0,
        0x1C00_A001,
        0x2796_1001,
        0x000A_000C,
        0,
        0x0C00_A101,
        0x0680_A602,
        0x0008_0014,
        0,
    ];
    let program: [u32; 16] =
        std::array::from_fn(|index| little_endian(&mut title, PROGRAM + index as u32 * 4));
    assert_eq!(program, expected);
    assert_eq!(
        title.words(SHADER),
        [0, 0xA5A5_A500, 0x40, PROGRAM, 3, 0, 0, 0]
    );
}

#[test]
fn packed_normals_are_fetched_as_2_10_10_10() {
    const SIGNED_PACKED_NORMAL: u32 = 0x20B;
    const DATA_2_10_10_10: u32 = 25;
    let mut title = with_streams(&[[0, 0, 0, SIGNED_PACKED_NORMAL, 0, 0, 0x0001_0203, 3]]);
    init(&mut title, 1).unwrap();
    // The format is bits 22 to 27 of the second word of the first fetch.
    let word = little_endian(&mut title, PROGRAM + 0x14);
    assert_eq!(word >> 22 & 0x3F, DATA_2_10_10_10);
}

#[test]
fn fetch_shader_without_attributes_only_returns() {
    let mut title = Title::new();
    init(&mut title, 0).unwrap();
    assert_eq!(little_endian(&mut title, PROGRAM), 0);
    assert_eq!(little_endian(&mut title, PROGRAM + 4), 0x8A00_0000);
    assert_eq!(title.game.word(SHADER + 0x08), 0x10);
    assert_eq!(title.game.word(SHADER + 0x10), 0);
}

#[test]
fn fetch_shader_checks_every_range_before_writing() {
    let cases = [
        (SHADER, SHADER_BYTES, NlAccess::Write),
        (PROGRAM, 0x40, NlAccess::Write),
        (STREAMS, 3 * STREAM_BYTES, NlAccess::Read),
    ];
    for (missing, length, access) in cases {
        let mut title = with_streams(&PER_VERTEX);
        title.set_words(SHADER, &[0xA5A5_A5A5; 8]);
        title.game.bytes(PROGRAM, 0x40).fill(0x5A);
        let mut watched = Watched {
            unmapped: std::iter::once(missing..missing + 0x100).collect(),
            ..Watched::default()
        };
        let arguments = [SHADER, PROGRAM, 3, STREAMS, 0, 0];
        let result = title.call_watched(&mut watched, "GX2InitFetchShaderEx", &arguments);
        assert_eq!(result, Err(Fault));
        let refusal = watched.refusal();
        assert_eq!(
            (refusal.address, refusal.length, refusal.access),
            (missing, length, access)
        );
        assert_eq!(title.words(SHADER), [0xA5A5_A5A5; 8]);
        assert!(title.game.bytes(PROGRAM, 0x40).iter().all(|&b| b == 0x5A));
    }
}

#[test]
fn tessellation_is_refused_before_writing() {
    for (kind, mode) in [(1, 0), (0, 1)] {
        let mut title = with_streams(&PER_VERTEX);
        title.set_words(SHADER, &[0xA5A5_A5A5; 8]);
        let arguments = [SHADER, PROGRAM, 3, STREAMS, kind, mode];
        let result = title.call("GX2InitFetchShaderEx", &arguments);
        assert_eq!(result, Err(Fault), "{kind} {mode}");
        assert_eq!(title.game.word(SHADER), 0xA5A5_A5A5);
    }
}

#[test]
fn shader_bindings_are_kept() {
    let mut title = Title::new();
    title.call("GX2SetVertexShader", &[DATA + 3]).unwrap();
    title.call("GX2SetPixelShader", &[DATA + 0x100]).unwrap();
    title.call("GX2SetFetchShader", &[DATA + 0x200]).unwrap();
    title.state(|state| {
        assert_eq!(state.vertex_shader_address, DATA + 3);
        assert_eq!(state.pixel_shader_address, DATA + 0x100);
        assert_eq!(state.fetch_shader_address, DATA + 0x200);
    });
}

#[test]
fn sampler_slot_past_the_last_keeps_the_others() {
    let mut title = Title::new();
    title.call("GX2SetPixelSampler", &[DATA, 17]).unwrap();
    assert_eq!(
        title.call("GX2SetPixelSampler", &[DATA + 0x100, 18]),
        Err(Fault)
    );
    assert_eq!(title.state(|state| state.pixel_sampler_addresses[17]), DATA);
}

#[test]
fn shader_queries_read_the_resource_word() {
    for (stage, registers, entries) in [
        ("Pixel", 0x2D, 0x5C),
        ("Vertex", 0x2D, 0x5C),
        ("Geometry", 0x2D, 0x5C),
    ] {
        let mut title = Title::new();
        title.game.set_word(DATA, 0xA5B6_5C2D);
        let symbol = format!("GX2Get{stage}ShaderGPRs");
        assert_eq!(title.call(&symbol, &[DATA]), Ok(registers), "{stage}");
        let symbol = format!("GX2Get{stage}ShaderStackEntries");
        assert_eq!(title.call(&symbol, &[DATA]), Ok(entries), "{stage}");
    }
}

#[test]
fn unmapped_shader_is_not_bound() {
    let mut title = Title::new();
    assert_eq!(title.call("GX2SetVertexShader", &[4]), Err(Fault));
    assert_eq!(title.state(|state| state.vertex_shader_address), 0);
}

#[test]
fn each_instance_divisor_takes_its_own_selector() {
    let streams = [5, 7, 7, 5].map(|divisor| [0, 0, 0, 0x80E, 1, divisor, 0x0001_0203, 3]);
    let mut title = with_streams(&streams);
    init(&mut title, 4).unwrap();
    let selectors = [0, 1, 2, 3].map(|fetch| {
        let word = little_endian(&mut title, PROGRAM + 0x10 + fetch * 0x10);
        word >> 24 & 3
    });
    assert_eq!(selectors, [1, 2, 2, 1]);
}

#[test]
fn a_clause_of_more_than_eight_fetches_sets_the_high_count_bit() {
    let streams = [[0, 0, 0, 0x80E, 0, 0, 0x0001_0203, 3]; 9];
    let mut title = with_streams(&streams);
    init(&mut title, 9).unwrap();
    let count = little_endian(&mut title, PROGRAM + 4);
    assert_eq!((count >> 10 & 7, count >> 19 & 1), (0, 1));
}
