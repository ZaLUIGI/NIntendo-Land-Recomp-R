//! Setup, timing, buffer swaps and cache invalidation.

use nl_guest::{Call, Fault, Guest, NlAccess};

use crate::gpu_state::{NlGx2Invalidate, NlGx2State};
use crate::init::parse_init;
use crate::runtime::{Event, Shared, notify, state_mut};
use crate::state;
use crate::written::Written;

const BUS_CLOCK_SPEED: u64 = 248_625_000;
const VSYNC_TICKS: u64 = BUS_CLOCK_SPEED / 60;
/// What a cycle reads as until the graphics chip gets there.
const NOT_REACHED: u64 = u64::MAX;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2Init",
        run: init,
    },
    Call {
        symbol: "GX2SampleTopGPUCycle",
        run: sample_gpu_cycle,
    },
    Call {
        symbol: "GX2SampleBottomGPUCycle",
        run: sample_gpu_cycle,
    },
    Call {
        symbol: "GX2Flush",
        run: |shared, _| {
            flush(&mut state_mut(shared));
            Ok(())
        },
    },
    Call {
        symbol: "GX2DrawDone",
        run: |shared, guest| {
            flush(&mut state_mut(shared));
            let listener = shared.borrow().listener();
            if let Some(listener) = listener {
                listener.finish();
            }
            guest.answer(1)
        },
    },
    Call {
        symbol: "GX2WaitForVsync",
        run: wait_for_vsync,
    },
    Call {
        symbol: "GX2SwapScanBuffers",
        run: swap_scan_buffers,
    },
    Call {
        symbol: "GX2GetSwapStatus",
        run: swap_status,
    },
    Call {
        symbol: "GX2SetSwapInterval",
        run: |shared, guest| {
            state_mut(shared).swap_interval = guest.gpr[3];
            Ok(())
        },
    },
    Call {
        symbol: "GX2GetSwapInterval",
        run: |shared, guest| {
            let interval = state_mut(shared).swap_interval;
            guest.answer(interval)
        },
    },
    Call {
        symbol: "GX2TempGetGPUVersion",
        run: |_, guest| guest.answer(state::gpu_version()),
    },
    Call {
        symbol: "GX2Invalidate",
        run: invalidate,
    },
    Call {
        symbol: "GX2CalcGeometryShaderInputRingBufferSize",
        run: ring_buffer_size,
    },
    Call {
        symbol: "GX2CalcGeometryShaderOutputRingBufferSize",
        run: ring_buffer_size,
    },
];

fn init(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let params = parse_init(guest.memory, guest.gpr[3])?;
    let mut gx2 = shared.borrow_mut();
    gx2.bindings.clear();
    gx2.contexts.clear();
    gx2.written = Written::default();
    gx2.state = NlGx2State::initialized(params);
    Ok(())
}

/// The title retires parts of its command ring once the sampled cycle is in
/// the past, so it stays in the future until the drawing up to here is done.
fn sample_gpu_cycle(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let cycle = if guest.console.scheduled() {
        guest.console.ticks()
    } else {
        1
    };
    let address = guest.gpr[3];
    let listener = shared.borrow().listener();
    if let Some(listener) = listener {
        guest.memory.write(address, &NOT_REACHED.to_be_bytes())?;
        if listener.stamp(address, cycle) {
            return Ok(());
        }
    }
    guest.memory.write(address, &cycle.to_be_bytes())
}

fn flush(state: &mut NlGx2State) {
    state.flush_count = state.flush_count.wrapping_add(1);
}

fn wait_for_vsync(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let scheduled = guest.console.scheduled();
    let mut state = state_mut(shared);
    state.vsync_wait_count = state.vsync_wait_count.wrapping_add(1);
    state.last_vsync = if scheduled {
        guest.console.ticks().max(1)
    } else {
        state.vsync_wait_count
    };
    if scheduled {
        guest.console.sleep(VSYNC_TICKS);
    }
    Ok(())
}

fn swap_scan_buffers(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    {
        let mut state = state_mut(shared);
        state.swap_count = state.swap_count.wrapping_add(1);
        state.flip_count = state.flip_count.wrapping_add(1);
        state.last_flip = if guest.console.scheduled() {
            guest.console.ticks().max(1)
        } else {
            u64::from(state.swap_count)
        };
    }
    notify(shared, guest.memory, guest.console, Event::SwapScanBuffers)
}

fn swap_status(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let outputs = [guest.gpr[3], guest.gpr[4], guest.gpr[5], guest.gpr[6]];
    for (address, length) in outputs.into_iter().zip([4, 4, 8, 8]) {
        if address != 0 {
            guest.memory.check(address, length, NlAccess::Write)?;
        }
    }
    let state = state_mut(shared);
    let [swaps, flips, last_flip, last_vsync] = outputs;
    for (address, value) in [(swaps, state.swap_count), (flips, state.flip_count)] {
        if address != 0 {
            guest.write_word(address, value)?;
        }
    }
    for (address, value) in [(last_flip, state.last_flip), (last_vsync, state.last_vsync)] {
        if address != 0 {
            guest.memory.write(address, &value.to_be_bytes())?;
        }
    }
    Ok(())
}

fn invalidate(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (mode, buffer, size) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
    let Some(aligned_size) = state::validate_invalidate(guest.memory, mode, buffer, size)? else {
        return Ok(());
    };
    let mut gx2 = shared.borrow_mut();
    gx2.state.last_invalidate = NlGx2Invalidate {
        valid: true,
        count: gx2.state.last_invalidate.count.wrapping_add(1),
        mode,
        buffer,
        size,
        aligned_size,
    };
    if size != 0 {
        gx2.invalidates.push_back((buffer, size));
        // Only CPU writes (0x40) touching textures (0x02) or generic CPU (0x40) invalidate RAM textures.
        if (mode & 0x40 != 0) && (mode & 0x02 != 0 || mode == 0x40) {
            gx2.texture_invalidates.push_back((buffer, size));
        }
    }
    Ok(())
}

fn ring_buffer_size(_: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    guest.answer(state::calc_gs_ring_buffer_size(guest.gpr[3]))
}
