//! Threads: creating, ending, waiting for one another and asking about them.

use nl_guest::{Call, Fault, Guest, NlAccess, NlNewThread, NlThreadStatus};

use super::{read_checked_word, require_scheduler, require_scheduler_here, write_checked_word};
use crate::state::Shared;
use crate::sys::{
    self, OS_THREAD_ATTR_OFFSET, OS_THREAD_SIZE, OS_THREAD_SUSPEND_OFFSET, RENDEZVOUS_SIZE,
    THREAD_QUEUE_SIZE, ThreadCreateParams, ThreadInit,
};

const MAIN_CORE: u32 = 1;
const DETACHED: u8 = 0x8;
const EXIT_VALUE_OFFSET: u32 = 0x334;
pub(super) const JOIN_QUEUE_OFFSET: u32 = 0x368;
const STACK_HEADROOM: u32 = 8;
/// What a new thread keeps of its creator's floating-point control.
const INHERITED_FLOAT_CONTROL: u32 = 0xF8;
const NON_IEEE_MODE: u32 = 4;
const UNKNOWN_RENDEZVOUS_WIDTH: u32 = 0x10;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSCreateThread",
        run: create,
    },
    Call {
        symbol: "OSExitThread",
        run: exit,
    },
    Call {
        symbol: "OSJoinThread",
        run: join,
    },
    Call {
        symbol: "OSResumeThread",
        run: resume,
    },
    Call {
        symbol: "OSSetThreadAffinity",
        run: set_affinity,
    },
    Call {
        symbol: "OSYieldThread",
        run: |_, guest| {
            require_scheduler_here(guest, "thread yield requires Cafe scheduler")?;
            guest.console.reschedule();
            Ok(())
        },
    },
    Call {
        symbol: "OSSleepTicks",
        run: sleep,
    },
    Call {
        symbol: "OSGetCoreId",
        run: |_, guest| {
            require_scheduler_here(guest, "core id requires Cafe scheduler")?;
            let core = guest.console.running()?.core;
            guest.answer(core)
        },
    },
    Call {
        symbol: "OSGetMainCoreId",
        run: |_, guest| guest.answer(MAIN_CORE),
    },
    Call {
        symbol: "OSGetCurrentThread",
        run: |_, guest| {
            require_scheduler_here(guest, "current thread requires Cafe scheduler")?;
            let thread = guest.console.running()?.thread;
            guest.answer(thread)
        },
    },
    Call {
        symbol: "OSGetThreadPriority",
        run: |_, guest| {
            let thread = guest.gpr[3];
            guest
                .memory
                .check_whole(thread, OS_THREAD_SIZE, NlAccess::Read)?;
            let priority = sys::get_thread_priority(guest.memory, thread)?;
            guest.answer(priority)
        },
    },
    Call {
        symbol: "OSSetThreadName",
        run: |_, guest| sys::set_thread_name(guest.memory, guest.gpr[3], guest.gpr[4]),
    },
    Call {
        symbol: "OSGetThreadSpecific",
        run: |_, guest| {
            let index = guest.gpr[3];
            require_scheduler(guest, "invalid thread-specific id", index, 4)?;
            let thread = guest.console.running()?.thread;
            let value = sys::get_thread_specific(guest.memory, thread, index)?;
            guest.answer(value)
        },
    },
    Call {
        symbol: "OSSetThreadSpecific",
        run: |_, guest| {
            let index = guest.gpr[3];
            require_scheduler(guest, "invalid thread-specific id", index, 4)?;
            let thread = guest.console.running()?.thread;
            sys::set_thread_specific(guest.memory, thread, index, guest.gpr[4])
        },
    },
    Call {
        symbol: "OSInitThreadQueue",
        run: |_, guest| {
            let queue = guest.gpr[3];
            guest
                .memory
                .check_whole(queue, THREAD_QUEUE_SIZE, NlAccess::Write)?;
            sys::init_thread_queue(guest.memory, queue)
        },
    },
    Call {
        symbol: "OSInitRendezvous",
        run: |_, guest| {
            let rendezvous = guest.gpr[3];
            guest
                .memory
                .check_whole(rendezvous, RENDEZVOUS_SIZE, NlAccess::Write)?;
            sys::init_rendezvous(guest.memory, rendezvous)
        },
    },
    Call {
        symbol: "OSWaitRendezvous",
        run: wait_rendezvous,
    },
];

fn create(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    require_scheduler_here(guest, "thread creation requires Cafe scheduler")?;
    let [
        thread,
        entry,
        argc,
        argv,
        stack,
        stack_size,
        priority,
        attributes,
    ] = std::array::from_fn(|index| guest.gpr[3 + index]);
    if guest.console.thread_state(thread) == NlThreadStatus::Live {
        return Err(guest.memory.refuse_sized(
            "duplicate OSThread",
            thread,
            OS_THREAD_SIZE,
            NlAccess::Write,
        ));
    }
    let params = ThreadCreateParams {
        thread,
        entry,
        stack,
        stack_size,
        priority: priority as i32,
        attributes: attributes as u8,
        caller_thread: guest.console.running()?.thread,
    };
    let layout = sys::validate_create_thread(guest.memory, &params)?;
    let Some(lr) = shared.borrow().exit_thread else {
        return Err(guest
            .memory
            .refuse("missing OSExitThread import", entry, NlAccess::Execute));
    };
    let new = NlNewThread {
        thread,
        entry,
        lr,
        sp: layout.aligned_stack.wrapping_sub(STACK_HEADROOM),
        r2: guest.gpr[2],
        argc,
        argv,
        r13: guest.gpr[13],
        fpscr: NON_IEEE_MODE | (guest.console.float_control() & INHERITED_FLOAT_CONTROL),
        priority: params.priority,
        affinity: layout.affinity,
    };
    let init = ThreadInit {
        thread,
        entry,
        lr,
        argc,
        argv,
        stack,
        stack_end: layout.stack_end,
        sp: new.sp,
        r2: new.r2,
        r13: new.r13,
        fpscr: new.fpscr,
        priority: new.priority,
        thread_id: shared.borrow().next_thread_id,
        attributes: layout.attributes,
        affinity: layout.affinity,
    };
    sys::write_thread_struct(guest.memory, &init)?;
    guest.console.add_suspended_thread(&new)?;
    let mut state = shared.borrow_mut();
    state.next_thread_id = state.next_thread_id.wrapping_add(1);
    guest.answer(1)
}

/// Returning from a callback replaces the thread's registers, so nothing
/// touches them afterwards.
fn exit(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    require_scheduler_here(guest, "thread exit requires Cafe scheduler")?;
    let value = guest.gpr[3] as i32;
    guest.console.leave_thread(value);
    Ok(())
}

fn known_thread(guest: &mut Guest, thread: u32) -> Result<NlThreadStatus, Fault> {
    let state = guest.console.thread_state(thread);
    if !guest.console.scheduled() || state == NlThreadStatus::Unknown {
        return Err(guest.memory.refuse_sized(
            "unknown Cafe thread",
            thread,
            OS_THREAD_SIZE,
            NlAccess::Read,
        ));
    }
    Ok(state)
}

fn join(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (thread, value_out) = (guest.gpr[3], guest.gpr[4]);
    if known_thread(guest, thread)? != NlThreadStatus::Ended {
        let mut attributes = [0];
        guest
            .memory
            .read(thread.wrapping_add(OS_THREAD_ATTR_OFFSET), &mut attributes)?;
        if attributes[0] & DETACHED != 0 {
            return guest.answer(0);
        }
        guest.console.running()?;
        guest
            .console
            .block_current(thread.wrapping_add(JOIN_QUEUE_OFFSET));
        return Ok(());
    }
    if value_out != 0 {
        let value = read_checked_word(guest, thread.wrapping_add(EXIT_VALUE_OFFSET))?;
        write_checked_word(guest, value_out, value)?;
    }
    guest.answer(1)
}

fn resume(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let thread = guest.gpr[3];
    let counter = thread.wrapping_add(OS_THREAD_SUSPEND_OFFSET);
    guest.memory.check_whole(counter, 4, NlAccess::Read)?;
    guest.memory.check_whole(counter, 4, NlAccess::Write)?;
    known_thread(guest, thread)?;
    let previous = sys::resume_thread_counter(guest.memory, thread)?;
    guest.gpr[3] = previous;
    if previous == 1 {
        guest.console.resume_thread(thread);
        guest.console.reschedule();
    }
    Ok(())
}

fn set_affinity(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (thread, affinity) = (guest.gpr[3], guest.gpr[4] as u8);
    guest.memory.check_whole(
        thread.wrapping_add(OS_THREAD_ATTR_OFFSET),
        1,
        NlAccess::Write,
    )?;
    sys::set_thread_affinity(guest.memory, thread, affinity)?;
    if guest.console.thread_state(thread) != NlThreadStatus::Unknown {
        guest.console.set_affinity(thread, affinity);
    }
    guest.answer(1)
}

fn sleep(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    require_scheduler_here(guest, "sleep requires Cafe scheduler")?;
    let ticks = (u64::from(guest.gpr[3]) << 32 | u64::from(guest.gpr[4])) as i64;
    if ticks > 0 {
        guest.console.running()?;
        guest.console.sleep(ticks as u64);
    }
    Ok(())
}

fn wait_rendezvous(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (rendezvous, core_mask) = (guest.gpr[3], guest.gpr[4]);
    require_scheduler(
        guest,
        "rendezvous requires Cafe scheduler",
        rendezvous,
        UNKNOWN_RENDEZVOUS_WIDTH,
    )?;
    for access in [NlAccess::Read, NlAccess::Write] {
        guest
            .memory
            .check_whole(rendezvous, RENDEZVOUS_SIZE, access)?;
    }
    let core = guest.console.running()?.core;
    if !sys::wait_rendezvous(guest.memory, rendezvous, core, core_mask)? {
        guest.console.block_current(rendezvous);
        return Ok(());
    }
    guest.console.wake_waiters(rendezvous);
    guest.answer(1)
}
