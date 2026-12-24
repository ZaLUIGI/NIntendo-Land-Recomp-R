use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, Library};

use crate::{act, boss, libraries, olv, pads, process};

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
