//! Mutexes, and the locks of the compiler's C library built on them.

use nl_guest::{Call, Fault, Guest, NlAccess};

use super::{read_checked_word, require_scheduler, write_checked_word};
use crate::heaps::MEM2_HEAP;
use crate::state::{NlHeapCall, Shared, check_mutex_alignment};
use crate::sync::{OS_MUTEX_SIZE, Outcome};
use crate::sys::{self, GHS_IOB_COUNT, GHS_IOB_ENTRY_SIZE};

/// The mutex the C library locks its streams with.
pub const GHS_MUTEX: u32 = 0x0100_0D40;
const GHS_IOB: u32 = 0x0101_0000;
const GHS_FLOCKS: u32 = GHS_IOB + GHS_IOB_ENTRY_SIZE * GHS_IOB_COUNT;
pub const GHS_ERRNO: u32 = GHS_FLOCKS + GHS_IOB_COUNT * 4;
const GHS_MUTEX_ALIGNMENT: u32 = 8;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSInitMutex",
        run: |shared, guest| shared.borrow_mut().init_mutex(guest.memory, guest.gpr[3]),
    },
    Call {
        symbol: "OSLockMutex",
        run: |shared, guest| lock_in_order(shared, guest, guest.gpr[3]),
    },
    Call {
        symbol: "OSTryLockMutex",
        run: |shared, guest| try_lock(shared, guest, guest.gpr[3]),
    },
    Call {
        symbol: "OSUnlockMutex",
        run: |shared, guest| unlock_in_order(shared, guest, guest.gpr[3]),
    },
    Call {
        symbol: "__ghsLock",
        run: |shared, guest| lock(shared, guest, GHS_MUTEX),
    },
    Call {
        symbol: "__ghsUnlock",
        run: |shared, guest| unlock(shared, guest, GHS_MUTEX),
    },
    Call {
        symbol: "__ghs_flock_file",
        run: |shared, guest| {
            check_file_lock(guest)?;
            lock(shared, guest, GHS_MUTEX)
        },
    },
    Call {
        symbol: "__ghs_funlock_file",
        run: |shared, guest| {
            check_file_lock(guest)?;
            unlock(shared, guest, GHS_MUTEX)
        },
    },
    Call {
        symbol: "__ghs_flock_destroy",
        run: |_, guest| check_file_lock(guest),
    },
    Call {
        symbol: "__ghs_flock_ptr",
        run: |shared, guest| {
            let file = guest.gpr[3];
            let alias = shared.borrow().iob_alias;
            match sys::ghs_flock_ptr(GHS_IOB, alias, file, GHS_FLOCKS) {
                Some(flock) => guest.answer(flock),
                None => Err(guest.memory.refuse_sized(
                    "invalid GHS file pointer",
                    file,
                    GHS_IOB_ENTRY_SIZE,
                    NlAccess::Read,
                )),
            }
        },
    },
    Call {
        symbol: "__ghs_mtx_init",
        run: create_library_mutex,
    },
    Call {
        symbol: "__ghs_mtx_dst",
        run: destroy_library_mutex,
    },
    Call {
        symbol: "__ghs_mtx_lock",
        run: |shared, guest| {
            let mutex = pointed_mutex(guest)?;
            lock(shared, guest, mutex)
        },
    },
    Call {
        symbol: "__ghs_mtx_unlock",
        run: |shared, guest| {
            let mutex = pointed_mutex(guest)?;
            unlock(shared, guest, mutex)
        },
    },
];

fn check_readable(guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    check_mutex_alignment(guest.memory, mutex)?;
    guest
        .memory
        .check_whole(mutex, OS_MUTEX_SIZE, NlAccess::Read)
}

/// Locks for the code that has to take another mutex first.
fn lock_in_order(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    let ([pointer, offset], [locked, _]) = {
        let rule = &shared.borrow().lock_first;
        (rule.path, rule.returns)
    };
    let thread = guest.console.current_thread();
    let holds = |shared: &Shared| {
        let held = &shared.borrow().lock_first.held;
        held.iter().any(|&(holder, _)| holder == thread)
    };
    // A call that had to wait comes here again.
    if locked != 0 && guest.lr == locked && !holds(shared) {
        let object = guest.read_word(pointer)?;
        if object != 0 {
            let first = object.wrapping_add(offset);
            if !take(shared, guest, first)? {
                return Ok(());
            }
            shared.borrow_mut().lock_first.held.push((thread, first));
        }
    }
    lock(shared, guest, mutex)
}

fn unlock_in_order(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    unlock(shared, guest, mutex)?;
    let thread = guest.console.current_thread();
    let first = {
        let rule = &mut shared.borrow_mut().lock_first;
        let place = rule.held.iter().position(|&(holder, _)| holder == thread);
        let place = place.filter(|_| guest.lr == rule.returns[1]);
        place.map(|place| rule.held.swap_remove(place).1)
    };
    first.map_or(Ok(()), |first| unlock(shared, guest, first))
}

fn lock(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    take(shared, guest, mutex).map(|_| ())
}

/// False if the thread has to wait and call again.
fn take(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<bool, Fault> {
    check_readable(guest, mutex)?;
    require_scheduler(guest, "mutex requires Cafe scheduler", mutex, OS_MUTEX_SIZE)?;
    let running = guest.console.running()?;
    let outcome = shared.borrow_mut().sync.lock_mutex(
        guest.memory,
        mutex,
        running.thread,
        running.priority,
    )?;
    if let Outcome::Block(object) = outcome {
        guest.console.block_current(object);
        return Ok(false);
    }
    Ok(true)
}

fn try_lock(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    check_readable(guest, mutex)?;
    require_scheduler(guest, "mutex requires Cafe scheduler", mutex, OS_MUTEX_SIZE)?;
    guest
        .memory
        .check_whole(mutex, OS_MUTEX_SIZE, NlAccess::Write)?;
    let thread = guest.console.running()?.thread;
    let locked = shared
        .borrow_mut()
        .sync
        .try_lock_mutex(guest.memory, mutex, thread)?;
    guest.answer(locked)
}

fn unlock(shared: &Shared, guest: &mut Guest, mutex: u32) -> Result<(), Fault> {
    check_readable(guest, mutex)?;
    require_scheduler(guest, "mutex unlock by non-owner", mutex, OS_MUTEX_SIZE)?;
    let thread = guest.console.running()?.thread;
    let mut woken = Vec::new();
    shared
        .borrow_mut()
        .sync
        .unlock_mutex(guest.memory, mutex, thread, &mut woken)?;
    for thread in woken {
        guest.console.wake_thread(thread);
    }
    Ok(())
}

fn check_file_lock(guest: &mut Guest) -> Result<(), Fault> {
    let index = guest.gpr[3];
    if index >= GHS_IOB_COUNT {
        return Err(guest
            .memory
            .refuse("invalid GHS file lock index", index, NlAccess::Read));
    }
    Ok(())
}

fn check_pointer_alignment(guest: &mut Guest, pointer: u32) -> Result<(), Fault> {
    if pointer & 3 != 0 {
        return Err(guest.memory.refuse(
            "invalid GHS mutex pointer alignment",
            pointer,
            NlAccess::Read,
        ));
    }
    Ok(())
}

/// The mutex whose address is at the address in the first argument.
fn pointed_mutex(guest: &mut Guest) -> Result<u32, Fault> {
    let pointer = guest.gpr[3];
    check_pointer_alignment(guest, pointer)?;
    read_checked_word(guest, pointer)
}

fn create_library_mutex(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let pointer = guest.gpr[3];
    check_pointer_alignment(guest, pointer)?;
    guest.memory.check_whole(pointer, 4, NlAccess::Write)?;
    let mut state = shared.borrow_mut();
    let mutex = state.heap(
        guest.memory,
        NlHeapCall::AllocExpanded,
        [MEM2_HEAP, OS_MUTEX_SIZE, GHS_MUTEX_ALIGNMENT],
    )?;
    if mutex == 0 {
        return Err(guest
            .memory
            .refuse("GHS mutex heap exhausted", MEM2_HEAP, NlAccess::Read));
    }
    state.init_mutex(guest.memory, mutex)?;
    guest.write_word(pointer, mutex)
}

fn destroy_library_mutex(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let pointer = guest.gpr[3];
    let mutex = pointed_mutex(guest)?;
    let mut state = shared.borrow_mut();
    state.sync.erase_mutex(guest.memory, mutex)?;
    state.heap(
        guest.memory,
        NlHeapCall::FreeExpanded,
        [MEM2_HEAP, mutex, 0],
    )?;
    write_checked_word(guest, pointer, 0)
}
