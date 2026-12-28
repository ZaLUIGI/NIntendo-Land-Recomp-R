//! Time, settings, the standard font, loading modules and dimming.

use nl_guest::{Fault, NlAccess};

use super::world::World;

const DATA: u32 = 0x1000_0000;
const SYSTEM_INFO: u32 = 0x0100_0DA0;
const TICKS_PER_SECOND: u64 = 248_625_000 / 4;
const SETTING_BYTES: u32 = 0x54;
const TYPE_OFFSET: u32 = 0x44;
const SIZE_OFFSET: u32 = 0x4C;
const DATA_OFFSET: u32 = 0x50;

fn with(length: u32) -> World {
    let mut world = World::default();
    world.memory.map(DATA..DATA + length);
    world
}

fn high_and_low(ticks: u64) -> [u32; 2] {
    [(ticks >> 32) as u32, ticks as u32]
}

#[test]
fn system_time_fills_both_registers() {
    let mut world = World::default();
    world.clock.ticks = 0x1_0000_0002;
    for symbol in ["OSGetSystemTime", "OSGetTime"] {
        world.call(symbol, &[]).unwrap();
        assert_eq!(world.gpr[3..5], [1, 2], "{symbol}");
    }
    assert_eq!(world.call("OSGetTick", &[]), Ok(2));
}

#[test]
fn system_info_stays_at_one_address() {
    let mut world = World::default();
    for _ in 0..2 {
        assert_eq!(world.call("OSGetSystemInfo", &[]), Ok(SYSTEM_INFO));
    }
}

#[test]
fn ticks_become_a_calendar_date() {
    let second = TICKS_PER_SECOND;
    let day = 86400 * second;
    let afternoon = 59 * day + 45296 * second + (789_123 * second).div_ceil(1_000_000);
    let cases: [(u64, [i32; 10]); 6] = [
        (0, [0, 0, 0, 1, 0, 2000, 6, 0, 0, 0]),
        (afternoon, [56, 34, 12, 29, 1, 2000, 2, 59, 789, 123]),
        (60 * day, [0, 0, 0, 1, 2, 2000, 3, 60, 0, 0]),
        (366 * day + 3 * second, [3, 0, 0, 1, 0, 2001, 1, 0, 0, 0]),
        (u64::MAX, [59, 59, 23, 31, 11, 1999, 5, 364, 999, 999]),
        (8825 * day, [0, 0, 0, 29, 1, 2024, 4, 59, 0, 0]),
    ];
    for (ticks, expected) in cases {
        let mut world = with(0x100);
        let [high, low] = high_and_low(ticks);
        world
            .call("OSTicksToCalendarTime", &[high, low, DATA])
            .unwrap();
        let fields = world.words::<10>(DATA).map(|word| word as i32);
        assert_eq!(fields, expected, "{ticks}");
    }
}

#[test]
fn calendar_that_does_not_fit_is_not_written() {
    let mut world = with(0x20);
    let result = world.call("OSTicksToCalendarTime", &[0, 0, DATA]);
    assert_eq!(result, Err(Fault));
    assert_eq!(world.word(DATA), 0);
}

#[test]
fn config_reads_english_and_no_network_restriction() {
    let mut world = with(0xAD);
    let parental = DATA + SETTING_BYTES;
    let (language_out, parental_out) = (DATA + 0xA8, DATA + 0xAC);
    world.text(DATA, "cafe.language");
    world.text(parental, "p_acct1.net_communication_on_game");
    for (setting, kind, size, out) in [(DATA, 3, 4, language_out), (parental, 1, 1, parental_out)] {
        world.set_word(setting + TYPE_OFFSET, kind);
        world.set_word(setting + SIZE_OFFSET, size);
        world.set_word(setting + DATA_OFFSET, out);
    }
    world.memory.poke(parental_out, &[0xFF]);
    assert_eq!(world.call("UCOpen", &[]), Ok(1));
    world.call("UCReadSysConfig", &[1, 2, DATA]).unwrap();
    assert_eq!(world.word(language_out), 1);
    assert_eq!(world.memory.peek(parental_out, 1), [0]);
    assert_eq!(world.call("UCClose", &[1]), Ok(0));
}

#[test]
fn shared_font_is_copied_into_the_title() {
    let mut world = World::default();
    world.memory.map(DATA..0x4DFA_0000);
    world.calls.0.borrow_mut().font = b"font".to_vec();
    world.write_heap_headers();
    let arguments = [2, 0, DATA, DATA + 4];
    assert_eq!(world.call("OSGetSharedData", &arguments), Ok(1));
    let [font, size] = world.words(DATA);
    assert!(font != 0);
    assert_eq!(size, 4);
    assert_eq!(world.memory.peek(font, 4), b"font");
}

#[test]
fn allocator_keeps_both_callbacks_and_refuses_a_missing_one() {
    let mut world = World::default();
    let set = "OSDynLoad_SetAllocator";
    assert_eq!(world.call(set, &[0x0200_0100, 0x0200_0200]), Ok(0));
    assert_eq!(world.call(set, &[0, 0x0200_0200]), Ok(0xBAD1_0017));
    let state = world.calls.0.borrow();
    let kept = (state.dynload.alloc, state.dynload.free);
    assert_eq!(kept, (0x0200_0100, 0x0200_0200));
}

#[test]
fn title_modules_are_loaded_and_others_are_not() {
    let mut world = with(0x100);
    let (name, handle, export, address) = (DATA, DATA + 0x20, DATA + 0x30, DATA + 0x80);
    world.text(export, "ErrEulaGetStateErrorViewer__3RplFv");
    let mut handles = Vec::new();
    for module in ["erreula.rpl", "swkbd.rpl"] {
        world.text(name, module);
        assert_eq!(world.call("OSDynLoad_Acquire", &[name, handle]), Ok(0));
        let loaded = world.word(handle);
        let find = [loaded, 0, export, address];
        assert_eq!(world.call("OSDynLoad_FindExport", &find), Ok(0));
        assert!(world.word(address) != 0);
        handles.push(loaded);
    }
    assert!(handles[0] != 0 && handles[0] != handles[1]);
    world.text(name, "xwkbd.rpl");
    let missing = world.call("OSDynLoad_Acquire", &[name, handle]);
    assert_eq!(missing, Ok(0xBAD1_0023));
    assert_eq!(world.word(handle), 0);
}

#[test]
fn screen_dimming_is_reported_on() {
    let mut world = with(0x10);
    world.set_word(DATA + 4, 0xDEAD_BEEF);
    assert_eq!(world.call("IMIsDimEnabled", &[DATA + 4]), Ok(0));
    assert_eq!(world.word(DATA + 4), 1);
    assert_eq!(world.call("IMEnableDim", &[]), Ok(0));
    assert_eq!(world.call("IMIsDimEnabled", &[DATA + 4]), Ok(0));
    assert_eq!(world.word(DATA + 4), 1);
}

#[test]
fn dimming_answer_needs_a_writable_word() {
    for output in [0, 0x0300_0000, DATA] {
        let mut world = World::default();
        world.memory.map_read_only(DATA..DATA + 4);
        assert_eq!(world.call("IMIsDimEnabled", &[output]), Err(Fault));
        let refusal = world.refusal();
        assert_eq!((refusal.address, refusal.access), (output, NlAccess::Write));
    }
}

#[test]
fn home_button_menu_can_be_switched_off_and_on() {
    let mut world = World::default();
    for enabled in [false, true] {
        let answer = world.call("OSEnableHomeButtonMenu", &[u32::from(enabled)]);
        assert_eq!(answer, Ok(1));
        assert_eq!(world.calls.0.borrow().home_button_menu, enabled);
    }
}

#[test]
fn interrupts_answer_what_they_were() {
    let mut world = World::default();
    assert_eq!(world.call("OSIsInterruptEnabled", &[]), Ok(1));
    assert_eq!(world.call("OSDisableInterrupts", &[]), Ok(1));
    assert_eq!(world.call("OSDisableInterrupts", &[]), Ok(0));
    assert_eq!(world.call("OSRestoreInterrupts", &[1]), Ok(0));
    assert_eq!(world.call("OSEnableInterrupts", &[]), Ok(1));
}

#[test]
fn system_info_holds_the_clocks_and_cache_sizes() {
    let mut world = World::default();
    world.memory.map(SYSTEM_INFO..SYSTEM_INFO + 0x20);
    crate::sys::write_system_info(&mut world.memory).unwrap();
    assert_eq!(
        world.words(SYSTEM_INFO),
        [
            248_625_000,
            1_243_125_000,
            0,
            0,
            0x8_0000,
            0x20_0000,
            0x8_0000,
            5
        ]
    );
}

#[test]
fn export_lookup_needs_a_writable_answer() {
    let mut world = with(0x100);
    let (name, handle, export) = (DATA, DATA + 0x20, DATA + 0x30);
    world.text(name, "erreula.rpl");
    world.text(export, "no_such_export");
    world.call("OSDynLoad_Acquire", &[name, handle]).unwrap();
    let find = [world.word(handle), 0, export, 0x40];
    assert_eq!(world.call("OSDynLoad_FindExport", &find), Err(Fault));
}
