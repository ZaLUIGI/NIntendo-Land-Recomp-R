//! Starting and ending display lists. The runtime records and replays the
//! commands in between.

use nl_guest::{Call, Fault, Guest, NlAccess};

use crate::gpu_state::{NlGx2DisplayList, NlGx2DisplayListContext};
use crate::memory::refuse;
use crate::runtime::Shared;
use crate::trace;

const COMMAND_TOKEN_SIZE: usize = 4;
/// A list longer than this points at a bad size argument.
const SUSPICIOUS_CAPACITY: u32 = 0x1000_0000;
const LARGE_LIST: u32 = 0x10_0000;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2BeginDisplayListEx",
        run: begin,
    },
    Call {
        symbol: "GX2GetCurrentDisplayList",
        run: current,
    },
    Call {
        symbol: "GX2EndDisplayList",
        run: end,
    },
];

fn begin(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (address, capacity) = (guest.gpr[3], guest.gpr[4]);
    if capacity > SUSPICIOUS_CAPACITY {
        eprintln!(
            "INVALIDDL address={address:08X} size={capacity:08X} lr={:08X}",
            guest.lr
        );
    }
    guest.memory.check(address, capacity, NlAccess::Write)?;
    let core = guest.console.core() as usize;
    let gx2 = &mut *shared.borrow_mut();
    let list = &mut gx2.state.display_lists[core];
    let nested = list.active;
    if !nested {
        guest.console.pin_core()?;
    } else {
        let outer = NlGx2DisplayList {
            address: list.address,
            capacity: list.capacity,
            size: list.size,
            profiling: list.profiling,
        };
        let Some(slot) = list.stack.get_mut(list.depth as usize) else {
            let reason = "GX2 display list nesting too deep";
            return Err(refuse(guest.memory, reason, address, NlAccess::Write));
        };
        *slot = outer;
        list.depth += 1;
    }
    gx2.lists.begin(core, nested);
    list.active = true;
    list.address = address;
    list.capacity = capacity;
    list.size = 0;
    list.profiling = guest.gpr[5] != 0;
    if trace::display_lists() {
        eprintln!("DLBEGIN address={address:08X} capacity={capacity}");
    }
    Ok(())
}

fn current(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let core = guest.console.core() as usize;
    let list = shared.borrow().state.display_lists[core];
    if !list.active {
        return guest.answer(0);
    }
    let outputs = [(guest.gpr[3], list.address), (guest.gpr[4], list.capacity)];
    for (output, _) in outputs {
        if output != 0 {
            guest.memory.check(output, 4, NlAccess::Write)?;
        }
    }
    for (output, value) in outputs {
        if output != 0 {
            guest.write_word(output, value)?;
        }
    }
    guest.answer(1)
}

fn end(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let core = guest.console.core() as usize;
    let gx2 = &mut *shared.borrow_mut();
    let list: &mut NlGx2DisplayListContext = &mut gx2.state.display_lists[core];
    let (address, size) = (list.address, list.size);
    if size > LARGE_LIST && trace::pools() {
        eprintln!(
            "LARGEDL address={address:08X} capacity={:08X} size={size:08X}",
            list.capacity
        );
    }
    let nested = list.depth != 0;
    let id = gx2.lists.end(core, address, size, nested);
    for offset in (0..size).step_by(COMMAND_TOKEN_SIZE) {
        guest.write_word(address.wrapping_add(offset), id)?;
    }
    if trace::display_lists() {
        eprintln!("DLEND size={size}");
    }
    if nested {
        list.depth -= 1;
        let outer = list.stack[list.depth as usize];
        list.address = outer.address;
        list.capacity = outer.capacity;
        list.size = outer.size;
        list.profiling = outer.profiling;
    } else {
        list.active = false;
        list.address = 0;
        list.capacity = 0;
        list.size = 0;
        list.profiling = false;
        guest.console.unpin_core()?;
    }
    guest.answer(size)
}
