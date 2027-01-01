mod devices;

use std::cell::Cell;
use std::ffi::c_void;

use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, Guest, Library};
use zlib_rs::{DeflateConfig, adler32::adler32, compress_slice, crc32::crc32};

use crate::format::Field;
use crate::{
    NlControllers, TICKS_PER_SECOND, act, boss, cache, camera, libraries, mptask, olv, pads,
    process, registers, report, unit_heap, zlib,
};

const OUTSIDE: u32 = 4;
unsafe extern "C" fn no_gamepad_motor(_: *mut c_void, _: *const u8, _: u8) {}
unsafe extern "C" fn no_remote_motor(_: *mut c_void, _: u32, _: bool) {}

const NO_CONTROLLERS: NlControllers = NlControllers {
    context: std::ptr::null_mut(),
    read_gamepad: nothing_read,
    has_remote: no_remote,
    read_remote: no_remote_read,
    set_gamepad_motor: no_gamepad_motor,
    set_remote_motor: no_remote_motor,
};

unsafe extern "C" fn no_remote(_: *mut c_void, _: u32) -> bool {
    false
}

unsafe extern "C" fn no_remote_read(_: *mut c_void, _: u32, _: *mut u8) -> bool {
    false
}

unsafe extern "C" fn nothing_read(_: *mut c_void, _: *mut u8) -> bool {
    false
}

unsafe extern "C" fn some_mii(mii: *mut u8) -> bool {
    // SAFETY: the library passes 96 writable bytes.
    unsafe { mii.write_bytes(7, 96) };
    true
}

#[test]
fn no_call_is_listed_twice() {
    let mut names = std::collections::HashSet::new();
    for library in libraries(None, NO_CONTROLLERS) {
        for index in 0..library.len() {
            let name = library.name(index);
            assert!(names.insert((name.module, name.symbol)), "{}", name.symbol);
        }
    }
}

#[test]
fn the_account_counts_its_users() {
    let (mut game, mut account) = (Game::default(), act::library(None));
    let mut call = |symbol| game.call(&mut account, symbol, &[]).unwrap();
    assert_eq!(call("Finalize__Q2_2nn3actFv"), 0xC070_FA80);
    assert_eq!(call("Initialize__Q2_2nn3actFv"), 0);
    assert_eq!(call("Finalize__Q2_2nn3actFv"), 0);
    assert_eq!(call("Finalize__Q2_2nn3actFv"), 0xC070_FA80);
}

#[test]
fn only_the_first_slot_and_the_current_user_have_an_account() {
    let (mut game, mut account) = (Game::default(), act::library(None));
    for (slot, occupied) in [(0, 0), (1, 1), (2, 0), (254, 1), (255, 0)] {
        let mut call = |symbol, arguments: &[u32]| game.call(&mut account, symbol, arguments);
        assert_eq!(call("IsSlotOccupied__Q2_2nn3actFUc", &[slot]), Ok(occupied));
        let id = call("GetPersistentIdEx__Q2_2nn3actFUc", &[slot]);
        assert_eq!(id, Ok(occupied * 0x8000_0001));
        let parental = "GetParentalControlSlotNoEx__Q2_2nn3actFPUcUc";
        let found = call(parental, &[BASE, slot]) == Ok(0);
        assert_eq!(found, occupied == 1);
    }
    assert_eq!(game.bytes(BASE, 1), [1]);
}

#[test]
fn the_console_has_a_transferable_id_of_its_own() {
    let (mut game, mut account) = (Game::default(), act::library(None));
    let symbol = "GetTransferableIdEx__Q2_2nn3actFPULUiUc";
    for (slot, id) in [(1, 0x8000_0001), (255, 0x8000_0000)] {
        assert_eq!(
            game.call(&mut account, symbol, &[BASE, 0x1234, slot]),
            Ok(0)
        );
        assert_eq!((game.word(BASE), game.word(BASE + 4)), (0x1234, id));
    }
    assert_eq!(
        game.call(&mut account, symbol, &[BASE, 0, 2]),
        Ok(0xA071_F480)
    );
    assert_eq!(game.call(&mut account, symbol, &[0, 0, 1]), Ok(0xC071_2C80));
}

#[test]
fn the_mii_comes_from_the_source() {
    let mut game = Game::default();
    let symbol = "GetMii__Q2_2nn3actFP12FFLStoreData";
    assert_eq!(
        game.call(&mut act::library(None), symbol, &[BASE]),
        Ok(0xA071_F480)
    );
    let mut account = act::library(Some(some_mii));
    assert_eq!(game.call(&mut account, symbol, &[0]), Ok(0xC071_2C80));
    assert_eq!(game.call(&mut account, symbol, &[BASE]), Ok(0));
    assert_eq!(
        game.bytes(BASE, 97)[..],
        [[7; 96].as_slice(), &[0]].concat()
    );
    let other = "GetMiiEx__Q2_2nn3actFP12FFLStoreDataUc";
    assert_eq!(game.call(&mut account, other, &[BASE, 2]), Ok(0xA071_F480));
}

#[test]
fn an_offline_task_does_not_run() {
    let (mut game, mut boss) = (Game::default(), boss::library());
    assert_eq!(
        game.call(&mut boss, "Run__Q3_2nn4boss4TaskFb", &[BASE]),
        Ok(0xA022_3A00)
    );
    assert_eq!(
        game.call(&mut boss, "__ct__Q3_2nn4boss4TaskFv", &[BASE]),
        Ok(BASE)
    );
    game.bytes(BASE, 4).fill(0xFF);
    let length = "GetContentLength__Q3_2nn4boss4TaskCFPUi";
    assert_eq!(game.call(&mut boss, length, &[9, BASE]), Ok(0));
    assert_eq!((game.gpr[4], game.word(BASE)), (0, 0));
}

#[test]
fn a_downloaded_post_starts_empty() {
    let (mut game, mut olv) = (Game::default(), olv::library());
    game.bytes(BASE, 0xE000).fill(0xAA);
    let construct = "__ct__Q3_2nn3olv18DownloadedPostDataFv";
    assert_eq!(game.call(&mut olv, construct, &[BASE]), Ok(BASE));
    assert!(game.bytes(BASE, 0xC000).iter().all(|&byte| byte == 0));
    assert_eq!(game.word(BASE + 0xC000), 0x2000_0F00);
    assert!(
        game.bytes(BASE + 0xC004, 0x10)
            .iter()
            .all(|&byte| byte == 0)
    );
    assert_eq!(game.word(BASE + 0xC014), 0xAAAA_AAAA);
}

#[test]
fn a_post_that_does_not_fit_is_left_alone() {
    let (mut game, mut olv) = (Game::default(), olv::library());
    let start = BASE + 0x10000 - 0xC100;
    game.bytes(start, 4).fill(0xAA);
    let construct = "__ct__Q3_2nn3olv18DownloadedPostDataFv";
    assert_eq!(game.call(&mut olv, construct, &[start]), Err(Fault));
    assert_eq!(game.word(start), 0xAAAA_AAAA);
}

#[test]
fn miiverse_remembers_that_it_was_started() {
    let (mut game, mut olv) = (Game::default(), olv::library());
    let mut call = |symbol| game.call(&mut olv, symbol, &[BASE]).unwrap();
    assert_eq!(call("IsInitialized__Q2_2nn3olvFv"), 0);
    call("Initialize__Q2_2nn3olvFPCQ3_2nn3olv15InitializeParam");
    assert_eq!(call("IsInitialized__Q2_2nn3olvFv"), 1);
    call("Finalize__Q2_2nn3olvFv");
    assert_eq!(call("IsInitialized__Q2_2nn3olvFv"), 0);
}

#[test]
fn no_remote_is_found() {
    let (mut game, mut remotes) = (Game::default(), pads::remotes(NO_CONTROLLERS));
    assert_eq!(
        game.call(&mut remotes, "WPADProbe", &[0, BASE]),
        Ok(u32::MAX)
    );
    assert_eq!(game.word(BASE), 253);
    assert_eq!(game.call(&mut remotes, "WPADProbe", &[0, 0]), Ok(u32::MAX));
    assert_eq!(
        game.call(&mut remotes, "KPADReadEx", &[0, 0, 0, BASE]),
        Ok(0)
    );
    assert_eq!(game.word(BASE), -2_i32 as u32);
}

#[test]
fn buffers_for_remotes_must_be_in_memory() {
    let (mut game, mut remotes) = (Game::default(), pads::remotes(NO_CONTROLLERS));
    let mut init = |buffer, count| game.call(&mut remotes, "KPADInitEx", &[buffer, count]);
    assert!(init(BASE, 16).is_ok());
    assert!(init(0, 0).is_ok());
    assert_eq!(init(OUTSIDE, 1), Err(Fault));
    assert_eq!(init(BASE, u32::MAX), Err(Fault));
    let work = "KPADSetMplsWorkarea";
    assert!(game.call(&mut remotes, work, &[BASE]).is_ok());
    assert_eq!(game.call(&mut remotes, work, &[BASE + 0xF000]), Err(Fault));
}

#[test]
fn drift_modes_are_kept_for_each_channel() {
    let mut game = Game::default();
    let (mut remotes, mut gamepad) = (pads::remotes(NO_CONTROLLERS), pads::gamepad(NO_CONTROLLERS));
    let parts: [(&mut dyn Library, _, _, _); 2] = [
        (
            &mut remotes,
            "KPADSetMplsZeroDriftMode",
            "KPADGetMplsZeroDriftMode",
            1,
        ),
        (
            &mut gamepad,
            "VPADSetGyroZeroDriftMode",
            "VPADGetGyroZeroDriftMode",
            3,
        ),
    ];
    for (library, set, get, unknown_channel) in parts {
        game.call(library, set, &[1, 2]).unwrap();
        for (channel, mode) in [(0, 1), (1, 2), (9, unknown_channel)] {
            game.call(library, get, &[channel, BASE]).unwrap();
            assert_eq!(game.word(BASE), mode, "{get} {channel}");
        }
    }
}

#[test]
fn pointer_revision_is_reported_as_a_float() {
    let (mut game, mut remotes) = (Game::default(), pads::remotes(NO_CONTROLLERS));
    for (symbol, answer) in [
        ("KPADIsEnableMplsDpdRevise", -1.0),
        ("KPADEnableMplsDpdRevise", 0.0),
        ("KPADDisableMplsDpdRevise", -1.0),
    ] {
        game.call(&mut remotes, symbol, &[2]).unwrap();
        game.call(&mut remotes, "KPADIsEnableMplsDpdRevise", &[2])
            .unwrap();
        assert_eq!(f64::from_bits(game.fpr[1][0]), answer, "{symbol}");
    }
}

#[test]
fn foreground_callbacks_must_be_code() {
    let (mut game, mut process) = (Game::default(), process::foreground());
    let mut register = |kind, callback| {
        game.call(
            &mut process,
            "ProcUIRegisterCallback",
            &[kind, callback, 0, 0],
        )
    };
    assert!(register(5, BASE).is_ok());
    for (kind, callback) in [(6, BASE), (0, 0), (0, BASE + 2), (0, OUTSIDE)] {
        assert_eq!(register(kind, callback), Err(Fault), "{kind} {callback:#x}");
    }
}

#[test]
fn a_driver_registers_once() {
    let (mut game, mut hardware) = (Game::default(), process::hardware());
    let mut register = |module, driver, interface| {
        game.call(
            &mut hardware,
            "OSDriver_Register",
            &[module, 0, interface, driver],
        )
    };
    assert_eq!(register(1, 1, OUTSIDE), Err(Fault));
    assert_eq!(register(1, 1, BASE), Ok(0));
    assert_eq!(register(2, 1, BASE), Ok(0));
    assert_eq!(register(1, 1, BASE), Err(Fault));
}

#[test]
fn system_titles_are_the_american_ones() {
    let (mut game, mut applications) = (Game::default(), process::applications());
    let symbol = "_SYSGetSystemApplicationTitleId";
    assert_eq!(game.call(&mut applications, symbol, &[4]), Ok(0x0005_0010));
    assert_eq!(game.gpr[4], 0x1004_A100);
    assert_eq!(game.call(&mut applications, symbol, &[12]), Ok(0));
    assert_eq!(game.gpr[4], 0);
    for exit_symbol in [
        "SYSLaunchMenu",
        "SYSRelaunchTitle",
        "_SYSReturnToCallerWithStandardResult",
    ] {
        assert_eq!(game.call(&mut applications, exit_symbol, &[0]), Ok(0));
    }
}

#[test]
fn camera_frames_come_back_black_one_after_the_other() {
    let (mut game, mut camera) = (Game::default(), camera::library());
    let (info, target, work, surface) = (BASE, BASE + 0x40, BASE + 0x100, BASE + 0x1000);
    for (offset, value) in [(0x0C, 0x2C0), (0x10, work), (0x14, 0x0200_0000)] {
        game.set_word(info + offset, value);
    }
    game.set_word(target, 0x300);
    game.set_word(target + 4, surface);
    let submit = "CAMSubmitTargetSurface";
    assert_eq!(
        game.call(&mut camera, submit, &[1, target]),
        Ok(-8_i32 as u32)
    );
    assert_eq!(game.call(&mut camera, "CAMInit", &[0, info, 0]), Ok(1));
    for _ in 0..8 {
        assert_eq!(game.call(&mut camera, submit, &[1, target]), Ok(0));
    }
    assert_eq!(
        game.call(&mut camera, submit, &[1, target]),
        Ok(-5_i32 as u32)
    );
    assert!(game.clock.alarms.is_empty());

    assert_eq!(game.call(&mut camera, "CAMOpen", &[1]), Ok(0));
    let frame = TICKS_PER_SECOND / 30;
    let due: Vec<_> = game.clock.alarms.iter().map(|alarm| alarm.1).collect();
    assert_eq!(due, (1..=8).map(|count| count * frame).collect::<Vec<_>>());
    assert_eq!(game.word(surface), 0x1010_1010);
    assert_eq!(game.word(surface + 0x200), 0x8080_8080);
    assert_eq!((game.word(work + 4), game.word(work + 8)), (surface, 0x300));

    assert_eq!(
        game.call(&mut camera, submit, &[1, target]),
        Ok(-5_i32 as u32)
    );
    game.clock.ticks = frame;
    assert_eq!(game.call(&mut camera, submit, &[1, target]), Ok(0));
    assert_eq!(game.call(&mut camera, "CAMClose", &[1]), Ok(0));
    assert!(game.clock.alarms.is_empty());
}

#[test]
fn each_core_hands_out_its_own_cache() {
    let (mut game, mut caches) = (Game::default(), cache::library());
    let base = 0xFFC0_0000;
    assert_eq!(game.call(&mut caches, "LCAlloc", &[0x201]), Ok(base));
    assert_eq!(game.call(&mut caches, "LCAlloc", &[1]), Ok(base + 0x400));
    game.clock.core = 2;
    assert_eq!(
        game.call(&mut caches, "LCAlloc", &[0x4000]),
        Ok(base + 0x8_0000)
    );
    assert_eq!(game.call(&mut caches, "LCAlloc", &[1]), Ok(0));
    game.clock.core = 0;
    for inside in [base + 0x200, base + 4, base + 0x8_0000, 0] {
        game.call(&mut caches, "LCDealloc", &[inside]).unwrap();
    }
    assert_eq!(
        game.call(&mut caches, "LCGetUnallocated", &[]),
        Ok(0x4000 - 0x600)
    );
    game.call(&mut caches, "LCDealloc", &[base]).unwrap();
    assert_eq!(game.call(&mut caches, "LCAlloc", &[0x400]), Ok(base));
    assert_eq!(
        game.call(&mut caches, "LCAlloc", &[0x600]),
        Ok(base + 0x600)
    );
    assert_eq!(game.call(&mut caches, "LCGetMaxSize", &[]), Ok(0x4000));
    assert_eq!(game.call(&mut caches, "LCAlloc", &[0]), Ok(0));
    assert_eq!(game.call(&mut caches, "LCAlloc", &[0x4001]), Ok(0));
    assert_eq!(game.call(&mut caches, "LCEnableDMA", &[]), Ok(1));
    assert_eq!(game.call(&mut caches, "LCWaitDMAQueue", &[1]), Ok(0));
    assert_eq!(game.call(&mut caches, "LCDisableDMA", &[]), Ok(1));

    // DMA copies whole 32-byte blocks both ways, and count 0 copies 128 blocks.
    let (src, dst) = (BASE, BASE + 0x2000);
    for offset in 0..0x1000u32 {
        game.bytes(src + offset, 1)[0] = offset.wrapping_mul(7) as u8;
    }
    game.call(&mut caches, "LCLoadDMABlocks", &[dst, src, 2])
        .unwrap();
    let src_64 = game.bytes(src, 64).to_vec();
    assert_eq!(game.bytes(dst, 64), src_64.as_slice());
    assert_eq!(game.bytes(dst + 64, 1)[0], 0);
    game.call(&mut caches, "LCStoreDMABlocks", &[BASE + 0x4000, dst, 1])
        .unwrap();
    let dst_32 = game.bytes(dst, 32).to_vec();
    assert_eq!(game.bytes(BASE + 0x4000, 32), dst_32.as_slice());
    assert_eq!(game.bytes(BASE + 0x4020, 4), [0; 4]);
    game.call(&mut caches, "LCLoadDMABlocks", &[dst, src, 0])
        .unwrap();
    let last = game.bytes(src + 0xFFF, 1)[0];
    assert_eq!(game.bytes(dst + 0xFFF, 1)[0], last);
    assert_eq!(game.bytes(dst + 0x1000, 1)[0], 0);
    assert_eq!(
        game.call(&mut caches, "LCLoadDMABlocks", &[dst, 0x7000_0000, 1]),
        Err(Fault)
    );
}

#[test]
fn numbers_print_as_in_c() {
    let real = |field: &str, kind, value| {
        let mut parsed = Field::default();
        assert!(field.bytes().all(|character| parsed.accept(character)));
        String::from_utf8(parsed.real(kind, value)).unwrap()
    };
    assert_eq!(real("", b'f', -1.5), "-1.500000");
    assert_eq!(real("08.2", b'f', -1.5), "-0001.50");
    assert_eq!(real("+.0", b'f', 2.0), "+2");
    assert_eq!(real(".3", b'e', 12345.0), "1.234e+04");
    assert_eq!(real("", b'E', 0.0), "0.000000E+00");
    assert_eq!(real("", b'g', 0.0001), "0.0001");
    assert_eq!(real("", b'g', 1e6), "1e+06");
    assert_eq!(real("", b'g', 100_000.0), "100000");
    assert_eq!(real(".3", b'g', 9.996), "10");
    assert_eq!(real("#.3", b'g', 1.0), "1.00");
    assert_eq!(real("06", b'f', f64::INFINITY), "   inf");

    let integer = |field: &str, kind, value| {
        let mut parsed = Field::default();
        assert!(field.bytes().all(|character| parsed.accept(character)));
        String::from_utf8(parsed.unsigned(kind, value)).unwrap()
    };
    assert_eq!(integer("#010", b'x', 0xAB), "0x000000ab");
    assert_eq!(integer("-6", b'u', 42), "42    ");
    assert_eq!(integer("8.4", b'X', 0xAB), "    00AB");
    assert_eq!(integer("#", b'o', 8), "010");
    assert_eq!(integer(".0", b'u', 0), "");
}

#[test]
fn a_message_takes_its_arguments_from_where_the_abi_puts_them() {
    let mut game = Game::default();
    let (format, name, stack) = (BASE, BASE + 0x100, BASE + 0x200);
    game.text(name, "Mii");
    game.text(format, "%s %d %04X %.2f %llu %c%% %u %u");
    game.gpr[1] = stack;
    game.gpr[3..11].copy_from_slice(&[format, name, -5_i32 as u32, 0xAB, 1, 2, 0x7A, 7]);
    game.set_word(stack + 8, 9);
    game.fpr[1][0] = 1.5_f64.to_bits();
    assert_eq!(
        message(&mut game).unwrap(),
        "Mii -5 00AB 1.50 4294967298 z% 7 9"
    );

    game.text(format, "[%*d|%-*s|%.*s]%");
    game.gpr[4..10].copy_from_slice(&[4, 7, 5, name, 2, name]);
    assert_eq!(message(&mut game).unwrap(), "[   7|Mii  |Mi]%");

    game.text(format, "%s");
    game.gpr[4] = OUTSIDE;
    assert_eq!(message(&mut game).unwrap(), "");
}

fn message(game: &mut Game) -> Result<String, Fault> {
    let guest = Guest {
        gpr: &mut game.gpr,
        fpr: &mut game.fpr,
        lr: game.lr,
        memory: &mut game.ram,
        console: &mut game.clock,
    };
    report::formatted(&guest, 0).map(|text| String::from_utf8(text).unwrap())
}

#[test]
fn a_panic_stops_the_title() {
    let mut game = Game::default();
    game.text(BASE, "file.cpp");
    game.gpr[1] = BASE + 0x100;
    let stopped = game.call(&mut report::library(), "OSPanic", &[BASE, 1, BASE]);
    assert_eq!(stopped, Err(Fault));
}

#[test]
fn an_unset_variable_is_empty_and_the_capture_permission_is_kept() {
    let (mut game, mut title) = (Game::default(), process::title());
    game.set_word(BASE, 0x4141_4141);
    game.call(&mut title, "ENVGetEnvironmentVariable", &[OUTSIDE, BASE, 4])
        .unwrap();
    assert_eq!(game.word(BASE), 0x0041_4141);
    let mut allow = |allowed| game.call(&mut title, "OSSetScreenCapturePermission", &[allowed]);
    assert_eq!(allow(0), Ok(1));
    assert_eq!(allow(1), Ok(0));
}

const STREAM: u32 = BASE;
const VERSION: u32 = BASE + 0x100;
const PACKED: u32 = BASE + 0x200;
const UNPACKED: u32 = BASE + 0x1000;

/// Packs `text` with `packed_bits` and opens a stream for it with `bits`.
fn open_stream(library: &mut dyn Library, text: &[u8], packed_bits: i32, bits: i32) -> Game {
    let mut game = Game::default();
    let mut buffer = [0; 256];
    let config = DeflateConfig {
        window_bits: packed_bits,
        ..DeflateConfig::default()
    };
    let (packed, _) = compress_slice(&mut buffer, text, config);
    game.bytes(PACKED, packed.len()).copy_from_slice(packed);
    game.text(VERSION, "1.2.5");
    let opened = game.call(
        library,
        "inflateInit2_",
        &[STREAM, bits as u32, VERSION, 0x38],
    );
    assert_eq!(opened, Ok(0));
    game.set_word(STREAM, PACKED);
    game.set_word(STREAM + 0x04, packed.len() as u32);
    game.set_word(STREAM + 0x0C, UNPACKED);
    game.set_word(STREAM + 0x10, 8);
    game
}

#[test]
fn a_stream_unpacks_in_pieces() {
    let text = b"black black black black black black";
    let checksums = [
        (15, 15, adler32(1, text)),
        (31, 47, crc32(0, text)),
        (-15, -15, 0),
    ];
    for (packed_bits, bits, checksum) in checksums {
        let mut library = zlib::library();
        let mut game = open_stream(&mut library, text, packed_bits, bits);
        assert_eq!(game.call(&mut library, "inflate", &[STREAM, 0]), Ok(0));
        assert_eq!(game.word(STREAM + 0x14), 8);
        assert_eq!(game.word(STREAM + 0x0C), UNPACKED + 8);

        game.set_word(STREAM + 0x10, 0x100);
        assert_eq!(game.call(&mut library, "inflate", &[STREAM, 4]), Ok(1));
        assert_eq!(game.word(STREAM + 0x04), 0);
        assert_eq!(game.word(STREAM + 0x14), text.len() as u32);
        assert_eq!(game.word(STREAM + 0x30), checksum);
        assert_eq!(game.bytes(UNPACKED, text.len()), text);

        assert_eq!(game.call(&mut library, "inflateEnd", &[STREAM]), Ok(0));
        let closed_twice = game.call(&mut library, "inflateEnd", &[STREAM]);
        assert_eq!(closed_twice, Ok(-2_i32 as u32));
    }
}

#[test]
fn bad_streams_are_refused() {
    let mut library = zlib::library();
    let mut game = open_stream(&mut library, b"text", 15, 15);
    game.set_word(PACKED, 0xFFFF_FFFF);
    let damaged = game.call(&mut library, "inflate", &[STREAM, 0]);
    assert_eq!(damaged, Ok(-3_i32 as u32));
    for (bits, size, result) in [(48, 0x38, -2_i32), (7, 0x38, -2), (15, 0x34, -6)] {
        let refused = game.call(
            &mut library,
            "inflateInit2_",
            &[STREAM, bits, VERSION, size],
        );
        assert_eq!(refused, Ok(result as u32));
    }
}

const READ: &str = "__OSReadRegister32Ex";
const WRITE: &str = "__OSWriteRegister32Ex";
const SERIAL: u32 = 6;
const VIDEO: u32 = 3;

#[test]
fn polled_channels_report_no_response() {
    let (mut game, mut registers) = (Game::default(), registers::library());
    let (poll, status) = (12, 14);
    let mut write = |game: &mut Game, register, value| {
        game.call(&mut registers, WRITE, &[SERIAL, register, value])
            .unwrap();
        game.call(&mut registers, READ, &[SERIAL, status]).unwrap()
    };
    assert_eq!(write(&mut game, poll, 0b1010_0000), 0x0800_0800);
    assert_eq!(write(&mut game, status, 0x0800_0000), 0x0000_0800);
    assert_eq!(write(&mut game, status, 0x0008_0800), 0);
    game.clock.ticks = 248_625_000 / 60;
    assert_eq!(write(&mut game, status, 0), 0x0800_0800);
    assert_eq!(write(&mut game, poll, 0), 0x0800_0800);
    assert_eq!(write(&mut game, status, 0x0800_0800), 0);
    game.clock.ticks *= 2;
    assert_eq!(write(&mut game, status, 0), 0);
}

#[test]
fn serial_registers_keep_only_their_own_bits() {
    let kept = [
        (0, 0xFF12_3456, 0x0012_3456),
        (3, 0x00AB_CDEF, 0x00AB_CDEF),
        (1, 1, 0),
        (12, 0x80, 0x80),
        (13, 0xC000_0000, 0x4000_0000),
    ];
    let (mut game, mut registers) = (Game::default(), registers::library());
    for (register, written, read) in kept {
        game.call(&mut registers, WRITE, &[SERIAL, register, written])
            .unwrap();
        let value = game.call(&mut registers, READ, &[SERIAL, register]);
        assert_eq!(value, Ok(read), "register {register}");
    }
}

#[test]
fn the_video_window_and_direct_access_see_the_same_register() {
    let (mut game, mut registers) = (Game::default(), registers::library());
    let (data, index, control) = (0, 2, 3);
    for (register, value) in [(control, 1), (index, 5), (data, 0xABCD_1234)] {
        game.call(&mut registers, WRITE, &[VIDEO, register, value])
            .unwrap();
    }
    let direct = game.call(&mut registers, "OSReadRegister16", &[0, 10]);
    assert_eq!(direct, Ok(0x1234));
    let neighbour = game.call(&mut registers, "OSReadRegister16", &[0, 12]);
    assert_eq!(neighbour, Ok(0));
    game.call(&mut registers, "OSWriteRegister16", &[0x1_4321, 0, 10])
        .unwrap();
    for (register, value) in [(data, 0x4321), (index, 5), (control, 1)] {
        let read = game.call(&mut registers, READ, &[VIDEO, register]);
        assert_eq!(read, Ok(value));
    }
    game.call(&mut registers, WRITE, &[VIDEO, index, 64])
        .unwrap();
    let outside = game.call(&mut registers, READ, &[VIDEO, data]);
    assert_eq!(outside, Err(Fault));
}

#[test]
fn unknown_registers_stop_the_title() {
    let refused: [(&str, &[u32]); 9] = [
        (READ, &[9, 0]),
        (WRITE, &[9, 0, 0]),
        (READ, &[SERIAL, 15]),
        (WRITE, &[SERIAL, 13, 1]),
        (READ, &[VIDEO, 0]),
        (READ, &[VIDEO, 1]),
        ("OSReadRegister16", &[0, 3]),
        ("OSReadRegister16", &[1, 0]),
        ("OSWriteRegister16", &[1, 0, 0x80]),
    ];
    let (mut game, mut registers) = (Game::default(), registers::library());
    for (symbol, arguments) in refused {
        let result = game.call(&mut registers, symbol, arguments);
        assert_eq!(result, Err(Fault), "{symbol} {arguments:?}");
    }
}

unsafe extern "C" fn buttons(held: *mut c_void, status: *mut u8) -> bool {
    // SAFETY: the test passes a cell that outlives the library, and the
    // library passes a whole status.
    unsafe {
        let held = &*held.cast::<Cell<u32>>();
        status.cast::<[u8; 4]>().write(held.get().to_be_bytes());
    }
    true
}

#[test]
fn a_reading_tells_what_was_pressed_and_released() {
    let held = Cell::new(0x8000);
    let mut gamepad = pads::gamepad(NlControllers {
        context: (&raw const held).cast_mut().cast(),
        read_gamepad: buttons,
        ..NO_CONTROLLERS
    });
    let mut game = Game::default();
    let error = BASE + 0x100;
    let mut read = |now| {
        held.set(now);
        let samples = game.call(&mut gamepad, "VPADRead", &[0, BASE, 1, error]);
        assert_eq!((samples, game.word(error)), (Ok(1), 0));
        [0, 4, 8].map(|offset| game.word(BASE + offset))
    };
    assert_eq!(read(0x8000), [0x8000, 0x8000, 0]);
    assert_eq!(read(0x8001), [0x8001, 1, 0]);
    assert_eq!(read(1), [1, 0, 0x8000]);
}

unsafe extern "C" fn second_remote(_: *mut c_void, remote: u32) -> bool {
    remote == 1
}

unsafe extern "C" fn second_remote_buttons(
    held: *mut c_void,
    remote: u32,
    status: *mut u8,
) -> bool {
    // SAFETY: as for the GamePad.
    remote == 1 && unsafe { buttons(held, status) }
}

#[test]
fn a_connected_remote_is_found_and_read() {
    let held = Cell::new(0x800);
    let mut remotes = pads::remotes(NlControllers {
        context: (&raw const held).cast_mut().cast(),
        has_remote: second_remote,
        read_remote: second_remote_buttons,
        ..NO_CONTROLLERS
    });
    let mut game = Game::default();
    let error = BASE + 0x100;
    assert_eq!(game.call(&mut remotes, "WPADProbe", &[1, error]), Ok(0));
    assert_eq!(game.word(error), 0);
    let battery = game.call(&mut remotes, "WPADGetBatteryLevel", &[1]);
    assert_eq!(battery, Ok(4));

    let mut read = |now| {
        held.set(now);
        let samples = game.call(&mut remotes, "KPADReadEx", &[1, BASE, 1, error]);
        assert_eq!((samples, game.word(error)), (Ok(1), 0));
        [0, 4, 8].map(|offset| game.word(BASE + offset))
    };
    assert_eq!(read(0x800), [0x800, 0x800, 0]);
    assert_eq!(read(0x100), [0x100, 0x100, 0x800]);

    let missing = game.call(&mut remotes, "KPADReadEx", &[0, BASE, 1, error]);
    assert_eq!((missing, game.word(error)), (Ok(0), -2_i32 as u32));
}

unsafe extern "C" fn counted_reads(reads: *mut c_void, remote: u32, status: *mut u8) -> bool {
    // SAFETY: the tests pass a cell for the context and room for a status.
    unsafe {
        let reads = &*reads.cast::<Cell<u32>>();
        reads.set(reads.get() + 1);
        status.cast::<[u8; 4]>().write(reads.get().to_be_bytes());
    }
    remote == 1
}

#[test]
fn a_remote_gives_its_newest_sample_first_and_200_a_second() {
    let reads = Cell::new(0);
    let mut remotes = pads::remotes(NlControllers {
        context: (&raw const reads).cast_mut().cast(),
        has_remote: second_remote,
        read_remote: counted_reads,
        ..NO_CONTROLLERS
    });
    let mut game = Game::default();
    let mut read = |room| game.call(&mut remotes, "KPADReadEx", &[1, BASE, room, 0]);
    assert_eq!([read(16), read(16), read(16)], [Ok(3), Ok(3), Ok(4)]);
    let newest_first = [0, 1, 2, 3].map(|sample| game.word(BASE + 0xF0 * sample));
    assert_eq!(newest_first, [10, 9, 8, 7]);
    let pressed = [0, 1, 2, 3].map(|sample| game.word(BASE + 0xF0 * sample + 4));
    assert_eq!(pressed, newest_first.map(|held| held & !6));
}

unsafe extern "C" fn read_in_format(format: *mut c_void, _: u32, status: *mut u8) -> bool {
    // SAFETY: the tests pass a cell for the context and room for a status.
    unsafe {
        let format = &*format.cast::<Cell<u8>>();
        status.add(0x5F).write(format.get());
    }
    true
}

#[test]
fn a_remote_has_a_gyro_and_the_nunchuk_it_reads() {
    let format = Cell::new(5);
    let mut remotes = pads::remotes(NlControllers {
        context: (&raw const format).cast_mut().cast(),
        has_remote: second_remote,
        read_remote: read_in_format,
        ..NO_CONTROLLERS
    });
    let mut game = Game::default();
    let callback = 0x0200_0000;
    let mut ask = |remote| {
        let found = game.call(
            &mut remotes,
            "WPADIsMplsAttached",
            &[remote, BASE, callback],
        );
        (found, game.word(BASE), game.clock.callbacks.len())
    };
    assert_eq!(ask(0), (Ok(u32::MAX), 0, 0));
    assert_eq!(ask(1), (Ok(0), 1, 1));
    assert_eq!(game.clock.callbacks, [(callback, 1, true)]);

    let mut kind_after = |symbol, read_format| {
        format.set(read_format);
        game.call(&mut remotes, symbol, &[1, 5]).unwrap();
        game.call(&mut remotes, "KPADReadEx", &[1, BASE, 1, 0])
            .unwrap();
        let read = game.bytes(BASE, 0xF0)[0x5C];
        game.call(&mut remotes, "WPADProbe", &[1, BASE]).unwrap();
        assert_eq!(game.word(BASE), read.into());
        read
    };
    assert_eq!(kind_after("KPADEnableMpls", 5), 6);
    assert_eq!(kind_after("KPADEnableMpls", 2), 5);
    assert_eq!(kind_after("KPADDisableMpls", 5), 1);
    assert_eq!(kind_after("KPADDisableMpls", 2), 0);
}

#[test]
fn touch_calibration_scales_to_gamepad_screen() {
    let (mut game, mut gamepad) = (Game::default(), pads::gamepad(NO_CONTROLLERS));
    let (out, raw) = (BASE, BASE + 0x80);
    game.bytes(raw, 8)
        .copy_from_slice(&[0x0F, 0xFF, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00]);
    game.call(&mut gamepad, "VPADGetTPCalibratedPoint", &[0, out, raw])
        .unwrap();
    let x = u16::from_be_bytes([game.bytes(out, 2)[0], game.bytes(out, 2)[1]]);
    let y = u16::from_be_bytes([game.bytes(out + 2, 2)[0], game.bytes(out + 2, 2)[1]]);
    assert_eq!((x, y), (1279, 720));
    assert_eq!(game.bytes(out + 4, 4), [0, 1, 0, 0]);

    game.bytes(raw, 4)
        .copy_from_slice(&[0x04, 0x00, 0x0C, 0x00]);
    game.call(&mut gamepad, "VPADGetTPCalibratedPoint", &[0, out, raw])
        .unwrap();
    let x = u16::from_be_bytes([game.bytes(out, 2)[0], game.bytes(out, 2)[1]]);
    let y = u16::from_be_bytes([game.bytes(out + 2, 2)[0], game.bytes(out + 2, 2)[1]]);
    assert_eq!((x, y), (320, 180));
}

#[test]
fn a_missing_gamepad_reads_as_empty() {
    let (mut game, mut gamepad) = (Game::default(), pads::gamepad(NO_CONTROLLERS));
    let error = BASE + 0x100;
    for (index, room, code) in [(0, 1, -2_i32), (1, 1, -2), (2, 1, -2), (0, 0, -1)] {
        let read = game.call(&mut gamepad, "VPADRead", &[index, BASE, room, error]);
        assert_eq!(read, Ok(0));
        assert_eq!(game.word(error), code as u32);
    }
}

#[test]
fn mp_task_queue_runs_and_requeues_tasks() {
    let (mut game, mut mp) = (Game::default(), mptask::library());
    let (queue, slots, task, info) = (BASE, BASE + 0x100, BASE + 0x200, BASE + 0x300);
    game.clock.thread = 0x2000_0000;

    game.call(&mut mp, "MPInitTaskQ", &[queue, slots, 1])
        .unwrap();
    game.call(&mut mp, "MPInitTask", &[task, BASE + 0x400, 0x1234, 24])
        .unwrap();
    assert_eq!(game.call(&mut mp, "MPEnqueTask", &[queue, task]), Ok(1));

    // Resetting an INIT queue must preserve already-enqueued tasks.
    assert_eq!(game.call(&mut mp, "MPResetTaskQ", &[queue]), Ok(0));
    // Waiting on RUN while INIT blocks on the queue until MPStartTaskQ wakes it.
    assert_eq!(game.call(&mut mp, "MPWaitTaskQ", &[queue, 0x12]), Ok(queue));
    assert_eq!(game.clock.blocked, vec![queue]);
    assert_eq!(game.call(&mut mp, "MPStartTaskQ", &[queue]), Ok(1));
    assert_eq!(game.clock.woken, vec![queue]);
    assert_eq!(game.call(&mut mp, "MPWaitTaskQ", &[queue, 0x12]), Ok(1));

    // Running starts the task synchronously without marking the queue DONE yet.
    assert_eq!(
        game.call(&mut mp, "MPRunTasksFromTaskQ", &[queue, 1]),
        Ok(queue)
    );
    assert_eq!(game.clock.started_tasks, vec![(BASE + 0x400, 0x1234)]);
    game.call(&mut mp, "MPGetTaskQInfo", &[queue, info])
        .unwrap();
    assert_eq!((game.word(info), game.word(info + 12)), (0x02, 1));
    assert_eq!(game.word(task + 0x08), 0x04);

    // Waiting for DONE while the task is still running must block.
    assert_eq!(game.call(&mut mp, "MPWaitTaskQ", &[queue, 0x10]), Ok(queue));
    assert_eq!(game.clock.blocked, vec![queue, queue]);

    // Completing the task records its result, marks DONE, and wakes waiters.
    game.clock.task_result = Some(42);
    assert_eq!(
        game.call(&mut mp, "MPRunTasksFromTaskQ", &[queue, 1]),
        Ok(1)
    );
    assert_eq!(game.word(task + 0x08), 0x08);
    assert_eq!(game.word(task + 0x18), 42);
    game.call(&mut mp, "MPGetTaskQInfo", &[queue, info])
        .unwrap();
    assert_eq!((game.word(info), game.word(info + 12)), (0x10, 0));
    assert_eq!(game.clock.woken, vec![queue, queue]);
    assert_eq!(game.call(&mut mp, "MPWaitTaskQ", &[queue, 0x10]), Ok(1));

    // Enqueueing after DONE must clear old slot indices even with capacity 1.
    game.call(&mut mp, "MPInitTask", &[task, BASE + 0x404, 0x5678, 24])
        .unwrap();
    assert_eq!(game.call(&mut mp, "MPEnqueTask", &[queue, task]), Ok(1));
    assert_eq!(game.call(&mut mp, "MPResetTaskQ", &[queue]), Ok(0));
    assert_eq!(
        game.call(&mut mp, "MPRunTasksFromTaskQ", &[queue, 1]),
        Ok(queue)
    );
    assert_eq!(game.clock.started_tasks.len(), 2);
    assert_eq!(game.clock.started_tasks[1], (BASE + 0x404, 0x5678));
    game.clock.task_result = Some(0);
    assert_eq!(
        game.call(&mut mp, "MPRunTasksFromTaskQ", &[queue, 1]),
        Ok(1)
    );

    // Resetting a DONE queue without re-enqueueing clears it back to INIT.
    assert_eq!(game.call(&mut mp, "MPResetTaskQ", &[queue]), Ok(1));
    game.call(&mut mp, "MPGetTaskQInfo", &[queue, info])
        .unwrap();
    assert_eq!((game.word(info), game.word(info + 4)), (0x1, 0));
}

#[test]
fn unit_heap_allocates_frees_and_zeroes_blocks() {
    let (mut game, mut heap_mod) = (Game::default(), unit_heap::library());
    let base = BASE;
    assert_eq!(
        game.call(
            &mut heap_mod,
            "MEMCreateUnitHeapEx",
            &[base, 0x100, 16, 16, 1]
        ),
        Ok(base)
    );
    let initial = game
        .call(&mut heap_mod, "MEMCountFreeBlockForUnitHeap", &[base])
        .unwrap();
    assert!(initial >= 4);

    let first = game
        .call(&mut heap_mod, "MEMAllocFromUnitHeap", &[base])
        .unwrap();
    assert_ne!(first, 0);
    assert_eq!(first % 16, 0);
    assert!(game.bytes(first, 16).iter().all(|&b| b == 0));

    game.bytes(first, 16).fill(0xAB);
    game.call(&mut heap_mod, "MEMFreeToUnitHeap", &[base, first])
        .unwrap();
    assert_eq!(
        game.call(&mut heap_mod, "MEMCountFreeBlockForUnitHeap", &[base]),
        Ok(initial)
    );
    let reused = game
        .call(&mut heap_mod, "MEMAllocFromUnitHeap", &[base])
        .unwrap();
    assert_eq!(reused, first);
    assert!(game.bytes(reused, 16).iter().all(|&b| b == 0));

    game.call(&mut heap_mod, "MEMDestroyUnitHeap", &[base])
        .unwrap();
    assert_eq!(
        game.call(&mut heap_mod, "MEMAllocFromUnitHeap", &[base]),
        Ok(0)
    );
}
