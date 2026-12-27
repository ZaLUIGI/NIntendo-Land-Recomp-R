//! Draws, clears and surface copies, which the runtime is told about.

use nl_guest::{Call, Fault, Guest, NlAccess};

use super::arguments::floats;
use crate::buffers::clear_color_surface;
use crate::gpu_state::NlGx2Draw;
use crate::memory::{COLOR_BUFFER_BYTES, DEPTH_BUFFER_BYTES};
use crate::runtime::{Event, Shared, notify, state_mut};
use crate::state::validate_indexed_draw;
use crate::surface_copy::{SliceOf, copy_surface};

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2DrawEx",
        run: draw,
    },
    Call {
        symbol: "GX2DrawIndexedEx",
        run: draw_indexed,
    },
    Call {
        symbol: "GX2ClearColor",
        run: clear_color,
    },
    Call {
        symbol: "GX2ClearBuffersEx",
        run: clear_buffers,
    },
    Call {
        symbol: "GX2ClearDepthStencilEx",
        run: clear_depth_stencil,
    },
    Call {
        symbol: "GX2CopySurface",
        run: copy,
    },
    Call {
        symbol: "GX2ResolveAAColorBuffer",
        run: |shared, guest| {
            let [source, to, level, slice] = std::array::from_fn(|index| guest.gpr[3 + index]);
            state_mut(shared)
                .last_surface_copy
                .set([source, 0, 0, to, level, slice]);
            notify(shared, guest.memory, guest.console, Event::CopySurface)
        },
    },
];

fn count_draw(shared: &mut Shared, guest: &mut Guest, draw: NlGx2Draw) -> Result<(), Fault> {
    {
        let mut state = state_mut(shared);
        state.last_draw = draw;
        state.draw_count = state.draw_count.wrapping_add(1);
    }
    notify(shared, guest.memory, guest.console, Event::Draw)
}

fn draw(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let [mode, count, offset, instances] = std::array::from_fn(|index| guest.gpr[3 + index]);
    let draw = NlGx2Draw {
        valid: true,
        mode,
        count,
        offset,
        instances,
        ..Default::default()
    };
    count_draw(shared, guest, draw)
}

fn draw_indexed(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let [mode, count, index_type, indices, offset, instances] =
        std::array::from_fn(|index| guest.gpr[3 + index]);
    validate_indexed_draw(guest.memory, count, index_type, indices)?;
    let draw = NlGx2Draw {
        valid: true,
        indexed: true,
        mode,
        count,
        index_type,
        indices,
        offset,
        instances,
    };
    count_draw(shared, guest, draw)
}

/// Fills the colour buffer unless the runtime does, and records the clear.
fn clear_to(shared: &mut Shared, guest: &mut Guest, color: [u32; 4]) -> Result<(), Fault> {
    let descriptor = guest.gpr[3];
    if !shared.borrow().gpu_surfaces {
        clear_color_surface(guest.memory, descriptor, color)?;
    }
    {
        let mut state = state_mut(shared);
        let [red, green, blue, alpha] = color;
        state
            .last_color_clear
            .set([descriptor, red, green, blue, alpha]);
        state.color_clear_count = state.color_clear_count.wrapping_add(1);
    }
    notify(shared, guest.memory, guest.console, Event::ClearColor)
}

fn clear_depth_to(shared: &mut Shared, guest: &mut Guest, clear: [u32; 4]) -> Result<(), Fault> {
    {
        let mut state = state_mut(shared);
        state.last_depth_stencil_clear.set(clear);
        state.depth_stencil_clear_count = state.depth_stencil_clear_count.wrapping_add(1);
    }
    notify(
        shared,
        guest.memory,
        guest.console,
        Event::ClearDepthStencil,
    )
}

fn clear_color(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    guest
        .memory
        .check(guest.gpr[3], COLOR_BUFFER_BYTES, NlAccess::Read)?;
    let color = floats(guest);
    clear_to(shared, guest, color)
}

fn clear_buffers(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (color_buffer, depth_buffer) = (guest.gpr[3], guest.gpr[4]);
    guest
        .memory
        .check(color_buffer, COLOR_BUFFER_BYTES, NlAccess::Read)?;
    guest
        .memory
        .check(depth_buffer, DEPTH_BUFFER_BYTES, NlAccess::Read)?;
    let [red, green, blue, alpha, depth] = floats(guest);
    let (stencil, flags) = (guest.gpr[5] & 0xFF, guest.gpr[6]);
    clear_to(shared, guest, [red, green, blue, alpha])?;
    clear_depth_to(shared, guest, [depth_buffer, depth, stencil, flags])
}

fn clear_depth_stencil(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let depth_buffer = guest.gpr[3];
    guest
        .memory
        .check(depth_buffer, DEPTH_BUFFER_BYTES, NlAccess::Read)?;
    let [depth] = floats(guest);
    let clear = [depth_buffer, depth, guest.gpr[4] & 0xFF, guest.gpr[5]];
    clear_depth_to(shared, guest, clear)
}

fn copy(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let registers: [u32; 6] = std::array::from_fn(|index| guest.gpr[3 + index]);
    let [from, from_level, from_slice, to, to_level, to_slice] = registers;
    let source = SliceOf {
        address: from,
        level: from_level,
        slice: from_slice,
    };
    let destination = SliceOf {
        address: to,
        level: to_level,
        slice: to_slice,
    };
    copy_surface(guest.memory, source, destination)?;
    state_mut(shared).last_surface_copy.set(registers);
    notify(shared, guest.memory, guest.console, Event::CopySurface)
}
