//! Events and message queues.

use nl_guest::{Call, Fault, Guest, NlAccess};

use super::require_scheduler;
use crate::state::Shared;
use crate::sync::{OS_EVENT_SIZE, OS_MESSAGE_QUEUE_SIZE, Outcome};

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSInitEvent",
        run: |shared, guest| {
            let [event, value, mode] = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
            guest
                .memory
                .check_whole(event, OS_EVENT_SIZE, NlAccess::Write)?;
            shared
                .borrow_mut()
                .sync
                .init_event(guest.memory, event, value != 0, mode)
        },
    },
    Call {
        symbol: "OSResetEvent",
        run: |shared, guest| {
            let event = guest.gpr[3];
            guest
                .memory
                .check_whole(event, OS_EVENT_SIZE, NlAccess::Read)?;
            shared.borrow_mut().sync.reset_event(guest.memory, event)
        },
    },
    Call {
        symbol: "OSSignalEvent",
        run: |shared, guest| signal(shared, guest, false),
    },
    Call {
        symbol: "OSSignalEventAll",
        run: |shared, guest| signal(shared, guest, true),
    },
    Call {
        symbol: "OSWaitEvent",
        run: |shared, guest| wait(shared, guest, false),
    },
    Call {
        symbol: "OSWaitEventWithTimeout",
        run: |shared, guest| wait(shared, guest, true),
    },
    Call {
        symbol: "OSInitMessageQueue",
        run: |shared, guest| {
            let [queue, messages, size] = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
            guest
                .memory
                .check_whole(queue, OS_MESSAGE_QUEUE_SIZE, NlAccess::Write)?;
            shared
                .borrow_mut()
                .sync
                .init_message_queue(guest.memory, queue, messages, size)
        },
    },
    Call {
        symbol: "OSSendMessage",
        run: |shared, guest| pass_message(shared, guest, Direction::Send),
    },
    Call {
        symbol: "OSReceiveMessage",
        run: |shared, guest| pass_message(shared, guest, Direction::Receive),
    },
];

enum Direction {
    Send,
    Receive,
}

/// Faults unless the object in the first argument can be read and written and
/// threads are scheduled.
fn check_object(guest: &mut Guest, size: u32, unscheduled: &str) -> Result<(), Fault> {
    let object = guest.gpr[3];
    guest.memory.check_whole(object, size, NlAccess::Read)?;
    require_scheduler(guest, unscheduled, object, size)?;
    guest.memory.check_whole(object, size, NlAccess::Write)
}

fn finish(guest: &mut Guest, outcome: Outcome, woken: Vec<u32>) -> Result<(), Fault> {
    for thread in woken {
        guest.console.wake_thread(thread);
    }
    match outcome {
        Outcome::Return(value) => {
            if let Some(value) = value {
                guest.gpr[3] = value;
            }
        }
        Outcome::Block(object) => guest.console.block_current(object),
        Outcome::BlockTimed(object, ticks) => guest.console.block_current_timed(object, ticks),
        Outcome::Reschedule(value) => {
            if let Some(value) = value {
                guest.gpr[3] = value;
            }
            guest.console.reschedule();
        }
    }
    Ok(())
}

fn signal(shared: &Shared, guest: &mut Guest, all: bool) -> Result<(), Fault> {
    check_object(guest, OS_EVENT_SIZE, "event requires Cafe scheduler")?;
    let mut woken = Vec::new();
    let outcome =
        shared
            .borrow_mut()
            .sync
            .signal_event(guest.memory, guest.gpr[3], all, &mut woken)?;
    finish(guest, outcome, woken)
}

fn wait(shared: &Shared, guest: &mut Guest, timed: bool) -> Result<(), Fault> {
    check_object(guest, OS_EVENT_SIZE, "event requires Cafe scheduler")?;
    let thread = guest.console.running()?.thread;
    let nanoseconds = u64::from(guest.gpr[5]) << 32 | u64::from(guest.gpr[6]);
    let timed_out = timed && guest.console.take_wait_timeout(thread);
    let priority = guest.console.running()?.priority;
    let outcome = shared.borrow_mut().sync.wait_event(
        guest.memory,
        guest.gpr[3],
        thread,
        priority,
        timed,
        nanoseconds,
        timed_out,
    )?;
    finish(guest, outcome, Vec::new())
}

fn pass_message(shared: &Shared, guest: &mut Guest, direction: Direction) -> Result<(), Fault> {
    check_object(
        guest,
        OS_MESSAGE_QUEUE_SIZE,
        "message queue requires Cafe scheduler",
    )?;
    let [queue, message, flags] = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
    let running = guest.console.running()?;
    let mut woken = Vec::new();
    let pass = match direction {
        Direction::Send => crate::sync::Sync::send_message,
        Direction::Receive => crate::sync::Sync::receive_message,
    };
    let outcome = pass(
        &mut shared.borrow_mut().sync,
        guest.memory,
        queue,
        message,
        flags,
        running.thread,
        running.priority,
        &mut woken,
    )?;
    finish(guest, outcome, woken)
}
