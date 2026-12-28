//! Time, settings, loading modules and the rest of the system.

use nl_guest::{Call, Fault, Guest, NlAccess};

use super::mutexes::GHS_ERRNO;
use super::write_checked_word;
use crate::heaps::MEM2_HEAP;
use crate::state::{EXCEPTION_TYPES, NlHeapCall, Shared};
use crate::sys::{self, CALENDAR_TIME_SIZE, OS_SYSTEM_INFO};

const STANDARD_FONT: u32 = 2;
const FONT_ALIGNMENT: u32 = 64;
const INVALID_ALLOCATOR: u32 = 0xBAD1_0017;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSGetSystemTime",
        run: |shared, guest| long_time(shared, guest),
    },
    Call {
        symbol: "OSGetTime",
        run: |shared, guest| long_time(shared, guest),
    },
    Call {
        symbol: "OSGetTick",
        run: |shared, guest| {
            let time = now(shared, guest);
            guest.answer(time as u32)
        },
    },
    Call {
        symbol: "OSTicksToCalendarTime",
        run: |_, guest| {
            let calendar = guest.gpr[5];
            guest
                .memory
                .check_whole(calendar, CALENDAR_TIME_SIZE, NlAccess::Write)?;
            let ticks = u64::from(guest.gpr[3]) << 32 | u64::from(guest.gpr[4]);
            sys::write_calendar_time(guest.memory, calendar, ticks as i64)
        },
    },
    Call {
        symbol: "OSGetSystemInfo",
        run: |_, guest| guest.answer(OS_SYSTEM_INFO),
    },
    Call {
        symbol: "UCOpen",
        run: |_, guest| guest.answer(1),
    },
    Call::answers_zero("UCClose"),
    Call {
        symbol: "UCReadSysConfig",
        run: |state, guest| {
            let language = state.borrow().language;
            let status = sys::uc_read_sys_config(
                guest.memory,
                guest.gpr[3],
                guest.gpr[4],
                guest.gpr[5],
                language,
            )?;
            guest.answer(status)
        },
    },
    Call {
        symbol: "OSGetSharedData",
        run: shared_data,
    },
    Call {
        symbol: "OSDynLoad_Acquire",
        run: |_, guest| {
            let [name, handle] = [guest.gpr[3], guest.gpr[4]];
            if name != 0 && handle != 0 {
                guest.memory.check_whole(handle, 4, NlAccess::Write)?;
            }
            let status = sys::dynload_acquire(guest.memory, name, handle)?;
            guest.answer(status)
        },
    },
    Call {
        symbol: "OSDynLoad_FindExport",
        run: |_, guest| {
            let [handle, is_data, name, address] =
                [guest.gpr[3], guest.gpr[4], guest.gpr[5], guest.gpr[6]];
            if address != 0 {
                guest.memory.check_whole(address, 4, NlAccess::Write)?;
            }
            let status = sys::dynload_find_export(guest.memory, handle, is_data, name, address)?;
            guest.answer(status)
        },
    },
    Call {
        symbol: "OSDynLoad_SetAllocator",
        run: |shared, guest| {
            let [alloc, free] = [guest.gpr[3], guest.gpr[4]];
            if alloc == 0 || free == 0 {
                return guest.answer(INVALID_ALLOCATOR);
            }
            let dynload = &mut shared.borrow_mut().dynload;
            (dynload.alloc, dynload.free) = (alloc, free);
            guest.answer(0)
        },
    },
    Call {
        symbol: "OSSetExceptionCallback",
        run: |shared, guest| {
            let [kind, callback] = [guest.gpr[3], guest.gpr[4]];
            if kind as usize >= EXCEPTION_TYPES {
                return Err(guest
                    .memory
                    .refuse("invalid exception type", kind, NlAccess::Read));
            }
            let slot = &mut shared.borrow_mut().exception_callbacks[kind as usize];
            let previous = std::mem::replace(slot, callback);
            guest.answer(previous)
        },
    },
    Call {
        symbol: "OSEnableHomeButtonMenu",
        run: |shared, guest| {
            shared.borrow_mut().home_button_menu = guest.gpr[3] != 0;
            guest.answer(1)
        },
    },
    Call {
        symbol: "IMEnableDim",
        run: |shared, guest| {
            shared.borrow_mut().dimming = true;
            guest.answer(0)
        },
    },
    Call {
        symbol: "IMDisableDim",
        run: |shared, guest| {
            shared.borrow_mut().dimming = false;
            guest.answer(0)
        },
    },
    Call {
        symbol: "IMIsDimEnabled",
        run: |shared, guest| {
            let dimming = shared.borrow().dimming;
            write_checked_word(guest, guest.gpr[3], u32::from(dimming))?;
            guest.answer(0)
        },
    },
    Call::answers_zero("OSIsDebuggerInitialized"),
    Call::answers_zero("OSIsDebuggerPresent"),
    Call {
        symbol: "__gh_set_errno",
        run: |_, guest| write_checked_word(guest, GHS_ERRNO, guest.gpr[3]),
    },
    Call {
        symbol: "exit",
        run: |_, guest| {
            guest.console.stop_title();
            Ok(())
        },
    },
    Call {
        symbol: "_Exit",
        run: |_, guest| {
            guest.console.stop_title();
            Ok(())
        },
    },
];

/// The scheduler's time, or coreinit's own without one. The scheduler reads
/// that too, so nothing stays borrowed while it is asked.
fn now(shared: &Shared, guest: &mut Guest) -> u64 {
    if guest.console.scheduled() {
        guest.console.ticks()
    } else {
        shared.borrow().ticks
    }
}

fn long_time(shared: &Shared, guest: &mut Guest) -> Result<(), Fault> {
    let time = now(shared, guest);
    guest.gpr[3] = (time >> 32) as u32;
    guest.gpr[4] = time as u32;
    Ok(())
}

/// Hands out the standard font, which is copied into the title's memory the
/// first time.
fn shared_data(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let [kind, address_out, size_out] = [guest.gpr[3], guest.gpr[5], guest.gpr[6]];
    let state = &mut *shared.borrow_mut();
    if kind != STANDARD_FONT || state.font.is_empty() || address_out == 0 || size_out == 0 {
        return guest.answer(0);
    }
    let size = state.font.len() as u32;
    if state.font_address == 0 {
        state.font_address = state.heap(
            guest.memory,
            NlHeapCall::AllocExpanded,
            [MEM2_HEAP, size, FONT_ALIGNMENT],
        )?;
        for (offset, byte) in (0u32..).zip(&state.font) {
            let address = state.font_address.wrapping_add(offset);
            guest.memory.write(address, std::slice::from_ref(byte))?;
        }
    }
    sys::write_shared_font_ptrs(
        guest.memory,
        address_out,
        size_out,
        state.font_address,
        size,
    )?;
    guest.answer(1)
}
