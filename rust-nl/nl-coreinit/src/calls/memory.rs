//! Copying, filling and unpacking memory, and the data cache.

use nl_guest::{Call, Fault, Guest, NlAccess};

use crate::memory_ops;
use crate::state::Shared;
use crate::sys;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "OSBlockMove",
        run: |_, guest| copy(guest),
    },
    Call {
        symbol: "memmove",
        run: |_, guest| copy(guest),
    },
    Call {
        symbol: "memcpy",
        run: |_, guest| copy(guest),
    },
    Call {
        symbol: "OSBlockSet",
        run: |_, guest| fill(guest),
    },
    Call {
        symbol: "memset",
        run: |_, guest| fill(guest),
    },
    Call {
        symbol: "DCZeroRange",
        run: |_, guest| memory_ops::memset(guest.memory, guest.gpr[3], 0, guest.gpr[4]),
    },
    Call::ignored("OSMemoryBarrier"),
    Call {
        symbol: "DCFlushRange",
        run: |_, guest| check_cached_range(guest),
    },
    Call {
        symbol: "DCFlushRangeNoSync",
        run: |_, guest| check_cached_range(guest),
    },
    Call {
        symbol: "DCStoreRange",
        run: |_, guest| check_cached_range(guest),
    },
    Call {
        symbol: "DCStoreRangeNoSync",
        run: |_, guest| check_cached_range(guest),
    },
    Call {
        symbol: "DCInvalidateRange",
        run: |_, guest| check_cached_range(guest),
    },
    Call {
        symbol: "OSIsAddressRangeDCValid",
        run: |_, guest| {
            let valid = sys::is_address_range_dc_valid(guest.gpr[3], guest.gpr[4]);
            guest.answer(u32::from(valid))
        },
    },
];

pub const RUNTIME_CALLS: &[Call<()>] = &[Call {
    symbol: "Yaz0Decompress",
    run: |_, guest| memory_ops::yaz0_decompress(guest.memory, guest.gpr[3], guest.gpr[4]),
}];

fn copy(guest: &mut Guest) -> Result<(), Fault> {
    memory_ops::memmove(guest.memory, guest.gpr[3], guest.gpr[4], guest.gpr[5])
}

fn fill(guest: &mut Guest) -> Result<(), Fault> {
    memory_ops::memset(guest.memory, guest.gpr[3], guest.gpr[4] as u8, guest.gpr[5])
}

/// The CPU and the GPU see the same memory, so a cache call only has to fault
/// like the console's on a bad range.
fn check_cached_range(guest: &mut Guest) -> Result<(), Fault> {
    guest
        .memory
        .check(guest.gpr[3], guest.gpr[4], NlAccess::Read)
}
