//! The base heaps and the heaps a title makes.

use nl_guest::{Fault, NlAccess};

use super::world::World;

const MEM1_HEAP: u32 = 0xF400_0000;
const MEM2_HEAP: u32 = 0x1052_0000;
const FG_HEAP: u32 = 0xE000_0000;
const MEM1_START: u32 = 0xF400_004C;
const MEM1_END: u32 = 0xF600_0000;
const MEM2_START: u32 = 0x1052_0054;
const MEM2_END: u32 = 0x4DFA_0000;
const FG_START: u32 = 0xE000_004C;
const FG_END: u32 = 0xE280_0000;
const DATA_START_OFFSET: u32 = 0x18;
const DATA_END_OFFSET: u32 = 0x1C;
const FREE_LIST_OFFSET: u32 = 0x40;
const FRAME_HEAP_HEADER: u32 = 0x4C;
const EXPANDED_HEAP_HEADER: u32 = 0x54;
const BLOCK_HEADER: u32 = 0x14;
const BLOCK_TAG_OFFSET: u32 = 0x10;
const FRAME_TAG: u32 = 0x4652_4D48;
const EXPANDED_TAG: u32 = 0x4558_5048;
const FREE_TAG: [u8; 2] = *b"FT";
const USED_TAG: [u8; 2] = *b"UD";
/// A title's own buffer, off by three bytes.
const BUFFER: u32 = 0x1001_0003;
const HANDLE: u32 = 0x1001_0004;

/// The console's heaps with their headers in place.
fn booted() -> World {
    let mut world = World::default();
    world.memory.map(0x1000_0000..MEM2_END);
    world.memory.map(FG_HEAP..FG_END);
    world.memory.map(MEM1_HEAP..MEM1_END);
    world.write_heap_headers();
    world
}

const fn align_up(value: u32, alignment: u32) -> u32 {
    (value + alignment - 1) & !(alignment - 1)
}

#[test]
fn base_heaps_have_their_tags_and_bounds() {
    let world = booted();
    for (heap, tag, start, end) in [
        (MEM1_HEAP, FRAME_TAG, MEM1_START, MEM1_END),
        (MEM2_HEAP, EXPANDED_TAG, MEM2_START, MEM2_END),
        (FG_HEAP, FRAME_TAG, FG_START, FG_END),
    ] {
        assert_eq!(world.word(heap), tag, "{heap:#010x}");
        assert_eq!(world.word(heap + DATA_START_OFFSET), start);
        assert_eq!(world.word(heap + DATA_END_OFFSET), end);
    }
}

#[test]
fn base_heap_handles_are_found_by_their_number() {
    let mut world = booted();
    for (kind, heap) in [(0, MEM1_HEAP), (1, MEM2_HEAP), (8, FG_HEAP)] {
        assert_eq!(world.call("MEMGetBaseHeapHandle", &[kind]), Ok(heap));
    }
    assert_eq!(world.call("MEMGetBaseHeapHandle", &[2]), Err(Fault));
    assert_eq!(world.refusal().reason, "invalid base heap");
}

#[test]
fn frame_heap_gives_from_both_ends() {
    let mut world = booted();
    let head = world.call("MEMAllocFromFrmHeapEx", &[MEM1_HEAP, 3, 16]);
    assert_eq!(head, Ok(align_up(MEM1_START, 16)));
    let tail = world.call("MEMAllocFromFrmHeapEx", &[MEM1_HEAP, 3, -16i32 as u32]);
    assert_eq!(tail, Ok(MEM1_END - 0x10));
    let free = "MEMGetAllocatableSizeForFrmHeapEx";
    let after = align_up(align_up(MEM1_START, 16) + 3, 16);
    assert_eq!(
        world.call(free, &[MEM1_HEAP, 16]),
        Ok(MEM1_END - 0x10 - after)
    );
    let after = align_up(align_up(MEM1_START, 16) + 3, 0x100);
    assert_eq!(
        world.call(free, &[MEM1_HEAP, -0x100i32 as u32]),
        Ok(MEM1_END - 0x10 - after)
    );
}

#[test]
fn alignment_that_is_no_power_of_two_is_refused() {
    let mut world = booted();
    for alignment in [3, i32::MIN as u32] {
        let result = world.call("MEMAllocFromFrmHeapEx", &[MEM1_HEAP, 4, alignment]);
        assert_eq!(result, Err(Fault));
        let reason = world.refusal().reason;
        assert!(reason.contains("alignment"), "{reason}");
    }
}

#[test]
fn expanded_heap_splits_reuses_and_coalesces() {
    let mut world = booted();
    let total = "MEMGetTotalFreeSizeForExpHeap";
    let alloc = "MEMAllocFromExpHeapEx";
    let free = "MEMFreeToExpHeap";
    let initial = world.call(total, &[MEM2_HEAP]).unwrap();
    let first = world.call(alloc, &[MEM2_HEAP, 0x100, 0x20]).unwrap();
    let second = world.call(alloc, &[MEM2_HEAP, 0x80, 0x20]).unwrap();
    world.call(free, &[MEM2_HEAP, first]).unwrap();
    let reused = world.call(alloc, &[MEM2_HEAP, 0x80, 0x20]).unwrap();
    assert_eq!(first, align_up(MEM2_START, 0x20));
    assert_eq!((second, reused), (first + 0x100, first));
    world.call(free, &[MEM2_HEAP, reused]).unwrap();
    world.call(free, &[MEM2_HEAP, second]).unwrap();
    assert_eq!(world.call(total, &[MEM2_HEAP]), Ok(initial));
    assert_eq!(world.call(alloc, &[MEM2_HEAP, initial, 1]), Ok(MEM2_START));
    assert_eq!(world.call(alloc, &[MEM2_HEAP, 1, 1]), Ok(0));
}

#[test]
fn negative_alignment_is_answered_from_the_end() {
    let mut world = booted();
    let skew = world.call("MEMAllocFromExpHeapEx", &[MEM2_HEAP, 1, 1]);
    assert!(skew.is_ok());
    let allocatable = world.call(
        "MEMGetAllocatableSizeForExpHeapEx",
        &[MEM2_HEAP, -0x100i32 as u32],
    );
    assert_eq!(allocatable, Ok(MEM2_END - align_up(MEM2_START + 1, 0x100)));
}

#[test]
fn heap_of_the_wrong_kind_is_refused() {
    let mut world = booted();
    let result = world.call("MEMGetAllocatableSizeForFrmHeapEx", &[MEM2_HEAP, 8]);
    assert_eq!(result, Err(Fault));
    assert_eq!(world.refusal().reason, "invalid frame heap");
    world.set_word(MEM2_HEAP, FRAME_TAG);
    let result = world.call("MEMGetTotalFreeSizeForExpHeap", &[MEM2_HEAP]);
    assert_eq!(result, Err(Fault));
    assert_eq!(world.refusal().reason, "invalid expanded heap");
}

#[test]
fn default_heap_is_the_second_memory() {
    let mut world = booted();
    let first = world.call("MEMAllocFromDefaultHeap", &[0x20]).unwrap();
    let aligned = world
        .call("MEMAllocFromDefaultHeapEx", &[0x20, 0x100])
        .unwrap();
    assert_eq!(first, align_up(MEM2_START, 8));
    assert_eq!(aligned % 0x100, 0);
    world.call("MEMFreeToDefaultHeap", &[first]).unwrap();
    assert_eq!(world.call("MEMAllocFromDefaultHeap", &[0x20]), Ok(first));
}

#[test]
fn frame_heap_is_made_and_destroyed_in_a_buffer() {
    let mut world = booted();
    let arguments = [BUFFER, 0x400, 0];
    assert_eq!(world.call("MEMCreateFrmHeapEx", &arguments), Ok(HANDLE));
    assert_eq!(world.word(HANDLE), FRAME_TAG);
    assert_eq!(
        world.word(HANDLE + DATA_START_OFFSET),
        HANDLE + FRAME_HEAP_HEADER
    );
    assert_eq!(world.word(HANDLE + DATA_END_OFFSET), 0x1001_0400);
    let head = world.call("MEMAllocFromFrmHeapEx", &[HANDLE, 3, 16]);
    let tail = world.call("MEMAllocFromFrmHeapEx", &[HANDLE, 3, -16i32 as u32]);
    assert_eq!((head, tail), (Ok(0x1001_0050), Ok(0x1001_03F0)));
    assert_eq!(world.call("MEMDestroyFrmHeap", &[HANDLE]), Ok(HANDLE));
    let result = world.call("MEMAllocFromFrmHeapEx", &[HANDLE, 4, 4]);
    assert_eq!(result, Err(Fault));
    let refusal = world.refusal();
    assert_eq!(
        (refusal.reason.as_str(), refusal.access),
        ("invalid frame heap", NlAccess::Read)
    );
}

#[test]
fn expanded_heap_mirrors_its_blocks_in_the_buffer() {
    let mut world = booted();
    let arguments = [BUFFER, 0x800, 0];
    assert_eq!(world.call("MEMCreateExpHeapEx", &arguments), Ok(HANDLE));
    let first_free = HANDLE + EXPANDED_HEAP_HEADER;
    assert_eq!(world.word(HANDLE), EXPANDED_TAG);
    assert_eq!(world.word(HANDLE + FREE_LIST_OFFSET), first_free);
    assert_eq!(
        world.memory.peek(first_free + BLOCK_TAG_OFFSET, 2),
        FREE_TAG
    );
    let first = world
        .call("MEMAllocFromExpHeapEx", &[HANDLE, 0x80, 0x20])
        .unwrap();
    let second = world
        .call("MEMAllocFromExpHeapEx", &[HANDLE, 0x40, -0x20i32 as u32])
        .unwrap();
    assert!(first.is_multiple_of(0x20) && second.is_multiple_of(0x20) && first < second);
    let tag = first - BLOCK_HEADER + BLOCK_TAG_OFFSET;
    assert_eq!(world.memory.peek(tag, 2), USED_TAG);
    world.call("MEMFreeToExpHeap", &[HANDLE, first]).unwrap();
    world.call("MEMFreeToExpHeap", &[HANDLE, second]).unwrap();
    let total = world.call("MEMGetTotalFreeSizeForExpHeap", &[HANDLE]);
    assert_eq!(total, Ok(0x1001_0800 - first_free - BLOCK_HEADER));
    assert_eq!(world.call("MEMDestroyExpHeap", &[HANDLE]), Ok(HANDLE));
}
