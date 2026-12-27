//! `coreinit` multi-processor task queue state (`MPTask` / `MPTaskQ`).

use std::collections::HashMap;

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const TASK_STATE_INIT: u32 = 1 << 0;
const TASK_STATE_READY: u32 = 1 << 1;
const TASK_STATE_RUN: u32 = 1 << 2;
const TASK_STATE_DONE: u32 = 1 << 3;

const TASKQ_STATE_INIT: u32 = 1 << 0;
const TASKQ_STATE_RUN: u32 = 1 << 1;
const TASKQ_STATE_STOPPING: u32 = 1 << 2;
const TASKQ_STATE_STOP: u32 = 1 << 3;
const TASKQ_STATE_DONE: u32 = 1 << 4;

const TASKQ_SIZE: usize = 0x50;
const TASK_SIZE: usize = 0x2C;

const TASKQ_THIS: u32 = 0x00;
const TASKQ_STATE: u32 = 0x04;
const TASKQ_COUNT: u32 = 0x08;
const TASKQ_READY: u32 = 0x0C;
const TASKQ_RUN: u32 = 0x10;
const TASKQ_DONE_BASE: u32 = 0x14;
const TASKQ_NEXT_BASE: u32 = 0x20;
const TASKQ_END_BASE: u32 = 0x2C;
const TASKQ_QUEUE: u32 = 0x38;
const TASKQ_CAPACITY: u32 = 0x3C;

const TASK_THIS: u32 = 0x00;
const TASK_QUEUE: u32 = 0x04;
const TASK_STATE: u32 = 0x08;
const TASK_FUNC: u32 = 0x0C;
const TASK_DATA: u32 = 0x10;
const TASK_DATA_SIZE: u32 = 0x14;
const TASK_RESULT: u32 = 0x18;
const TASK_CORE: u32 = 0x1C;
const TASK_RUNTIME: u32 = 0x20;
const TASK_USERDATA: u32 = 0x28;

const ACTIVE_CORE: u32 = 1;

struct ActiveTask {
    queue: u32,
    task: u32,
    remaining: u32,
}

#[derive(Default)]
pub struct Tasks {
    running: HashMap<u32, ActiveTask>,
}

pub fn library() -> Module<Tasks> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<Tasks>] = &[
    Call {
        symbol: "MPInitTask",
        run: init_task,
    },
    Call {
        symbol: "MPTermTask",
        run: term_task,
    },
    Call {
        symbol: "MPGetTaskInfo",
        run: get_task_info,
    },
    Call {
        symbol: "MPGetTaskUserData",
        run: get_task_userdata,
    },
    Call {
        symbol: "MPSetTaskUserData",
        run: set_task_userdata,
    },
    Call {
        symbol: "MPInitTaskQ",
        run: init_task_q,
    },
    Call {
        symbol: "MPTermTaskQ",
        run: term_task_q,
    },
    Call {
        symbol: "MPResetTaskQ",
        run: reset_task_q,
    },
    Call {
        symbol: "MPStartTaskQ",
        run: start_task_q,
    },
    Call {
        symbol: "MPRunTasksFromTaskQ",
        run: run_tasks_from_task_q,
    },
    Call {
        symbol: "MPStopTaskQ",
        run: stop_task_q,
    },
    Call {
        symbol: "MPEnqueTask",
        run: enque_task,
    },
    Call {
        symbol: "MPDequeTask",
        run: deque_task,
    },
    Call {
        symbol: "MPGetTaskQInfo",
        run: get_task_q_info,
    },
    Call {
        symbol: "MPWaitTaskQ",
        run: wait_task_q,
    },
    Call {
        symbol: "MPWaitTaskQWithTimeout",
        run: wait_task_q,
    },
];

fn init_task(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (task, func, data, size) = (guest.gpr[3], guest.gpr[4], guest.gpr[5], guest.gpr[6]);
    guest.memory.write(task, &[0u8; TASK_SIZE])?;
    guest.write_word(task.wrapping_add(TASK_THIS), task)?;
    guest.write_word(task.wrapping_add(TASK_STATE), TASK_STATE_INIT)?;
    guest.write_word(task.wrapping_add(TASK_FUNC), func)?;
    guest.write_word(task.wrapping_add(TASK_DATA), data)?;
    guest.write_word(task.wrapping_add(TASK_DATA_SIZE), size)?;
    Ok(())
}

fn term_task(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let task = guest.gpr[3];
    guest.write_word(task.wrapping_add(TASK_QUEUE), 0)?;
    guest.write_word(task.wrapping_add(TASK_STATE), TASK_STATE_INIT)?;
    guest.answer(1)
}

fn get_task_info(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (task, info) = (guest.gpr[3], guest.gpr[4]);
    let state = guest.read_word(task.wrapping_add(TASK_STATE))?;
    let result = guest.read_word(task.wrapping_add(TASK_RESULT))?;
    let core = guest.read_word(task.wrapping_add(TASK_CORE))?;
    let mut runtime = [0u8; 8];
    guest
        .memory
        .read(task.wrapping_add(TASK_RUNTIME), &mut runtime)?;
    guest.write_word(info, state)?;
    guest.write_word(info.wrapping_add(4), result)?;
    guest.write_word(info.wrapping_add(8), core)?;
    guest.memory.write(info.wrapping_add(12), &runtime)?;
    guest.answer(1)
}

fn get_task_userdata(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let value = guest.read_word(guest.gpr[3].wrapping_add(TASK_USERDATA))?;
    guest.answer(value)
}

fn set_task_userdata(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    guest.write_word(guest.gpr[3].wrapping_add(TASK_USERDATA), guest.gpr[4])
}

fn init_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (queue, tasks, capacity) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
    guest.memory.write(queue, &[0u8; TASKQ_SIZE])?;
    guest.write_word(queue.wrapping_add(TASKQ_THIS), queue)?;
    guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_INIT)?;
    guest.write_word(queue.wrapping_add(TASKQ_QUEUE), tasks)?;
    guest.write_word(queue.wrapping_add(TASKQ_CAPACITY), capacity)?;
    Ok(())
}

fn term_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let queue = guest.gpr[3];
    if guest.read_word(queue.wrapping_add(TASKQ_STATE))? == TASKQ_STATE_RUN {
        guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_STOP)?;
        guest.console.wake_waiters(queue);
    }
    guest.answer(1)
}

fn reset_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let queue = guest.gpr[3];
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    if state != TASKQ_STATE_STOP && state != TASKQ_STATE_DONE {
        return guest.answer(0);
    }
    guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_INIT)?;
    guest.write_word(queue.wrapping_add(TASKQ_COUNT), 0)?;
    guest.write_word(queue.wrapping_add(TASKQ_READY), 0)?;
    guest.write_word(queue.wrapping_add(TASKQ_RUN), 0)?;
    for core in 0..3u32 {
        guest.write_word(queue.wrapping_add(TASKQ_DONE_BASE + core * 4), 0)?;
        guest.write_word(queue.wrapping_add(TASKQ_NEXT_BASE + core * 4), 0)?;
        guest.write_word(queue.wrapping_add(TASKQ_END_BASE + core * 4), 0)?;
    }
    guest.answer(1)
}

fn start_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let queue = guest.gpr[3];
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    if state == TASKQ_STATE_INIT || state == TASKQ_STATE_STOP {
        guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_RUN)?;
        guest.console.wake_waiters(queue);
        return guest.answer(1);
    }
    guest.answer(0)
}

fn stop_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let queue = guest.gpr[3];
    if guest.read_word(queue.wrapping_add(TASKQ_STATE))? == TASKQ_STATE_RUN {
        let running = guest.read_word(queue.wrapping_add(TASKQ_RUN))?;
        let next = if running == 0 {
            TASKQ_STATE_STOP
        } else {
            TASKQ_STATE_STOPPING
        };
        guest.write_word(queue.wrapping_add(TASKQ_STATE), next)?;
        guest.console.wake_waiters(queue);
        return guest.answer(1);
    }
    guest.answer(0)
}

fn enque_task(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (queue, task) = (guest.gpr[3], guest.gpr[4]);
    let tstate = guest.read_word(task.wrapping_add(TASK_STATE))?;
    if tstate != TASK_STATE_INIT {
        return guest.answer(0);
    }
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    if state
        & (TASKQ_STATE_INIT
            | TASKQ_STATE_RUN
            | TASKQ_STATE_STOPPING
            | TASKQ_STATE_STOP
            | TASKQ_STATE_DONE)
        == 0
    {
        return guest.answer(0);
    }
    if state == TASKQ_STATE_DONE {
        // Previous batch completed; clear slot indices before queueing the next batch.
        guest.write_word(queue.wrapping_add(TASKQ_COUNT), 0)?;
        guest.write_word(queue.wrapping_add(TASKQ_READY), 0)?;
        guest.write_word(queue.wrapping_add(TASKQ_RUN), 0)?;
        for core in 0..3u32 {
            guest.write_word(queue.wrapping_add(TASKQ_DONE_BASE + core * 4), 0)?;
            guest.write_word(queue.wrapping_add(TASKQ_NEXT_BASE + core * 4), 0)?;
            guest.write_word(queue.wrapping_add(TASKQ_END_BASE + core * 4), 0)?;
        }
    }
    let end_index = guest.read_word(queue.wrapping_add(TASKQ_END_BASE + ACTIVE_CORE * 4))?;
    let capacity = guest.read_word(queue.wrapping_add(TASKQ_CAPACITY))?;
    if end_index >= capacity {
        return guest.answer(0);
    }
    let tasks = guest.read_word(queue.wrapping_add(TASKQ_QUEUE))?;
    let count = guest.read_word(queue.wrapping_add(TASKQ_COUNT))?;
    let ready = guest.read_word(queue.wrapping_add(TASKQ_READY))?;
    guest.write_word(task.wrapping_add(TASK_QUEUE), queue)?;
    guest.write_word(task.wrapping_add(TASK_STATE), TASK_STATE_READY)?;
    guest.write_word(queue.wrapping_add(TASKQ_THIS), queue)?;
    guest.write_word(tasks.wrapping_add(end_index * 4), task)?;
    guest.write_word(
        queue.wrapping_add(TASKQ_END_BASE + ACTIVE_CORE * 4),
        end_index + 1,
    )?;
    guest.write_word(queue.wrapping_add(TASKQ_COUNT), count + 1)?;
    guest.write_word(queue.wrapping_add(TASKQ_READY), ready + 1)?;
    if state == TASKQ_STATE_DONE {
        guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_RUN)?;
        guest.console.wake_waiters(queue);
    }
    guest.answer(1)
}

fn deque_task(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let queue = guest.gpr[3];
    let ready = guest.read_word(queue.wrapping_add(TASKQ_READY))?;
    if ready == 0 {
        return guest.answer(0);
    }
    let tasks = guest.read_word(queue.wrapping_add(TASKQ_QUEUE))?;
    let next_index = guest.read_word(queue.wrapping_add(TASKQ_NEXT_BASE + ACTIVE_CORE * 4))?;
    let task = guest.read_word(tasks.wrapping_add(next_index * 4))?;
    guest.write_word(
        queue.wrapping_add(TASKQ_NEXT_BASE + ACTIVE_CORE * 4),
        next_index + 1,
    )?;
    guest.write_word(queue.wrapping_add(TASKQ_READY), ready - 1)?;
    guest.answer(task)
}

fn get_task_q_info(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (queue, info) = (guest.gpr[3], guest.gpr[4]);
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    let count = guest.read_word(queue.wrapping_add(TASKQ_COUNT))?;
    let ready = guest.read_word(queue.wrapping_add(TASKQ_READY))?;
    let run = guest.read_word(queue.wrapping_add(TASKQ_RUN))?;
    let done = guest.read_word(queue.wrapping_add(TASKQ_DONE_BASE + ACTIVE_CORE * 4))?;
    guest.write_word(info, state)?;
    guest.write_word(info.wrapping_add(4), count)?;
    guest.write_word(info.wrapping_add(8), ready)?;
    guest.write_word(info.wrapping_add(12), run)?;
    guest.write_word(info.wrapping_add(16), done)?;
    guest.answer(1)
}

fn finish_task(guest: &mut Guest, queue: u32, task: u32, result: u32) -> Result<(), Fault> {
    if task != 0 {
        guest.write_word(task.wrapping_add(TASK_RESULT), result)?;
        guest.write_word(task.wrapping_add(TASK_STATE), TASK_STATE_DONE)?;
    }
    let run = guest
        .read_word(queue.wrapping_add(TASKQ_RUN))?
        .saturating_sub(1);
    guest.write_word(queue.wrapping_add(TASKQ_RUN), run)?;
    let done = guest.read_word(queue.wrapping_add(TASKQ_DONE_BASE + ACTIVE_CORE * 4))?;
    let next_done = done.saturating_add(1);
    guest.write_word(
        queue.wrapping_add(TASKQ_DONE_BASE + ACTIVE_CORE * 4),
        next_done,
    )?;
    let total = guest.read_word(queue.wrapping_add(TASKQ_COUNT))?;
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    if total == next_done {
        guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_DONE)?;
        guest.console.wake_waiters(queue);
    } else if state == TASKQ_STATE_STOPPING && run == 0 {
        guest.write_word(queue.wrapping_add(TASKQ_STATE), TASKQ_STATE_STOP)?;
        guest.console.wake_waiters(queue);
    }
    Ok(())
}

fn run_tasks_from_task_q(state: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let thread = guest.console.current_thread();
    let mut ran = false;
    let mut remaining;
    let queue;

    if let Some(result) = guest.console.take_task_result()
        && let Some(active) = state.running.remove(&thread)
    {
        finish_task(guest, active.queue, active.task, result)?;
        queue = active.queue;
        remaining = active.remaining;
        ran = true;
    } else {
        queue = guest.gpr[3];
        let qstate = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
        if qstate != TASKQ_STATE_RUN {
            return guest.answer(u32::from(qstate & TASKQ_STATE_DONE != 0));
        }
        remaining = guest.gpr[4].max(1);
    }

    while remaining > 0 {
        let qstate = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
        if qstate != TASKQ_STATE_RUN {
            break;
        }
        let next_index = guest.read_word(queue.wrapping_add(TASKQ_NEXT_BASE + ACTIVE_CORE * 4))?;
        let end_index = guest.read_word(queue.wrapping_add(TASKQ_END_BASE + ACTIVE_CORE * 4))?;
        if next_index >= end_index {
            break;
        }
        let tasks = guest.read_word(queue.wrapping_add(TASKQ_QUEUE))?;
        let task = guest.read_word(tasks.wrapping_add(next_index * 4))?;
        let ready = guest.read_word(queue.wrapping_add(TASKQ_READY))?;
        let run = guest.read_word(queue.wrapping_add(TASKQ_RUN))?;
        guest.write_word(
            queue.wrapping_add(TASKQ_NEXT_BASE + ACTIVE_CORE * 4),
            next_index + 1,
        )?;
        guest.write_word(queue.wrapping_add(TASKQ_READY), ready.saturating_sub(1))?;
        guest.write_word(queue.wrapping_add(TASKQ_RUN), run.saturating_add(1))?;
        remaining -= 1;

        if task == 0 {
            finish_task(guest, queue, 0, 0)?;
            continue;
        }

        let func = guest.read_word(task.wrapping_add(TASK_FUNC))?;
        let data = guest.read_word(task.wrapping_add(TASK_DATA))?;
        guest.write_word(task.wrapping_add(TASK_CORE), guest.console.core())?;
        if func == 0 {
            finish_task(guest, queue, task, 0)?;
            ran = true;
            continue;
        }
        guest.memory.check(func, 4, NlAccess::Execute)?;
        guest.write_word(task.wrapping_add(TASK_STATE), TASK_STATE_RUN)?;
        state.running.insert(
            thread,
            ActiveTask {
                queue,
                task,
                remaining,
            },
        );
        guest.console.start_task(func, data)?;
        return Ok(());
    }

    guest.answer(u32::from(ran))
}

fn wait_task_q(_: &mut Tasks, guest: &mut Guest) -> Result<(), Fault> {
    let (queue, mask) = (guest.gpr[3], guest.gpr[4]);
    let state = guest.read_word(queue.wrapping_add(TASKQ_STATE))?;
    if state & mask != 0 {
        return guest.answer(1);
    }
    if guest.console.current_thread() == 0 {
        return guest.answer(0);
    }
    guest.console.block_current(queue);
    Ok(())
}
