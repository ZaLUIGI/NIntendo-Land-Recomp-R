//! Render state: blending, depth, stencil, rasterizer and viewport.

use nl_guest::{Call, Fault, Guest, NlAccess};

use super::arguments::{floats, integers, structure};
use crate::commands;
use crate::memory::refuse;
use crate::runtime::{Shared, state_mut};
use crate::state::validate_blend_target;

/// A call that keeps its integer arguments as they are.
macro_rules! keeps_integers {
    ($symbol:literal, $field:ident) => {
        Call {
            symbol: $symbol,
            run: |shared, guest| {
                let arguments = integers(guest)?;
                state_mut(shared).$field.set(arguments);
                Ok(())
            },
        }
    };
}

/// A call that keeps its float arguments as register values.
macro_rules! keeps_floats {
    ($symbol:literal, $field:ident) => {
        Call {
            symbol: $symbol,
            run: |shared, guest| {
                state_mut(shared).$field.set(floats(guest));
                Ok(())
            },
        }
    };
}

/// A call whose first three arguments rewrite the whole register, which
/// clears the rest.
macro_rules! rewrites {
    ($symbol:literal, $field:ident) => {
        Call {
            symbol: $symbol,
            run: |shared, guest| {
                let arguments: [u32; 3] = integers(guest)?;
                let mut state = state_mut(shared);
                let mut all = [0; _];
                all[..3].copy_from_slice(&arguments);
                state.$field.set(all);
                Ok(())
            },
        }
    };
}

pub const CALLS: &[Call<Shared>] = &[
    keeps_integers!("GX2SetDepthStencilControl", depth_stencil),
    keeps_integers!("GX2SetStencilMask", stencil_mask),
    keeps_integers!("GX2SetPolygonControl", polygon_control),
    keeps_integers!("GX2SetShaderModeEx", shader_mode),
    keeps_integers!("GX2SetColorControl", color_control),
    keeps_integers!("GX2SetScissor", scissor),
    keeps_integers!("GX2SetTargetChannelMasks", target_channel_masks),
    keeps_integers!("GX2SetAlphaToMask", alpha_to_mask),
    keeps_integers!("GX2QueryBeginConditionalRender", conditional_render),
    keeps_floats!("GX2SetPolygonOffset", polygon_offset),
    keeps_floats!("GX2SetBlendConstantColor", blend_constant),
    keeps_floats!("GX2SetViewport", viewport),
    keeps_floats!("GX2SetTVGamma", tv_gamma),
    keeps_floats!("GX2SetDRCGamma", drc_gamma),
    rewrites!("GX2SetDepthOnlyControl", depth_stencil),
    rewrites!("GX2SetCullOnlyControl", polygon_control),
    Call {
        symbol: "GX2SetPrimitiveRestartIndex",
        run: |shared, guest| {
            state_mut(shared)
                .primitive_restart_index
                .set([guest.gpr[3]]);
            Ok(())
        },
    },
    Call {
        symbol: "GX2QueryEndConditionalRender",
        run: |shared, _| {
            state_mut(shared).conditional_render = Default::default();
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetAlphaTest",
        run: |shared, guest| {
            let [reference] = floats(guest);
            state_mut(shared)
                .alpha_test
                .set([guest.gpr[3], guest.gpr[4], reference]);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetBlendControl",
        run: set_blend_control,
    },
    Call {
        symbol: "GX2SetAlphaTestReg",
        run: |shared, guest| {
            let [control, reference] = structure(guest)?;
            let decoded = commands::decode_alpha_test_reg(control, reference);
            state_mut(shared).alpha_test.set(decoded);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetBlendConstantColorReg",
        run: |shared, guest| {
            let color = structure(guest)?;
            state_mut(shared).blend_constant.set(color);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetBlendControlReg",
        run: set_blend_control_reg,
    },
    Call {
        symbol: "GX2SetColorControlReg",
        run: |shared, guest| {
            let [value] = structure(guest)?;
            let decoded = commands::decode_color_control_reg(value);
            state_mut(shared).color_control.set(decoded);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetDepthStencilControlReg",
        run: |shared, guest| {
            let [value] = structure(guest)?;
            let decoded = commands::decode_depth_control_reg(value);
            state_mut(shared).depth_stencil.set(decoded);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetPolygonControlReg",
        run: |shared, guest| {
            let [value] = structure(guest)?;
            let decoded = commands::decode_polygon_control_reg(value);
            state_mut(shared).polygon_control.set(decoded);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetPolygonOffsetReg",
        run: |shared, guest| {
            let values = structure(guest)?;
            state_mut(shared).polygon_offset.set(values);
            Ok(())
        },
    },
];

fn set_blend_control(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let arguments: [u32; 8] = integers(guest)?;
    let target = arguments[0];
    validate_blend_target(guest.memory, target)?;
    state_mut(shared).blend_controls[target as usize].set(arguments);
    Ok(())
}

fn set_blend_control_reg(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let [target, value] = structure(guest)?;
    let mut state = state_mut(shared);
    let Some(slot) = state.blend_controls.get_mut(target as usize) else {
        let reason = "invalid GX2 render target";
        return Err(refuse(guest.memory, reason, guest.gpr[3], NlAccess::Read));
    };
    slot.set(commands::decode_blend_control_reg(target, value));
    Ok(())
}
