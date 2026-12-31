//! Surfaces and the colour and depth buffers drawn to.

use nl_guest::{Call, Fault, Guest};

use super::arguments::floats;
use crate::buffers;
use crate::runtime::Shared;
use crate::state;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2CalcSurfaceSizeAndAlignment",
        run: |_, guest| buffers::calc_surface_size_and_alignment(guest.memory, guest.gpr[3]),
    },
    Call {
        symbol: "GX2SetSurfaceSwizzle",
        run: |shared, guest| {
            let (surface, swizzle) = (guest.gpr[3], guest.gpr[4]);
            state::set_surface_swizzle(guest.memory, surface, swizzle)?;
            shared
                .borrow_mut()
                .bindings
                .refresh_target(guest.memory, surface);
            Ok(())
        },
    },
    Call {
        symbol: "GX2CalcColorBufferAuxInfo",
        run: |_, guest| {
            state::calc_color_buffer_aux_info(
                guest.memory,
                guest.gpr[3],
                guest.gpr[4],
                guest.gpr[5],
            )
        },
    },
    Call {
        symbol: "GX2CalcDepthBufferHiZInfo",
        run: |_, guest| {
            buffers::calc_depth_buffer_hiz_info(
                guest.memory,
                guest.gpr[3],
                guest.gpr[4],
                guest.gpr[5],
            )
        },
    },
    Call {
        symbol: "GX2InitColorBufferRegs",
        run: |_, guest| buffers::init_color_buffer_regs(guest.memory, guest.gpr[3]),
    },
    Call {
        symbol: "GX2InitDepthBufferRegs",
        run: |_, guest| buffers::init_depth_buffer_regs(guest.memory, guest.gpr[3]),
    },
    Call {
        symbol: "GX2InitDepthBufferHiZEnable",
        run: |_, guest| {
            state::init_depth_buffer_hiz_enable(guest.memory, guest.gpr[3], guest.gpr[4] != 0)
        },
    },
    Call {
        symbol: "GX2SetColorBuffer",
        run: set_color_buffer,
    },
    Call {
        symbol: "GX2SetColorBufferRegs",
        run: set_color_buffer,
    },
    Call {
        symbol: "GX2SetDepthBuffer",
        run: |shared, guest| {
            let address = guest.gpr[3];
            state::validate_depth_buffer(guest.memory, address)?;
            let gx2 = &mut *shared.borrow_mut();
            gx2.bindings.set_depth_target(guest.memory, address)?;
            gx2.state.depth_buffer_address = address;
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetClearDepthStencil",
        run: |_, guest| {
            let [depth] = floats(guest);
            state::set_clear_depth_stencil(guest.memory, guest.gpr[3], depth, guest.gpr[4])
        },
    },
];

fn set_color_buffer(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (address, target) = (guest.gpr[3], guest.gpr[4]);
    state::validate_render_target(guest.memory, target, address)?;
    let gx2 = &mut *shared.borrow_mut();
    gx2.bindings
        .set_color_target(guest.memory, target as usize, address)?;
    gx2.state.color_buffers[target as usize].set([address, target]);
    Ok(())
}
