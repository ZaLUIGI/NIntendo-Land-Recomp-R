use super::*;

fn thread(address: u32, priority: i32, affinity: u8) -> NlThread {
    NlThread {
        address,
        priority,
        ready_order: address.into(),
        affinity,
        pinned_core: 0xFF,
        ready: true,
    }
}

/// The addresses and cores of the next `count` turns, with every thread
/// staying ready.
fn turns(scheduler: &mut NlScheduler, threads: &mut [NlThread], count: u64) -> Vec<(u32, u32)> {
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
    let order = turns(&mut NlScheduler::default(), &mut threads, 4);
    assert_eq!(order, [(2, 1), (1, 0), (3, 2), (2, 1)]);
}

#[test]
fn importance_wins_and_equals_take_turns() {
    let mut threads = [thread(1, 16, 1), thread(2, 4, 1), thread(3, 4, 1)];
    let order = turns(&mut NlScheduler::default(), &mut threads, 4);
    assert_eq!(order, [(2, 0), (3, 0), (2, 0), (3, 0)]);
}

#[test]
fn a_thread_runs_once_per_round_even_if_any_core_will_do() {
    let mut threads = [thread(1, 4, 7), thread(2, 16, 7)];
    let order = turns(&mut NlScheduler::default(), &mut threads, 3);
    assert_eq!(order, [(1, 1), (2, 0), (1, 1)]);
}

#[test]
fn the_main_thread_stays_on_the_main_core() {
    let mut threads = [thread(1, 16, NL_MAIN_THREAD_AFFINITY), thread(2, 4, 2)];
    let mut scheduler = NlScheduler::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(2, 1), (2, 1)]);
    threads[1].ready = false;
    scheduler.woken = 1;
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(1, 1), (1, 1)]);
}

#[test]
fn a_woken_thread_goes_first_and_keeps_lesser_ones_off_its_core() {
    let mut threads = [thread(1, 16, 2), thread(2, 10, 4), thread(3, 17, 4)];
    let mut scheduler = NlScheduler::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 1), [(1, 1)]);
    scheduler.woken = 2;
    let order = turns(&mut scheduler, &mut threads, 4);
    assert_eq!(order, [(2, 2), (1, 1), (2, 2), (1, 1)]);
}

#[test]
fn a_woken_thread_waits_for_a_more_important_one() {
    let mut threads = [thread(1, 16, 2), thread(2, 10, 4), thread(3, 4, 4)];
    let mut scheduler = NlScheduler::default();
    turns(&mut scheduler, &mut threads, 1);
    scheduler.woken = 2;
    let order = turns(&mut scheduler, &mut threads, 4);
    assert!(order.iter().all(|&(address, _)| address != 2));
}

#[test]
fn a_pinned_core_is_closed_to_others() {
    let mut threads = [thread(1, 16, 7), thread(2, 4, 2)];
    threads[0].pinned_core = 1;
    let mut scheduler = NlScheduler::default();
    assert_eq!(turns(&mut scheduler, &mut threads, 2), [(1, 1), (1, 1)]);
    threads[0].ready = false;
    assert_eq!(scheduler.next(&threads, 0), None);
    threads[0].pinned_core = 0xFF;
    assert_eq!(turns(&mut scheduler, &mut threads, 1), [(2, 1)]);
}

#[test]
fn an_excluded_thread_is_passed_over() {
    let threads = [thread(1, 4, 1), thread(2, 16, 1)];
    let mut scheduler = NlScheduler::default();
    assert_eq!(scheduler.next(&threads, 1), Some(1));
    assert_eq!(NlScheduler::default().next(&threads[..1], 1), None);
}
