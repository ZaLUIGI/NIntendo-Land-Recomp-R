use super::*;
use crate::machine::{Callback, Change, ChangeKind, Turn};
use crate::round::Round;

fn thread(address: u32, priority: i32, affinity: u8) -> Thread {
    let mut thread = Thread::new(address, priority, affinity);
    thread.ready_order = address.into();
    thread.state = NlThreadState::Ready;
    thread
}

/// The addresses and cores of the next `count` turns, with every thread
/// staying ready.
fn turns(scheduler: &mut Round, threads: &mut [Thread], count: u64) -> Vec<(u32, usize)> {
    (0..count)
        .filter_map(|turn| {
            let index = scheduler.next(threads, 0)?;
            threads[index].ready_order = 1000 + turn;
            Some((threads[index].address, scheduler.core))
        })
        .collect()
}

#[test]
fn each_core_runs_its_own_threads() {
    let mut threads = [thread(1, 16, 1), thread(2, 16, 2), thread(3, 16, 4)];
    let order = turns(&mut Round::default(), &mut threads, 4);
    assert_eq!(order, [(2, 1), (1, 0), (3, 2), (2, 1)]);
}

#[test]
fn importance_wins_and_equals_take_turns() {
    let mut threads = [thread(1, 16, 1), thread(2, 4, 1), thread(3, 4, 1)];
    let order = turns(&mut Round::default(), &mut threads, 4);
    assert_eq!(order, [(2, 0), (3, 0), (2, 0), (3, 0)]);
}

#[test]
fn a_thread_runs_once_per_round_even_if_any_core_will_do() {
    let mut threads = [thread(1, 4, 7), thread(2, 16, 7)];
    let order = turns(&mut Round::default(), &mut threads, 3);
    assert_eq!(order, [(1, 1), (2, 0), (1, 1)]);
}

#[test]
fn the_main_thread_stays_on_the_main_core() {
    let mut threads = [thread(1, 16, NL_MAIN_THREAD_AFFINITY), thread(2, 4, 2)];
    let mut scheduler = Round::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(2, 1), (2, 1)]);
    threads[1].state = NlThreadState::Waiting;
    scheduler.woken = 1;
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(1, 1), (1, 1)]);
}

#[test]
fn a_woken_thread_goes_first_and_keeps_lesser_ones_off_its_core() {
    let mut threads = [thread(1, 16, 2), thread(2, 10, 4), thread(3, 17, 4)];
    let mut scheduler = Round::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 1), [(1, 1)]);
    scheduler.woken = 2;
    let order = turns(&mut scheduler, &mut threads, 4);
    assert_eq!(order, [(2, 2), (1, 1), (2, 2), (1, 1)]);
}

#[test]
fn a_woken_thread_waits_for_a_more_important_one() {
    let mut threads = [thread(1, 16, 2), thread(2, 10, 4), thread(3, 4, 4)];
    let mut scheduler = Round::default();
    turns(&mut scheduler, &mut threads, 1);
    scheduler.woken = 2;
    let order = turns(&mut scheduler, &mut threads, 4);
    assert!(order.iter().all(|&(address, _)| address != 2));
}

#[test]
fn a_pinned_core_is_closed_to_others_until_its_thread_waits() {
    let mut threads = [thread(1, 16, 7), thread(2, 4, 2)];
    threads[0].pinned_core = 1;
    let mut scheduler = Round::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(1, 1), (1, 1)]);
    threads[0].state = NlThreadState::Waiting;
    assert_eq!(turns(&mut scheduler, &mut threads, 1), [(2, 1)]);
    threads[0].state = NlThreadState::Ready;
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(1, 1), (1, 1)]);
    threads[0].unpin();
    assert_eq!(turns(&mut scheduler, &mut threads, 1), [(2, 1)]);
}

#[test]
fn an_excluded_thread_is_passed_over() {
    let threads = [thread(1, 4, 1), thread(2, 16, 1)];
    let mut scheduler = Round::default();
    assert_eq!(scheduler.next(&threads, 1), Some(1));
    assert_eq!(Round::default().next(&threads[..1], 1), None);
}

const HANDLER: u32 = 0x0200_0000;
const OBJECT: u32 = 0x1000_0000;

/// A machine whose threads 1, 2 and so on are ready on the main core.
fn machine(threads: u32) -> Machine {
    let mut machine = Machine::default();
    for address in 1..=threads {
        machine.add(address, 16, NL_MAIN_THREAD_AFFINITY);
        machine.resume(address);
    }
    machine
}

fn turn(thread: u32) -> Option<Turn> {
    Some(Turn {
        thread,
        callback: None,
    })
}

fn turn_with(thread: u32, argument: u32, owner: u32, alarm: bool) -> Option<Turn> {
    let callback = Callback {
        function: HANDLER,
        argument,
        owner,
        alarm,
    };
    Some(Turn {
        thread,
        callback: Some(callback),
    })
}

#[test]
fn time_skips_to_the_first_sleeper() {
    let (mut machine, mut now) = (machine(2), 100);
    for tick in [900, 500] {
        machine.start_turn(&mut now);
        machine.block_until(0, tick);
        machine.end_turn(true);
    }
    assert_eq!((machine.start_turn(&mut now), now), (turn(2), 500));
    machine.block(2, OBJECT);
    machine.end_turn(true);
    assert_eq!((machine.start_turn(&mut now), now), (turn(1), 900));
    machine.block(1, OBJECT);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), None);
}

#[test]
fn only_a_wait_that_runs_out_counts_as_timed_out() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.block_until(OBJECT, 50);
    machine.wake_waiters(OBJECT);
    machine.end_turn(true);
    machine.start_turn(&mut now);
    assert!(!machine.thread(1).unwrap().timed_out);
    machine.block_until(OBJECT, 50);
    machine.end_turn(true);
    while machine.take_change().is_some() {}
    machine.start_turn(&mut now);
    assert!(machine.thread(1).unwrap().timed_out);
    let change = Change {
        kind: ChangeKind::TimedOut,
        address: 1,
        value: OBJECT.into(),
    };
    assert_eq!(machine.take_change(), Some(change));
}

#[test]
fn a_callback_leaves_its_owner_alone() {
    let (mut machine, mut now) = (machine(2), 0);
    assert_eq!(machine.start_turn(&mut now), turn(1));
    machine.queue_callback(HANDLER, 7, true);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn(2));
    machine.end_turn(true);
    machine.start_turn(&mut now);
    machine.block(1, OBJECT);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(2, 7, 1, false));
    assert!(machine.end_callback());
    assert!(!machine.end_callback());
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn(2));
}

#[test]
fn a_periodic_alarm_borrows_a_waiting_thread_and_gives_it_back() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 100, 40, HANDLER);
    machine.block(1, 0x2000);
    machine.end_turn(true);
    for tick in [100, 140] {
        let next = machine.start_turn(&mut now);
        assert_eq!((next, now), (turn_with(1, OBJECT, 0, true), tick));
        machine.end_callback();
        machine.end_turn(true);
        assert!(machine.thread(1).unwrap().waits_on(0x2000));
    }
    machine.start_turn(&mut now);
    assert!(machine.wake(1));
    machine.end_callback();
    machine.end_turn(true);
    assert!(machine.disarm_alarm(OBJECT));
    assert_eq!(machine.start_turn(&mut now), turn(1));
}

#[test]
fn a_thread_may_be_added_again_once_it_has_ended() {
    let (mut machine, mut now) = (machine(1), 0);
    assert!(!machine.add(1, 5, 1));
    machine.start_turn(&mut now);
    machine.exit();
    machine.end_turn(true);
    assert!(machine.add(1, 5, 1));
    assert_eq!(machine.threads().len(), 1);
}

#[test]
fn an_alarm_passes_a_callback_that_no_thread_can_run() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.queue_callback(HANDLER, 7, false);
    machine.arm_alarm(OBJECT, 100, 0, HANDLER);
    machine.block(1, 0x2000);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(1, OBJECT, 0, true));
    machine.wake(1);
    machine.end_callback();
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(1, 7, 0, false));
}

#[test]
fn a_repeating_alarm_does_not_hide_a_callback_that_waits_for_ever() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 100, 40, HANDLER);
    machine.block(1, 0x2000);
    machine.end_turn(true);
    machine.start_turn(&mut now);
    machine.block(1, 0x3000);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), None);
}

#[test]
fn a_turn_may_not_end_in_whole_code_or_in_its_calls() {
    let mut machine = machine(1);
    assert!(machine.may_end_turn(0x100, 0));
    machine.keep_whole(0x100..0x110);
    for (pc, lr, may_end) in [
        (0xFC, 0, true),
        (0x100, 0, false),
        (0x10C, 0, false),
        (0x110, 0, true),
        (0x900, 0x108, false),
    ] {
        assert_eq!(machine.may_end_turn(pc, lr), may_end, "{pc:#x} {lr:#x}");
    }
}

#[test]
fn sound_callbacks_wait_for_protection_and_interrupts() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.queue_callback(HANDLER, 7, false);

    machine.set_sound_gates(true, 0);
    assert_eq!(machine.start_turn(&mut now), turn(1));
    machine.end_turn(true);

    machine.set_sound_gates(false, 0b111);
    assert_eq!(machine.start_turn(&mut now), turn(1));
    machine.end_turn(true);

    machine.arm_alarm(OBJECT, 0, 0, HANDLER + 4);
    machine.set_sound_gates(true, 0b111);
    assert_eq!(
        machine.start_turn(&mut now),
        Some(Turn {
            thread: 1,
            callback: Some(Callback {
                function: HANDLER + 4,
                argument: OBJECT,
                owner: 0,
                alarm: true,
            }),
        })
    );
    machine.end_callback();
    machine.end_turn(true);

    machine.set_sound_gates(false, 0);
    assert_eq!(machine.start_turn(&mut now), turn_with(1, 7, 0, false));
}

#[test]
fn a_callback_costs_no_core_its_turn() {
    for disabled in [0, 0b001] {
        let (mut machine, mut now) = (Machine::default(), 0);
        for (address, affinity) in [(1, 0b001), (2, 0b010)] {
            assert!(machine.add(address, 16, affinity) && machine.resume(address));
        }
        machine.set_sound_gates(false, disabled);
        let ran: Vec<u32> = (0..4)
            .map(|argument| {
                machine.queue_callback(HANDLER, argument, false);
                let turn = machine.start_turn(&mut now).unwrap();
                machine.end_callback();
                machine.end_turn(true);
                turn.thread
            })
            .collect();
        assert_eq!(ran, [2, 1, 2, 1], "{disabled}");
    }
}

#[test]
fn a_single_alarm_calls_its_handler_once() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 100, 0, HANDLER);
    machine.block(1, 0x2000);
    machine.end_turn(true);
    let next = machine.start_turn(&mut now);
    assert_eq!((next, now), (turn_with(1, OBJECT, 0, true), 100));
    machine.end_callback();
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), None);
}

#[test]
fn a_cancelled_alarm_calls_nothing() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 100, 0, HANDLER);
    assert!(machine.disarm_alarm(OBJECT));
    assert!(!machine.disarm_alarm(OBJECT));
    machine.block(1, 0x2000);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), None);
}

#[test]
fn a_firing_alarm_wakes_the_threads_waiting_on_it() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 5, 0, 0);
    machine.block(1, OBJECT);
    machine.end_turn(true);
    assert_eq!((machine.start_turn(&mut now), now), (turn(1), 5));
}

#[test]
fn a_callback_that_waits_on_a_lent_thread_can_be_woken() {
    let (mut machine, mut now) = (machine(1), 0);
    machine.start_turn(&mut now);
    machine.arm_alarm(OBJECT, 100, 0, HANDLER);
    machine.block(1, 0x2000);
    machine.end_turn(true);
    machine.start_turn(&mut now);
    machine.block(1, 0x3000);
    machine.end_turn(true);
    assert!(machine.wake(1));
    assert_eq!(machine.start_turn(&mut now), turn(1));
    assert!(machine.end_callback());
}

#[test]
fn an_alarm_that_falls_behind_calls_its_handler_once() {
    let (mut machine, mut now) = (machine(1), 1000);
    machine.arm_alarm(OBJECT, 100, 40, HANDLER);
    assert_eq!(machine.start_turn(&mut now), turn_with(1, OBJECT, 0, true));
    machine.end_turn(true);
    now = 2000;
    assert_eq!(machine.start_turn(&mut now), turn(1));
    machine.end_callback();
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(1, OBJECT, 0, true));
    machine.end_callback();
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn(1));
}

#[test]
fn a_thread_that_runs_a_callback_goes_ahead_of_its_core() {
    let (mut machine, mut now) = (machine(2), 0);
    machine.start_turn(&mut now);
    machine.queue_callback(HANDLER, 7, false);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(2, 7, 0, false));
    machine.add(3, 4, NL_MAIN_THREAD_AFFINITY);
    machine.resume(3);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn(2));
    machine.end_callback();
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn(3));
}

#[test]
fn a_sound_callback_waits_for_the_thread_that_the_last_one_woke() {
    let (mut machine, mut now) = (machine(2), 0);
    machine.start_turn(&mut now);
    machine.block(1, OBJECT);
    machine.end_turn(true);
    for argument in [7, 8] {
        machine.queue_callback(HANDLER, argument, false);
    }
    assert_eq!(machine.start_turn(&mut now), turn_with(2, 7, 0, false));
    machine.wake_waiters(OBJECT);
    machine.end_callback();
    machine.end_turn(true);

    assert_eq!(machine.start_turn(&mut now), turn(1));
    machine.block(1, OBJECT);
    machine.end_turn(true);
    assert_eq!(machine.start_turn(&mut now), turn_with(2, 8, 0, false));
}
