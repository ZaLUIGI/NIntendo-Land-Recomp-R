//! Mutexes, events, and message queues.

use nl_guest::{Fault, NlAccess};

use super::world::World;

const DATA: u32 = 0x1000_0000;
const CALLER: u32 = DATA + 0x8000;
const OTHER: u32 = DATA + 0x9000;
const MUTEX_BYTES: u32 = 0x2C;
const MUTEX_TAG: u32 = 0x6D55_7458;
const OWNER_OFFSET: u32 = 0x1C;
const RECURSION_OFFSET: u32 = 0x20;
const EVENT_TAG: u32 = 0x6556_6E54;
const EVENT_VALUE_OFFSET: u32 = 0x0C;
const QUEUE_BYTES: u32 = 0x3C;
const QUEUE_TAG: u32 = 0x6D53_6751;
const SEND_QUEUE_OFFSET: u32 = 0x0C;
const RECEIVE_QUEUE_OFFSET: u32 = 0x1C;
const FIRST_OFFSET: u32 = 0x34;
const USED_OFFSET: u32 = 0x38;
const MESSAGE_BYTES: u32 = 0x10;
const BLOCKING: u32 = 1;
const HIGH_PRIORITY: u32 = 2;

const QUEUE: u32 = DATA;
const MESSAGE: u32 = DATA + 0x40;
const RECEIVED: u32 = DATA + 0x70;
const RING: u32 = DATA + 0x100;
const PAYLOADS: [[u32; 4]; 3] = [
    [0x1122_3344, 0x5566_7788, 0x99AA_BBCC, 0xDDEE_FF00],
    [0x2143_6587, 0xA9CB_ED0F, 0x0246_1357, 0x8ACE_9BDF],
    [0x0F1E_2D3C, 0x4B5A_6978, 0x8796_A5B4, 0xC3D2_E1F0],
];

fn world() -> World {
    let mut world = World::default();
    world.memory.map(DATA..DATA + 0x1_0000);
    world.clock.thread = CALLER;
    world
}

fn slot(world: &World, index: u32) -> [u32; 4] {
    world.words(RING + index * MESSAGE_BYTES)
}

/// The first used slot and how many are used.
fn ring(world: &World) -> [u32; 2] {
    [
        world.word(QUEUE + FIRST_OFFSET),
        world.word(QUEUE + USED_OFFSET),
    ]
}

fn queue_of(size: u32) -> World {
    let mut world = world();
    world
        .call("OSInitMessageQueue", &[QUEUE, RING, size])
        .unwrap();
    world.memory.poke(RING, &[0xA5; 0x40]);
    world.memory.poke(RECEIVED, &[0x5A; MESSAGE_BYTES as usize]);
    world
}

fn send(world: &mut World, payload: usize, flags: u32) -> Result<u32, Fault> {
    world.set_words(MESSAGE, &PAYLOADS[payload]);
    world.call("OSSendMessage", &[QUEUE, MESSAGE, flags])
}

fn receive(world: &mut World, flags: u32) -> Result<u32, Fault> {
    world.call("OSReceiveMessage", &[QUEUE, RECEIVED, flags])
}

fn untouched(world: &World, address: u32, byte: u8) -> bool {
    world.memory.peek(address, MESSAGE_BYTES as usize) == [byte; MESSAGE_BYTES as usize]
}

#[test]
fn try_lock_counts_its_owners_locks() {
    let mut world = world();
    world.call("OSInitMutex", &[DATA]).unwrap();
    for recursion in [1, 2] {
        assert_eq!(world.call("OSTryLockMutex", &[DATA]), Ok(1));
        assert_eq!(world.word(DATA + OWNER_OFFSET), CALLER);
        assert_eq!(world.word(DATA + RECURSION_OFFSET), recursion);
        assert_eq!(world.words(DATA + 0x0C), [0, 0]);
    }
    world.call("OSUnlockMutex", &[DATA]).unwrap();
    assert_eq!(world.word(DATA + OWNER_OFFSET), CALLER);
    assert_eq!(world.word(DATA + RECURSION_OFFSET), 1);
    world.call("OSUnlockMutex", &[DATA]).unwrap();
    assert_eq!(world.words(DATA + OWNER_OFFSET), [0, 0]);
    assert_eq!(world.call("OSUnlockMutex", &[DATA]), Err(Fault));
}

#[test]
fn lock_count_that_would_overflow_is_refused() {
    let mut world = world();
    world.call("OSInitMutex", &[DATA]).unwrap();
    let calls = &world.calls.0;
    calls.borrow_mut().sync.seed_mutex(DATA, CALLER, u32::MAX);
    assert_eq!(world.call("OSTryLockMutex", &[DATA]), Err(Fault));
    let sync = &world.calls.0.borrow().sync;
    assert_eq!(sync.mutex_owner(DATA), CALLER);
    assert_eq!(sync.mutex_recursion(DATA), u32::MAX);
}

#[test]
fn something_that_is_no_mutex_is_refused() {
    let mut world = world();
    world.call("OSInitMutex", &[DATA]).unwrap();
    world.set_word(DATA, 0);
    assert_eq!(world.call("OSTryLockMutex", &[DATA]), Err(Fault));
    assert_eq!(world.calls.0.borrow().sync.mutex_owner(DATA), 0);
    assert_eq!(world.call("OSTryLockMutex", &[0x6000_0000]), Err(Fault));
    assert_eq!(world.call("OSTryLockMutex", &[DATA + 2]), Err(Fault));
}

#[test]
fn mutex_split_over_two_mappings_is_not_initialized() {
    let mut world = World::default();
    world.memory.map(DATA..DATA + 2);
    world.memory.map(DATA + 2..DATA + MUTEX_BYTES);
    let before: Vec<u8> = (0x40..0x40 + MUTEX_BYTES as u8).collect();
    world.memory.poke(DATA, &before);
    assert_eq!(world.call("OSInitMutex", &[DATA]), Err(Fault));
    assert_eq!(world.memory.peek(DATA, MUTEX_BYTES as usize), before);
}

#[test]
fn library_mutex_is_reached_through_its_pointer() {
    let mut world = world();
    world.memory.map(0x1010_0000..0x4DFA_0000);
    world.write_heap_headers();
    let pointer = DATA + 0x80;
    world.call("__ghs_mtx_init", &[pointer]).unwrap();
    let mutex = world.word(pointer);
    assert!(mutex.is_multiple_of(8) && world.word(mutex) == MUTEX_TAG);
    world.call("__ghs_mtx_lock", &[pointer]).unwrap();
    world.call("__ghs_mtx_lock", &[pointer]).unwrap();
    assert_eq!(world.word(mutex + RECURSION_OFFSET), 2);
    world.call("__ghs_mtx_unlock", &[pointer]).unwrap();
    world.call("__ghs_mtx_unlock", &[pointer]).unwrap();
    world.call("__ghs_mtx_dst", &[pointer]).unwrap();
    assert_eq!(world.word(pointer), 0);
}

#[test]
fn file_locks_keep_the_streams_place() {
    let mut world = world();
    world.memory.map(0xC000_A900..0xC000_A990);
    const IOB: u32 = 0x0101_0000;
    const FLOCKS: u32 = IOB + 100 * 16;
    let alias = 0xC000_A970;
    world.calls.0.borrow_mut().iob_alias = alias;
    for file in [IOB + 2 * 16, alias + 2 * 16] {
        assert_eq!(world.call("__ghs_flock_ptr", &[file]), Ok(FLOCKS + 8));
    }
}

#[test]
fn errno_is_kept_for_the_c_library() {
    let mut world = world();
    const ERRNO: u32 = 0x0101_0000 + 100 * 16 + 100 * 4;
    world.memory.map(ERRNO..ERRNO + 4);
    world.call("__gh_set_errno", &[9]).unwrap();
    assert_eq!(world.word(ERRNO), 9);
}

#[test]
fn event_is_initialized_around_its_padding() {
    let mut world = world();
    world.set_words(DATA, &[0xA5A5_A5A5; 9]);
    world.call("OSInitEvent", &[DATA, 1, 1]).unwrap();
    assert_eq!(
        world.words(DATA),
        [EVENT_TAG, 0, 0xA5A5_A5A5, 1, 0, 0, DATA, 0xA5A5_A5A5, 1]
    );
}

#[test]
fn automatic_event_hands_its_signal_to_one_waiter() {
    let mut world = world();
    world.call("OSInitEvent", &[DATA, 0, 1]).unwrap();
    world.call("OSWaitEvent", &[DATA]).unwrap();
    assert_eq!(world.clock.blocked, [DATA]);
    world.clock.thread = OTHER;
    world.call("OSSignalEvent", &[DATA]).unwrap();
    assert_eq!(world.clock.woken_threads, [CALLER]);
    assert_eq!(world.word(DATA + EVENT_VALUE_OFFSET), 0);
    world.clock.thread = CALLER;
    world.call("OSWaitEvent", &[DATA]).unwrap();
    assert_eq!(world.clock.blocked, [DATA]);
}

#[test]
fn message_queue_writes_only_its_own_fields() {
    let mut world = world();
    world.set_words(QUEUE, &[0xA5A5_A5A5; 15]);
    world
        .call("OSInitMessageQueue", &[QUEUE, RING, 0x20])
        .unwrap();
    let expected = [
        QUEUE_TAG,
        0,
        0xA5A5_A5A5,
        0,
        0,
        QUEUE,
        0xA5A5_A5A5,
        0,
        0,
        QUEUE,
        0xA5A5_A5A5,
        RING,
        0x20,
        0,
        0,
    ];
    assert_eq!(world.words(QUEUE), expected);
}

#[test]
fn split_message_queue_is_not_initialized() {
    let mut world = World::default();
    world.memory.map(DATA..DATA + 0x20);
    world.memory.map(DATA + 0x20..DATA + QUEUE_BYTES);
    world.set_word(DATA, 0xAABB_CCDD);
    let result = world.call("OSInitMessageQueue", &[DATA, RING, 0x20]);
    assert_eq!(result, Err(Fault));
    assert_eq!(world.word(DATA), 0xAABB_CCDD);
}

#[test]
fn sent_messages_fill_the_ring_until_it_is_full() {
    let mut world = queue_of(2);
    assert_eq!(send(&mut world, 0, 0), Ok(1));
    assert_eq!(ring(&world), [0, 1]);
    assert_eq!(slot(&world, 0), PAYLOADS[0]);
    assert!(untouched(&world, RING + MESSAGE_BYTES, 0xA5));
    assert_eq!(send(&mut world, 1, 0), Ok(1));
    assert_eq!(ring(&world), [0, 2]);
    assert_eq!(send(&mut world, 2, 0), Ok(0));
    assert_eq!(ring(&world), [0, 2]);
    assert_eq!([slot(&world, 0), slot(&world, 1)], PAYLOADS[..2]);
}

#[test]
fn ring_tail_wraps_to_the_front() {
    let mut world = queue_of(2);
    world.set_words(QUEUE + FIRST_OFFSET, &[1, 1]);
    assert_eq!(send(&mut world, 0, 0), Ok(1));
    assert_eq!(ring(&world), [1, 2]);
    assert_eq!(slot(&world, 0), PAYLOADS[0]);
    assert!(untouched(&world, RING + MESSAGE_BYTES, 0xA5));
}

#[test]
fn urgent_message_goes_in_front_of_the_head() {
    let mut world = queue_of(4);
    world.set_words(QUEUE + FIRST_OFFSET, &[2, 1]);
    assert_eq!(send(&mut world, 0, HIGH_PRIORITY), Ok(1));
    assert_eq!(ring(&world), [1, 2]);
    assert_eq!(slot(&world, 1), PAYLOADS[0]);
    let mut world = queue_of(4);
    assert_eq!(send(&mut world, 1, HIGH_PRIORITY), Ok(1));
    assert_eq!(ring(&world), [3, 1]);
    assert_eq!(slot(&world, 3), PAYLOADS[1]);
    assert!(untouched(&world, RING, 0xA5));
}

#[test]
fn blocking_send_parks_on_the_send_queue() {
    let mut world = queue_of(1);
    send(&mut world, 0, 0).unwrap();
    send(&mut world, 1, BLOCKING).unwrap();
    assert_eq!(world.clock.blocked.len(), 1);
    assert_eq!(world.words(QUEUE + SEND_QUEUE_OFFSET), [CALLER, CALLER]);
    assert_eq!(ring(&world), [0, 1]);
    assert_eq!(slot(&world, 0), PAYLOADS[0]);
}

#[test]
fn damaged_queue_is_refused_before_any_change() {
    for (offset, value) in [(0, 0xDEAD_BEEF), (USED_OFFSET, 3)] {
        let mut world = queue_of(2);
        world.set_word(QUEUE + offset, value);
        assert_eq!(send(&mut world, 0, 0), Err(Fault), "{offset:#x}");
        assert_eq!(world.word(QUEUE + offset), value);
        assert!(untouched(&world, RING, 0xA5));
    }
}

#[test]
fn queue_that_was_never_initialized_is_refused() {
    let mut world = world();
    world.set_word(QUEUE, QUEUE_TAG);
    world.set_words(QUEUE + 0x2C, &[RING, 2]);
    world.memory.poke(RING, &[0xA5; 0x10]);
    assert_eq!(send(&mut world, 0, 0), Err(Fault));
    assert!(untouched(&world, RING, 0xA5));
}

#[test]
fn ring_too_large_to_measure_is_refused() {
    let mut world = queue_of(0x1000_0001);
    assert_eq!(send(&mut world, 0, 0), Err(Fault));
    assert_eq!(world.word(QUEUE + USED_OFFSET), 0);
    assert!(untouched(&world, RING, 0xA5));
}

#[test]
fn send_needs_the_message_the_ring_and_the_queue() {
    let cases = [
        // The source is missing, the ring is cut short, the queue is read-only.
        (DATA + 0x40..DATA + 0x50, RING..RING + 0x20, true),
        (DATA + 0x40..DATA + 0x50, RING..RING + 0x10, false),
    ];
    for (_, ring_mapped, source_missing) in cases {
        let mut world = queue_of(2);
        world.set_words(MESSAGE, &PAYLOADS[0]);
        world.memory.unmap_all();
        world.memory.map(QUEUE..QUEUE + QUEUE_BYTES);
        world.memory.map(ring_mapped);
        if !source_missing {
            world.memory.map(MESSAGE..MESSAGE + MESSAGE_BYTES);
        }
        let result = world.call("OSSendMessage", &[QUEUE, MESSAGE, 0]);
        assert_eq!(result, Err(Fault));
        assert_eq!(world.word(QUEUE + USED_OFFSET), 0);
        assert!(untouched(&world, RING, 0xA5));
    }
}

#[test]
fn read_only_queue_is_neither_filled_nor_emptied() {
    for symbol in ["OSSendMessage", "OSReceiveMessage"] {
        let mut world = queue_of(2);
        send(&mut world, 0, 0).unwrap();
        world.memory.unmap_all();
        world.memory.map_read_only(QUEUE..QUEUE + QUEUE_BYTES);
        world.memory.map(MESSAGE..DATA + 0x200);
        world.memory.poke(RING + MESSAGE_BYTES, &[0xA5; 0x10]);
        let other = if symbol == "OSSendMessage" {
            MESSAGE
        } else {
            RECEIVED
        };
        assert_eq!(
            world.call(symbol, &[QUEUE, other, 0]),
            Err(Fault),
            "{symbol}"
        );
        assert!(untouched(&world, RING + MESSAGE_BYTES, 0xA5));
        assert!(untouched(&world, RECEIVED, 0x5A));
    }
}

#[test]
fn messages_come_out_in_the_order_they_went_in() {
    let mut world = queue_of(2);
    send(&mut world, 0, 0).unwrap();
    send(&mut world, 1, 0).unwrap();
    assert_eq!(receive(&mut world, 0), Ok(1));
    assert_eq!(world.words(RECEIVED), PAYLOADS[0]);
    assert_eq!(ring(&world), [1, 1]);
    send(&mut world, 2, 0).unwrap();
    assert_eq!(receive(&mut world, 0), Ok(1));
    assert_eq!(world.words(RECEIVED), PAYLOADS[1]);
    assert_eq!(ring(&world), [0, 1]);
    assert_eq!(receive(&mut world, 0), Ok(1));
    assert_eq!(world.words(RECEIVED), PAYLOADS[2]);
    assert_eq!(ring(&world), [1, 0]);
}

#[test]
fn empty_queue_gives_nothing_or_parks_the_receiver() {
    let mut world = queue_of(2);
    assert_eq!(receive(&mut world, 0), Ok(0));
    assert_eq!(ring(&world), [0, 0]);
    receive(&mut world, BLOCKING).unwrap();
    assert_eq!(world.clock.blocked.len(), 1);
    assert_eq!(world.words(QUEUE + RECEIVE_QUEUE_OFFSET), [CALLER, CALLER]);
    assert!(untouched(&world, RECEIVED, 0x5A));
}

#[test]
fn message_stays_when_it_cannot_be_delivered() {
    let mut world = queue_of(2);
    send(&mut world, 0, 0).unwrap();
    let result = world.call("OSReceiveMessage", &[QUEUE, 0x6000_0000, 0]);
    assert_eq!(result, Err(Fault));
    assert_eq!(world.refusal().access, NlAccess::Write);
    assert_eq!(ring(&world), [0, 1]);
}

#[test]
fn timed_wait_counts_its_deadline_in_timer_ticks() {
    let mut world = world();
    world.call("OSInitEvent", &[DATA, 0, 1]).unwrap();
    world
        .call("OSWaitEventWithTimeout", &[DATA, 0, 0, 1_000_000])
        .unwrap();
    assert_eq!(world.clock.timed_blocks, [(DATA, 62156)]);
}

#[test]
fn zero_timeout_fails_at_once() {
    let mut world = world();
    world.call("OSInitEvent", &[DATA, 0, 1]).unwrap();
    let answer = world.call("OSWaitEventWithTimeout", &[DATA, 0, 0, 0]);
    assert_eq!(answer, Ok(0));
    assert!(world.clock.blocked.is_empty() && world.clock.timed_blocks.is_empty());
}

#[test]
fn waiter_that_timed_out_leaves_a_later_signal_in_the_event() {
    let mut world = world();
    world.call("OSInitEvent", &[DATA, 0, 1]).unwrap();
    world
        .call("OSWaitEventWithTimeout", &[DATA, 0, 0, 1_000_000])
        .unwrap();
    // The scheduler takes the thread out of the queue when the time runs out.
    let sync = &world.calls.0;
    sync.borrow_mut()
        .sync
        .cancel_timed_wait(&mut world.memory, CALLER, DATA)
        .unwrap();
    assert_eq!(world.words(DATA + 0x10), [0, 0]);
    world.clock.timed_out = true;
    let answer = world.call("OSWaitEventWithTimeout", &[DATA, 0, 0, 1_000_000]);
    assert_eq!(answer, Ok(0));
    world.call("OSSignalEvent", &[DATA]).unwrap();
    assert_eq!(world.word(DATA + EVENT_VALUE_OFFSET), 1);
    assert!(world.clock.woken_threads.is_empty());
}

#[test]
fn library_mutex_with_a_split_pointer_takes_no_memory() {
    let mut world = World::default();
    world.memory.map(0x1010_0000..0x4DFA_0000);
    world.write_heap_headers();
    world.memory.map(DATA..DATA + 2);
    world.memory.map(DATA + 2..DATA + 4);
    let total = "MEMGetTotalFreeSizeForExpHeap";
    let free = world.call(total, &[0x1052_0000]);
    assert_eq!(world.call("__ghs_mtx_init", &[DATA]), Err(Fault));
    assert_eq!(world.call(total, &[0x1052_0000]), free);
}

#[test]
fn woken_waiter_finds_the_mutex_its_own() {
    let mut world = world();
    world.call("OSInitMutex", &[DATA]).unwrap();
    world.call("OSLockMutex", &[DATA]).unwrap();
    world.clock.thread = OTHER;
    assert_eq!(world.call("OSTryLockMutex", &[DATA]), Ok(0));
    assert!(world.clock.blocked.is_empty());
    assert_eq!(world.word(DATA + OWNER_OFFSET), CALLER);
    world.call("OSLockMutex", &[DATA]).unwrap();
    world.clock.thread = CALLER;
    world.call("OSUnlockMutex", &[DATA]).unwrap();
    world.clock.thread = OTHER;
    world.call("OSLockMutex", &[DATA]).unwrap();
    assert_eq!(world.clock.blocked, [DATA]);
    assert_eq!(world.word(DATA + OWNER_OFFSET), OTHER);
    assert_eq!(world.word(DATA + RECURSION_OFFSET), 1);
}

#[test]
fn a_message_wakes_the_blocked_receiver() {
    let mut world = queue_of(2);
    receive(&mut world, BLOCKING).unwrap();
    world.clock.thread = OTHER;
    send(&mut world, 0, 0).unwrap();
    assert_eq!(world.clock.woken_threads, [CALLER]);
    world.clock.thread = CALLER;
    assert_eq!(receive(&mut world, BLOCKING), Ok(1));
    assert_eq!(world.words(RECEIVED), PAYLOADS[0]);
}

#[test]
fn file_lock_past_the_last_stream_is_refused() {
    let mut world = world();
    assert_eq!(world.call("__ghs_flock_file", &[100]), Err(Fault));
    assert_eq!(world.refusal().reason, "invalid GHS file lock index");
}
