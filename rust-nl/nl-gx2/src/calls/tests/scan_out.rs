//! The screens' buffers, what is copied to them and the frame they hold.

use nl_guest::testing::BASE;
use nl_guest::{Fault, NlAccess};

use super::{DATA, Title, Watched};
use crate::state::copy_scan_buffer;

const TV_BUFFER: u32 = BASE + 0x1_0000;
const TV_BYTES: u32 = 0x00FD_2000;
const DRC_BYTES: u32 = 0x0032_A000;
const TV_1080P: u32 = 5;
const DRC_MODE: u32 = 1;
const RGBA8: u32 = 0x1A;
const TEXTURE_BYTES: u32 = 0x9C;
const TARGET_TV: u32 = 1;
const TARGET_DRC: u32 = 4;

fn with_buffers() -> Title {
    let mut title = Title::new();
    title.grow((TV_BUFFER - BASE + TV_BYTES) as usize);
    title
}

#[test]
fn scan_size_is_written_with_no_auxiliary_alignment() {
    for (symbol, mode, size) in [
        ("GX2CalcTVSize", TV_1080P, TV_BYTES),
        ("GX2CalcDRCSize", DRC_MODE, DRC_BYTES),
    ] {
        let mut title = Title::new();
        title.set_words(DATA, &[0xAAAA_AAAA, 0xBBBB_BBBB]);
        title
            .call(symbol, &[mode, RGBA8, 2, DATA, DATA + 4])
            .unwrap();
        assert_eq!(title.words(DATA), [size, 0], "{symbol}");
    }
}

#[test]
fn scan_size_checks_both_outputs_first() {
    let mut title = Title::new();
    title.game.set_word(DATA, 0xAAAA_AAAA);
    let mut watched = Watched {
        read_only: std::iter::once(DATA + 4..DATA + 8).collect(),
        ..Watched::default()
    };
    let arguments = [TV_1080P, RGBA8, 2, DATA, DATA + 4];
    let result = title.call_watched(&mut watched, "GX2CalcTVSize", &arguments);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!((refusal.address, refusal.length), (DATA + 4, 4));
    assert_eq!(title.game.word(DATA), 0xAAAA_AAAA);
}

#[test]
fn unsupported_scan_layout_is_named() {
    let mut title = Title::new();
    title.set_words(DATA, &[0xAAAA_AAAA, 0xBBBB_BBBB]);
    let mut watched = Watched::default();
    let arguments = [0, RGBA8, 2, DATA, DATA + 4];
    let result = title.call_watched(&mut watched, "GX2CalcTVSize", &arguments);
    assert_eq!(result, Err(Fault));
    let reason = watched.refusal().reason;
    assert!(
        reason.contains("service=GX2CalcTVSize mode=0 format=26 buffering=2 error=0"),
        "{reason}"
    );
    assert_eq!(title.words(DATA), [0xAAAA_AAAA, 0xBBBB_BBBB]);
}

#[test]
fn scan_buffers_are_kept_with_their_screen_size() {
    let mut title = with_buffers();
    title
        .call("GX2SetTVBuffer", &[TV_BUFFER, TV_BYTES, TV_1080P, RGBA8, 2])
        .unwrap();
    title.state(|state| {
        let scan = &state.tv_scan_buffer;
        assert!(scan.valid);
        assert_eq!(
            [
                scan.address,
                scan.size,
                scan.mode,
                scan.format,
                scan.buffering
            ],
            [TV_BUFFER, TV_BYTES, TV_1080P, RGBA8, 2]
        );
        assert_eq!([scan.width, scan.height], [1920, 1080]);
    });
    title
        .call(
            "GX2SetDRCBuffer",
            &[TV_BUFFER, DRC_BYTES, DRC_MODE, RGBA8, 2],
        )
        .unwrap();
    title.state(|state| {
        let scan = &state.drc_scan_buffer;
        assert!(scan.valid);
        assert_eq!(
            [
                scan.address,
                scan.size,
                scan.mode,
                scan.format,
                scan.buffering
            ],
            [TV_BUFFER, DRC_BYTES, DRC_MODE, RGBA8, 2]
        );
        assert_eq!([scan.width, scan.height, scan.pitch], [854, 480, 864]);
    });
}

#[test]
fn scan_buffer_with_a_hole_is_refused_whole() {
    let mut title = with_buffers();
    let mut watched = Watched {
        unmapped: std::iter::once(TV_BUFFER + 0x1000..TV_BUFFER + 0x2000).collect(),
        ..Watched::default()
    };
    let arguments = [TV_BUFFER, TV_BYTES, TV_1080P, RGBA8, 2];
    let result = title.call_watched(&mut watched, "GX2SetTVBuffer", &arguments);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!((refusal.address, refusal.length), (TV_BUFFER, TV_BYTES));
    assert!(!title.state(|state| state.tv_scan_buffer.valid));
}

#[test]
fn copied_color_buffer_fills_the_tv_scan_buffer() {
    let mut title = with_buffers();
    let (buffer, image) = (DATA, DATA + 0x100);
    let fields = [
        (0x04, 2),
        (0x08, 2),
        (0x0C, 1),
        (0x10, 1),
        (0x14, 0x19),
        (0x20, 16),
        (0x24, image),
        (0x30, 16),
        (0x3C, 2),
        (0x7C, 1),
    ];
    for (offset, value) in fields {
        title.game.set_word(buffer + offset, value);
    }
    title.game.bytes(image, 16).copy_from_slice(&[
        0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255,
    ]);
    title
        .call("GX2SetTVBuffer", &[TV_BUFFER, 0x0012_C000, 1, RGBA8, 1])
        .unwrap();
    title
        .call(
            "GX2SetDRCBuffer",
            &[TV_BUFFER + 0x20_0000, 0x0019_5000, 1, RGBA8, 1],
        )
        .unwrap();
    title
        .call("GX2CopyColorBufferToScanBuffer", &[buffer, TARGET_TV])
        .unwrap();
    let scan = title.state(|state| state.tv_scan_buffer.target());
    let mut frame = vec![0; 640 * 480 * 4];
    assert!(copy_scan_buffer(&title.game.ram, &scan, &mut frame).unwrap());
    let pixel = |x: usize, y: usize| &frame[(y * 640 + x) * 4..][..4];
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(639, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(0, 479), [0, 0, 255, 255]);
    assert_eq!(pixel(639, 479), [255, 255, 255, 255]);
    assert_eq!(title.state(|state| state.scan_copy_count), 1);
    title
        .call("GX2CopyColorBufferToScanBuffer", &[buffer, TARGET_DRC])
        .unwrap();
    title.state(|state| {
        assert_eq!(state.last_scan_copy.args, [buffer, TARGET_DRC]);
        assert_eq!(state.scan_copy_count, 2);
    });
}

#[test]
fn last_frame_describes_the_tv_scan_buffer() {
    let mut title = with_buffers();
    title
        .call("GX2SetTVBuffer", &[TV_BUFFER, TV_BYTES, TV_1080P, RGBA8, 2])
        .unwrap();
    assert_eq!(title.call("GX2GetLastFrame", &[TARGET_TV, DATA]), Ok(1));
    assert_eq!(title.words(DATA), [1, 1920, 1080, 1, 1, RGBA8, 0, 1]);
    assert_eq!(
        title.words(DATA + 0x20),
        [1920 * 1080 * 4, TV_BUFFER, 0, 0, 16]
    );
    assert_eq!(title.game.word(DATA + 0x3C), 1920);
    assert_eq!(title.words(DATA + 0x74), [0, 1, 0, 1, 0x0001_0203]);
    let registers = [
        1 | 239 << 8 | 1919 << 19,
        1079 | 0x1A << 26,
        0x0688_8000,
        0,
        0x8000_00F0,
    ];
    assert_eq!(title.words(DATA + 0x88), registers);
}

#[test]
fn last_frame_describes_the_gamepad_scan_buffer() {
    let mut title = with_buffers();
    title
        .call(
            "GX2SetDRCBuffer",
            &[TV_BUFFER, DRC_BYTES, DRC_MODE, RGBA8, 2],
        )
        .unwrap();
    assert_eq!(title.call("GX2GetLastFrame", &[TARGET_DRC, DATA]), Ok(1));
    assert_eq!(title.words(DATA + 4), [854, 480]);
    assert_eq!(title.words(DATA + 0x20), [864 * 480 * 4, TV_BUFFER]);
    assert_eq!(title.game.word(DATA + 0x3C), 864);
    assert_eq!(title.game.word(DATA + 0x88), 1 | 107 << 8 | 853 << 19);
}

#[test]
fn no_scan_buffer_means_no_last_frame() {
    for target in [TARGET_TV, TARGET_DRC] {
        let mut title = Title::new();
        title.game.bytes(DATA, TEXTURE_BYTES as usize).fill(0xA5);
        assert_eq!(title.call("GX2GetLastFrame", &[target, DATA]), Ok(0));
        let texture = title.game.bytes(DATA, TEXTURE_BYTES as usize);
        assert!(texture.iter().all(|&byte| byte == 0xA5));
    }
}

#[test]
fn last_frame_of_an_unknown_screen_is_refused() {
    let mut title = Title::new();
    let mut watched = Watched::default();
    let result = title.call_watched(&mut watched, "GX2GetLastFrame", &[2, DATA]);
    assert_eq!(result, Err(Fault));
    assert_eq!(watched.refusal().address, 2);
}

#[test]
fn last_frame_needs_room_for_the_whole_texture() {
    let mut title = with_buffers();
    title
        .call("GX2SetTVBuffer", &[TV_BUFFER, TV_BYTES, TV_1080P, RGBA8, 2])
        .unwrap();
    let mut watched = Watched {
        unmapped: std::iter::once(DATA + 0x20..DATA + 0x100).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2GetLastFrame", &[TARGET_TV, DATA]);
    assert_eq!(result, Err(Fault));
    assert_eq!(watched.refusal().access, NlAccess::Write);
    assert_eq!(title.game.word(DATA + 4), 0);
}
