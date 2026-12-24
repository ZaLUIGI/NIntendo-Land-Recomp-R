use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, Library};

use crate::{
    TICKS_PER_SECOND, act, boss, cache, camera, libraries, microphone, olv, pads, process,
};

const OUTSIDE: u32 = 4;

unsafe extern "C" fn some_mii(mii: *mut u8) -> bool {
    // SAFETY: the library passes 96 writable bytes.
    unsafe { mii.write_bytes(7, 96) };
    true
}

#[test]
fn no_call_is_listed_twice() {
    let mut names = std::collections::HashSet::new();
    for library in libraries(None) {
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
    let (mut game, mut remotes) = (Game::default(), pads::remotes());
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
    let (mut game, mut remotes) = (Game::default(), pads::remotes());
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
    let (mut remotes, mut gamepad) = (pads::remotes(), pads::gamepad());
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
    let (mut game, mut remotes) = (Game::default(), pads::remotes());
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
fn the_microphone_wraps_and_drops_the_oldest_samples() {
    let (mut game, mut microphone) = (Game::default(), microphone::library());
    let (ring, status, samples) = (BASE, BASE + 0x40, BASE + 0x100);
    game.set_word(ring, 100);
    game.set_word(ring + 4, samples);
    game.bytes(samples, 202).fill(0xFF);
    assert_eq!(
        game.call(&mut microphone, "MICOpen", &[0]),
        Ok(-7_i32 as u32)
    );
    assert_eq!(
        game.call(&mut microphone, "MICInit", &[0, 0, ring, 0]),
        Ok(0)
    );
    assert_eq!(game.call(&mut microphone, "MICOpen", &[0]), Ok(0));
    let mut after = |ticks, consumed| {
        game.clock.ticks = ticks;
        game.call(&mut microphone, "MICSetDataConsumed", &[0, consumed])
            .unwrap();
        game.call(&mut microphone, "MICGetStatus", &[0, status])
            .unwrap();
        (
            game.word(status),
            game.word(status + 4),
            game.word(status + 8),
        )
    };
    assert_eq!(after(TICKS_PER_SECOND.div_ceil(500), 60), (7, 4, 60));
    assert_eq!(after(TICKS_PER_SECOND.div_ceil(250), 0), (7, 68, 60));
    assert_eq!(after(TICKS_PER_SECOND, 0), (7, 99, 1));
    assert!(game.bytes(samples, 200).iter().all(|&byte| byte == 0));
    assert_eq!(game.bytes(samples + 200, 2), [0xFF, 0xFF]);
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
}
