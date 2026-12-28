//! What a title asks about threads and changes in them.

use nl_guest::{Fault, NlAccess, NlThreadStatus};

use super::world::World;

const DATA: u32 = 0x1000_0000;
const THREAD: u32 = DATA;
const STACK: u32 = DATA + 0x9000;
const STACK_SIZE: u32 = 0x8000;
const ENTRY: u32 = 0x0200_0000;
const EXIT_THREAD: u32 = 0x0200_0100;
const ARGV: u32 = 0x3BC2_DB08;
const THREAD_BYTES: u32 = 0x6A0;
const ATTRIBUTE_OFFSET: u32 = 0x325;
const PRIORITY_OFFSET: u32 = 0x32C;
const BASE_PRIORITY_OFFSET: u32 = 0x330;
const STACK_START_OFFSET: u32 = 0x394;
const SPECIFIC_OFFSET: u32 = 0x57C;
const TYPE_OFFSET: u32 = 0x5BC;
const NAME_OFFSET: u32 = 0x5C0;

/// A title running on a thread of its own.
fn world() -> World {
    let mut world = World::default();
    world.memory.map(DATA..DATA + 0x1_0000);
    world.memory.map_read_only(ENTRY..ENTRY + 0x200);
    world.clock.thread = THREAD;
    // The caller runs on the main core, which a new thread inherits.
    world.memory.poke(THREAD + ATTRIBUTE_OFFSET, &[2]);
    world.calls.0.borrow_mut().exit_thread = Some(EXIT_THREAD);
    world
}

fn create(world: &mut World, stack: u32, priority: u32) -> Result<u32, Fault> {
    let thread = DATA + 0xA000;
    let arguments = [thread, ENTRY, 3, ARGV, stack, STACK_SIZE, priority, 0];
    world.call("OSCreateThread", &arguments)
}

#[test]
fn thread_specific_values_live_in_the_thread() {
    let mut world = world();
    world
        .call("OSSetThreadSpecific", &[7, 0x1234_5678])
        .unwrap();
    assert_eq!(world.word(THREAD + SPECIFIC_OFFSET + 7 * 4), 0x1234_5678);
    assert_eq!(world.call("OSGetThreadSpecific", &[7]), Ok(0x1234_5678));
    world.call("OSSetThreadSpecific", &[0, 0]).unwrap();
    assert_eq!(world.call("OSGetThreadSpecific", &[0]), Ok(0));
}

#[test]
fn thread_specific_index_past_the_last_is_refused() {
    for symbol in ["OSGetThreadSpecific", "OSSetThreadSpecific"] {
        let mut world = world();
        assert_eq!(world.call(symbol, &[16, 1]), Err(Fault), "{symbol}");
        assert_eq!(world.refusal().reason, "invalid thread-specific id");
    }
}

#[test]
fn current_thread_and_core_come_from_the_scheduler() {
    let mut world = world();
    world.clock.core = 2;
    assert_eq!(world.call("OSGetCurrentThread", &[]), Ok(THREAD));
    assert_eq!(world.call("OSGetCoreId", &[]), Ok(2));
}

#[test]
fn priority_is_counted_from_the_threads_kind() {
    for (base, kind, priority) in [(7, 0, 7), (45, 1, 13), (80, 2, 16)] {
        let mut world = world();
        world.set_word(THREAD + PRIORITY_OFFSET, 3);
        world.set_word(THREAD + BASE_PRIORITY_OFFSET, base);
        world.set_word(THREAD + TYPE_OFFSET, kind);
        let answer = world.call("OSGetThreadPriority", &[THREAD]);
        assert_eq!(answer, Ok(priority), "{kind}");
    }
}

#[test]
fn priority_of_nonsense_is_refused() {
    let mut world = world();
    assert_eq!(
        world.call("OSGetThreadPriority", &[0x7000_0000]),
        Err(Fault)
    );
    world.set_word(THREAD + TYPE_OFFSET, 3);
    assert_eq!(world.call("OSGetThreadPriority", &[THREAD]), Err(Fault));
}

#[test]
fn thread_name_is_kept_as_a_pointer() {
    let mut world = world();
    let answer = world.call("OSSetThreadName", &[THREAD, 0x1014_4D94]);
    assert_eq!(answer, Ok(THREAD));
    assert_eq!(world.word(THREAD + NAME_OFFSET), 0x1014_4D94);
    let result = world.call("OSSetThreadName", &[0x7000_0000, 0x1014_4D94]);
    assert_eq!(result, Err(Fault));
}

#[test]
fn affinity_keeps_the_other_attributes() {
    for (affinity, kept) in [(2, 0xA2), (4, 0xA4)] {
        let mut world = world();
        world.memory.poke(THREAD + ATTRIBUTE_OFFSET, &[0xA7]);
        let answer = world.call("OSSetThreadAffinity", &[THREAD, affinity]);
        assert_eq!(answer, Ok(1));
        assert_eq!(world.memory.peek(THREAD + ATTRIBUTE_OFFSET, 1), [kept]);
    }
}

#[test]
fn thread_queue_is_emptied_around_its_padding() {
    let mut world = world();
    world.set_words(DATA, &[0xA5A5_A5A5; 4]);
    world.call("OSInitThreadQueue", &[DATA]).unwrap();
    assert_eq!(world.words(DATA), [0, 0, 0, 0xA5A5_A5A5]);
}

#[test]
fn rendezvous_clears_the_three_cores() {
    let mut world = world();
    world.set_words(DATA, &[0xA5A5_A5A5; 4]);
    world.call("OSInitRendezvous", &[DATA]).unwrap();
    assert_eq!(world.words(DATA), [0, 0, 0, 0xA5A5_A5A5]);
}

#[test]
fn new_thread_is_laid_out_in_guest_memory() {
    let mut world = world();
    let thread = DATA + 0xA000;
    world.memory.poke(thread, &[0xA5; THREAD_BYTES as usize]);
    world.set_word(STACK - STACK_SIZE, 0xA5A5_A5A5);
    let answer = create(&mut world, STACK, 17);
    assert_eq!(answer, Ok(1), "{}", world.refusal().reason);
    let added = world.clock.added[0];
    assert_eq!(
        (added.thread, added.entry, added.lr, added.sp),
        (thread, ENTRY, EXIT_THREAD, STACK - 8)
    );
    assert_eq!((added.argc, added.argv), (3, ARGV));
    assert_eq!(world.words(thread), [0x4F53_436F, 0x6E74_7874]);
    for (offset, value) in [
        (0x0C, STACK - 8),
        (0x14, 3),
        (0x18, ARGV),
        (0x8C, EXIT_THREAD),
        (0x98, ENTRY),
        (0x320, 0x7448_7244),
        (0x328, 1),
        (PRIORITY_OFFSET, 81),
        (BASE_PRIORITY_OFFSET, 81),
        (STACK_START_OFFSET, STACK),
        (STACK_START_OFFSET + 4, STACK - STACK_SIZE),
        (0x39C, ENTRY),
        (TYPE_OFFSET, 2),
    ] {
        assert_eq!(world.word(thread + offset), value, "{offset:#x}");
    }
    // Ready, its affinity, and the second thread's number.
    assert_eq!(world.memory.peek(thread + 0x324, 4), [1, 2, 0, 2]);
    assert_eq!(world.words(STACK - 8), [0, 0]);
    assert_eq!(world.word(STACK - STACK_SIZE), 0xDEAD_BABE);
}

#[test]
fn stack_is_aligned_down_for_the_first_frame() {
    let mut world = world();
    create(&mut world, STACK + 4, 17).unwrap();
    assert_eq!(world.clock.added[0].sp, STACK - 8);
    let stack_start = world.word(DATA + 0xA000 + STACK_START_OFFSET);
    assert_eq!(stack_start, STACK + 4);
}

#[test]
fn thread_that_cannot_start_leaves_no_trace() {
    for (entry_mapped, priority) in [(false, 17), (true, 32)] {
        let mut world = world();
        if !entry_mapped {
            world.memory.unmap_all();
            world.memory.map(DATA..DATA + 0x1_0000);
        }
        world.set_word(STACK - STACK_SIZE, 0xA5A5_A5A5);
        assert_eq!(create(&mut world, STACK, priority), Err(Fault));
        assert!(world.clock.added.is_empty());
        assert_eq!(world.word(DATA + 0xA000), 0);
        assert_eq!(world.word(STACK - STACK_SIZE), 0xA5A5_A5A5);
    }
}

#[test]
fn join_of_an_ended_thread_answers_its_value() {
    let mut world = world();
    world.clock.threads.push((THREAD, NlThreadStatus::Ended));
    world.set_word(THREAD + 0x334, 0x77);
    world.set_word(DATA + 0x7000, 0xA5A5_A5A5);
    assert_eq!(world.call("OSJoinThread", &[THREAD, 0]), Ok(1));
    assert_eq!(world.word(DATA + 0x7000), 0xA5A5_A5A5);
    assert_eq!(world.call("OSJoinThread", &[THREAD, DATA + 0x7000]), Ok(1));
    assert_eq!(world.word(DATA + 0x7000), 0x77);
}

#[test]
fn yielding_gives_up_the_turn() {
    let mut world = world();
    world.call("OSYieldThread", &[]).unwrap();
    assert_eq!(world.clock.rescheduled, 1);
}

#[test]
fn mutex_on_a_read_only_word_is_refused() {
    let mut world = world();
    world.memory.unmap_all();
    world.memory.map_read_only(DATA..DATA + 0x1000);
    world.set_word(DATA, 0x6D55_7458);
    assert_eq!(world.call("OSTryLockMutex", &[DATA]), Err(Fault));
    assert_eq!(world.refusal().access, NlAccess::Write);
    assert_eq!(world.words(DATA + 0x1C), [0, 0]);
}

#[test]
fn sleeping_takes_the_ticks_from_the_register_pair() {
    let mut world = world();
    world.call("OSSleepTicks", &[1, 2]).unwrap();
    assert_eq!(world.clock.slept, [0x1_0000_0002]);
}
