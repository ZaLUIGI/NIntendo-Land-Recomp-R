mod heaps;
mod memory;
mod objects;
mod system;
mod threads;
mod world;

use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, NlThreadStatus};

use super::CoreinitCalls;
use super::threads::JOIN_QUEUE_OFFSET;
use crate::state::{LockFirst, Shared};
use crate::sys::OS_THREAD_SUSPEND_OFFSET;

const CALLER: u32 = BASE + 0x1000;
const OTHER: u32 = BASE + 0x2000;
const OBJECT: u32 = BASE + 0x3000;
const STACK_TOP: u32 = BASE + 0x8000;
const RING: u32 = BASE + 0x9000;
const MESSAGE: u32 = BASE + 0x9100;
const NANOSECONDS_PER_SECOND: u32 = 1_000_000_000;
const TICKS_PER_SECOND: u64 = 62_156_250;

fn setup() -> (Game, CoreinitCalls) {
    let mut game = Game::default();
    game.clock.thread = CALLER;
    (game, CoreinitCalls(Shared::default()))
}

fn create_arguments() -> [u32; 8] {
    [OTHER, BASE + 0x100, 1, 2, STACK_TOP, 0x400, 16, 2]
}

#[test]
fn create_thread_hands_the_scheduler_a_suspended_thread() {
    let (mut game, mut calls) = setup();
    calls.0.borrow_mut().exit_thread = Some(BASE + 0x200);
    assert_eq!(
        game.call(&mut calls, "OSCreateThread", &create_arguments()),
        Ok(1)
    );
    let added = game.clock.added[0];
    assert_eq!(
        (added.thread, added.lr, added.sp),
        (OTHER, BASE + 0x200, STACK_TOP - 8)
    );
}

#[test]
fn create_thread_needs_the_exit_import() {
    let (mut game, mut calls) = setup();
    assert_eq!(
        game.call(&mut calls, "OSCreateThread", &create_arguments()),
        Err(Fault)
    );
    assert!(game.clock.added.is_empty());
}

#[test]
fn join_waits_for_a_running_thread() {
    let (mut game, mut calls) = setup();
    game.clock.threads.push((OTHER, NlThreadStatus::Live));
    game.call(&mut calls, "OSJoinThread", &[OTHER, 0]).unwrap();
    assert_eq!(game.clock.blocked, [OTHER + JOIN_QUEUE_OFFSET]);
}

#[test]
fn the_last_resume_lets_the_thread_run() {
    let (mut game, mut calls) = setup();
    game.clock.threads.push((OTHER, NlThreadStatus::Live));
    game.set_word(OTHER + OS_THREAD_SUSPEND_OFFSET, 1);
    assert_eq!(game.call(&mut calls, "OSResumeThread", &[OTHER]), Ok(1));
    assert_eq!(game.clock.resumed, [OTHER]);
    assert_eq!(game.clock.rescheduled, 1);
}

#[test]
fn sleeping_for_no_time_returns_at_once() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSSleepTicks", &[u32::MAX, 0])
        .unwrap();
    assert!(game.clock.slept.is_empty());
}

#[test]
fn a_taken_mutex_blocks_the_next_thread() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitMutex", &[OBJECT]).unwrap();
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    game.clock.thread = OTHER;
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    assert_eq!(game.clock.blocked, [OBJECT]);
}

/// Two threads that take `FIRST` and `OBJECT` in opposite order would wait for
/// each other for ever.
#[test]
fn code_that_locks_out_of_order_takes_the_other_mutex_first() {
    const POINTER: u32 = BASE + 0x3800;
    const FIRST: u32 = BASE + 0x3900;
    const LOCKED: u32 = BASE + 0x10;
    const UNLOCKED: u32 = BASE + 0x20;
    let (mut game, mut calls) = setup();
    let owners = |calls: &CoreinitCalls| {
        let sync = &calls.0.borrow().sync;
        (sync.mutex_owner(FIRST), sync.mutex_owner(OBJECT))
    };
    calls.0.borrow_mut().lock_first = LockFirst {
        path: [POINTER, 0x28],
        returns: [LOCKED, UNLOCKED],
        held: Vec::new(),
    };
    game.set_word(POINTER, FIRST - 0x28);
    for mutex in [FIRST, OBJECT] {
        game.call(&mut calls, "OSInitMutex", &[mutex]).unwrap();
    }
    game.call(&mut calls, "OSLockMutex", &[FIRST]).unwrap();

    (game.clock.thread, game.lr) = (OTHER, LOCKED);
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    assert_eq!(game.clock.blocked, [FIRST]);
    assert_eq!(owners(&calls), (CALLER, 0));

    (game.clock.thread, game.lr) = (CALLER, 0);
    for call in ["OSLockMutex", "OSUnlockMutex"] {
        game.call(&mut calls, call, &[OBJECT]).unwrap();
    }
    game.call(&mut calls, "OSUnlockMutex", &[FIRST]).unwrap();

    (game.clock.thread, game.lr) = (OTHER, LOCKED);
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    assert_eq!(owners(&calls), (OTHER, OTHER));
    game.lr = UNLOCKED;
    game.call(&mut calls, "OSUnlockMutex", &[OBJECT]).unwrap();
    assert_eq!(owners(&calls), (0, 0));
}

#[test]
fn unlocking_wakes_the_waiter() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitMutex", &[OBJECT]).unwrap();
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    game.clock.thread = OTHER;
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    game.clock.thread = CALLER;
    game.call(&mut calls, "OSUnlockMutex", &[OBJECT]).unwrap();
    assert_eq!(game.clock.woken_threads, [OTHER]);
}

#[test]
fn a_timed_wait_blocks_for_at_most_its_timeout() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitEvent", &[OBJECT, 0, 0])
        .unwrap();
    let arguments = [OBJECT, 0, 0, NANOSECONDS_PER_SECOND];
    game.call(&mut calls, "OSWaitEventWithTimeout", &arguments)
        .unwrap();
    assert_eq!(game.clock.timed_blocks, [(OBJECT, TICKS_PER_SECOND)]);
}

#[test]
fn a_wait_that_ran_out_answers_false() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitEvent", &[OBJECT, 0, 0])
        .unwrap();
    game.clock.timed_out = true;
    assert_eq!(
        game.call(&mut calls, "OSWaitEventWithTimeout", &[OBJECT]),
        Ok(0)
    );
}

#[test]
fn signalling_wakes_the_waiter_and_gives_up_the_turn() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitEvent", &[OBJECT, 0, 1])
        .unwrap();
    game.call(&mut calls, "OSWaitEvent", &[OBJECT]).unwrap();
    game.clock.thread = OTHER;
    game.call(&mut calls, "OSSignalEvent", &[OBJECT]).unwrap();
    assert_eq!(game.clock.woken_threads, [CALLER]);
    assert_eq!(game.clock.rescheduled, 1);
}

#[test]
fn a_full_queue_refuses_a_message_that_does_not_block() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitMessageQueue", &[OBJECT, RING, 1])
        .unwrap();
    assert_eq!(
        game.call(&mut calls, "OSSendMessage", &[OBJECT, MESSAGE, 0]),
        Ok(1)
    );
    assert_eq!(
        game.call(&mut calls, "OSSendMessage", &[OBJECT, MESSAGE, 0]),
        Ok(0)
    );
}

#[test]
fn a_rendezvous_waits_for_every_core_it_names() {
    let (mut game, mut calls) = setup();
    game.call(&mut calls, "OSInitRendezvous", &[OBJECT])
        .unwrap();
    game.call(&mut calls, "OSWaitRendezvous", &[OBJECT, 3])
        .unwrap();
    assert_eq!(game.clock.blocked, [OBJECT]);
    game.clock.core = 1;
    assert_eq!(
        game.call(&mut calls, "OSWaitRendezvous", &[OBJECT, 3]),
        Ok(1)
    );
    assert_eq!(game.clock.woken, [OBJECT]);
}

#[test]
fn restoring_interrupts_answers_the_previous_state() {
    let (mut game, mut calls) = setup();
    assert_eq!(game.call(&mut calls, "OSDisableInterrupts", &[]), Ok(1));
    assert_eq!(game.call(&mut calls, "OSRestoreInterrupts", &[1]), Ok(0));
    assert_eq!(game.call(&mut calls, "OSIsInterruptEnabled", &[]), Ok(1));
}

#[test]
fn an_exception_callback_answers_the_one_it_replaces() {
    let (mut game, mut calls) = setup();
    assert_eq!(
        game.call(&mut calls, "OSSetExceptionCallback", &[2, BASE]),
        Ok(0)
    );
    assert_eq!(
        game.call(&mut calls, "OSSetExceptionCallback", &[2, 0]),
        Ok(BASE)
    );
}

#[test]
fn a_heap_gives_out_the_memory_it_was_made_over() {
    let (mut game, mut calls) = setup();
    let heap = game
        .call(&mut calls, "MEMCreateExpHeapEx", &[OBJECT, 0x400, 0])
        .unwrap();
    let block = game
        .call(&mut calls, "MEMAllocFromExpHeapEx", &[heap, 0x20, 8])
        .unwrap();
    assert!((OBJECT..OBJECT + 0x400).contains(&block));
}

#[test]
fn coreinit_system_queries_and_mutex_trylock_work() {
    let (mut game, mut calls) = setup();
    assert_eq!(game.call(&mut calls, "OSGetMainCoreId", &[]), Ok(1));
    assert_eq!(game.call(&mut calls, "OSIsDebuggerPresent", &[]), Ok(0));
    assert_eq!(game.call(&mut calls, "OSEnableHomeButtonMenu", &[1]), Ok(1));
    assert!(calls.0.borrow().home_button_menu);
    assert_eq!(
        game.call(&mut calls, "OSIsAddressRangeDCValid", &[BASE, 0x100]),
        Ok(1)
    );

    // Contended OSTryLockMutex returns FALSE without mutating owner or recursion.
    game.call(&mut calls, "OSInitMutex", &[OBJECT]).unwrap();
    game.call(&mut calls, "OSLockMutex", &[OBJECT]).unwrap();
    game.clock.thread = OTHER;
    assert_eq!(game.call(&mut calls, "OSTryLockMutex", &[OBJECT]), Ok(0));
    assert_eq!(calls.0.borrow().sync.mutex_owner(OBJECT), CALLER);
    assert_eq!(calls.0.borrow().sync.mutex_recursion(OBJECT), 1);

    // Joining an ended thread returns its exit value.
    game.clock.threads.push((OTHER, NlThreadStatus::Ended));
    game.set_word(OTHER + 0x334, 42);
    assert_eq!(game.call(&mut calls, "OSJoinThread", &[OTHER, BASE]), Ok(1));
    assert_eq!(game.word(BASE), 42);
}
