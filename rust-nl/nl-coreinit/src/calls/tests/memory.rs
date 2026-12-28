//! Copying and filling memory, and the data cache.

use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, Module, NlAccess};

use super::world::World;
use crate::calls::memory::RUNTIME_CALLS;

const DATA: u32 = 0x1000_0000;
const UNMAPPED: u32 = 0x1111_0000;

fn with(length: u32) -> World {
    let mut world = World::default();
    world.memory.map(DATA..DATA + length);
    world
}

fn counting(world: &mut World) {
    world.memory.poke(DATA, &[0, 1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn memcpy_copies_and_answers_the_destination() {
    let mut world = with(0x100);
    counting(&mut world);
    assert_eq!(
        world.call("memcpy", &[DATA + 0x20, DATA, 8]),
        Ok(DATA + 0x20)
    );
    assert_eq!(world.memory.peek(DATA + 0x20, 8), [0, 1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn memset_fills_with_the_low_byte() {
    let mut world = with(0x100);
    for symbol in ["memset", "OSBlockSet"] {
        assert_eq!(
            world.call(symbol, &[DATA + 0x30, 0x1234, 4]),
            Ok(DATA + 0x30)
        );
        assert_eq!(
            world.memory.peek(DATA + 0x2F, 6),
            [0, 0x34, 0x34, 0x34, 0x34, 0]
        );
    }
}

#[test]
fn overlapping_moves_keep_the_source_bytes() {
    for symbol in ["memmove", "OSBlockMove"] {
        let mut world = with(8);
        counting(&mut world);
        assert_eq!(world.call(symbol, &[DATA, DATA + 2, 6, 0]), Ok(DATA));
        assert_eq!(world.memory.peek(DATA, 8), [2, 3, 4, 5, 6, 7, 6, 7]);
        counting(&mut world);
        assert_eq!(world.call(symbol, &[DATA + 2, DATA, 6, 1]), Ok(DATA + 2));
        assert_eq!(world.memory.peek(DATA, 8), [0, 1, 0, 1, 2, 3, 4, 5]);
    }
}

#[test]
fn copies_and_fills_run_over_adjacent_mappings() {
    let mut world = with(4);
    world.memory.map(DATA + 4..DATA + 8);
    counting(&mut world);
    world.call("OSBlockMove", &[DATA, DATA + 2, 6, 0]).unwrap();
    assert_eq!(world.memory.peek(DATA, 8), [2, 3, 4, 5, 6, 7, 6, 7]);
    world.call("OSBlockSet", &[DATA, 0x55, 8, 0]).unwrap();
    assert_eq!(world.memory.peek(DATA, 8), [0x55; 8]);
}

#[test]
fn empty_copies_and_fills_accept_unmapped_pointers() {
    let mut world = World::default();
    for (symbol, arguments) in [
        ("OSBlockMove", [UNMAPPED, UNMAPPED, 0, 1]),
        ("OSBlockSet", [UNMAPPED, 0xCD, 0, 0]),
        ("DCFlushRangeNoSync", [UNMAPPED, 0, 0, 0]),
    ] {
        assert_eq!(world.call(symbol, &arguments), Ok(UNMAPPED), "{symbol}");
    }
}

#[test]
fn copy_checks_both_ranges_before_writing() {
    let destination = DATA + 0x20;
    for (source_length, destination_length, fault, access) in [
        (8, 4, destination, NlAccess::Write),
        (4, 8, DATA, NlAccess::Read),
    ] {
        let mut world = with(source_length);
        world
            .memory
            .map(destination..destination + destination_length);
        world.set_word(destination, 0xAABB_CCDD);
        let result = world.call("OSBlockMove", &[destination, DATA, 8, 0]);
        assert_eq!(result, Err(Fault));
        let refusal = world.refusal();
        assert_eq!(
            (refusal.address, refusal.length, refusal.access),
            (fault, 8, access)
        );
        assert_eq!(world.word(destination), 0xAABB_CCDD);
    }
}

#[test]
fn fill_needs_the_whole_range_writable() {
    for read_only_rest in [false, true] {
        let mut world = with(4);
        if read_only_rest {
            world.memory.map_read_only(DATA + 4..DATA + 8);
        }
        world.set_word(DATA, 0xAABB_CCDD);
        assert_eq!(world.call("OSBlockSet", &[DATA, 0xAB, 8, 0]), Err(Fault));
        let refusal = world.refusal();
        assert_eq!(
            (refusal.address, refusal.length, refusal.access),
            (DATA, 8, NlAccess::Write)
        );
        assert_eq!(world.word(DATA), 0xAABB_CCDD);
    }
}

#[test]
fn zeroing_clears_only_the_range() {
    let mut world = with(8);
    world.memory.poke(DATA, &[0xFF; 8]);
    world.call("DCZeroRange", &[DATA + 2, 4]).unwrap();
    assert_eq!(
        world.memory.peek(DATA, 8),
        [0xFF, 0xFF, 0, 0, 0, 0, 0xFF, 0xFF]
    );
}

#[test]
fn cache_calls_only_read_their_range() {
    for symbol in [
        "DCFlushRange",
        "DCFlushRangeNoSync",
        "DCStoreRange",
        "DCStoreRangeNoSync",
        "DCInvalidateRange",
    ] {
        let mut world = World::default();
        world.memory.map_read_only(DATA..DATA + 4);
        world.set_word(DATA, 0x1122_3344);
        assert_eq!(world.call(symbol, &[DATA, 4]), Ok(DATA), "{symbol}");
        assert_eq!(world.word(DATA), 0x1122_3344);
        assert_eq!(world.call(symbol, &[DATA, 8]), Err(Fault), "{symbol}");
        let refusal = world.refusal();
        assert_eq!(
            (refusal.address, refusal.length, refusal.access),
            (DATA, 8, NlAccess::Read)
        );
    }
}

#[test]
fn only_the_window_under_the_locked_cache_is_not_cached() {
    let mut world = World::default();
    for (address, length, valid) in [
        (0x3E68_2B00, 0x40, 1),
        (0xE7FF_FFE0, 0x40, 0),
        (0xEC00_0001, 0x20, 1),
    ] {
        let answer = world.call("OSIsAddressRangeDCValid", &[address, length]);
        assert_eq!(answer, Ok(valid), "{address:#010x}");
    }
}

#[test]
fn a_long_run_of_a_compressed_block_is_copied_whole() {
    let mut game = Game::default();
    let mut runtime = Module::<()>::new("runtime", RUNTIME_CALLS);
    let (source, target) = (BASE, BASE + 0x1000);
    // Two literals, a back-reference with its length in a third byte, a literal.
    let data = [0xD0, b'x', b'y', 0x00, 0x01, 0x10, b'z'];
    game.bytes(source, 8).copy_from_slice(b"Yaz0\0\0\0\x25");
    game.bytes(source + 16, data.len()).copy_from_slice(&data);
    let answer = game.call(&mut runtime, "Yaz0Decompress", &[target, source]);
    assert_eq!(answer, Ok(target));
    assert_eq!(
        game.bytes(target, 37),
        [&b"xy".repeat(18)[..], b"z"].concat()
    );
}
