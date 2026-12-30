//! Context states, which the title switches between.

use nl_guest::{Call, Fault, Guest};

use crate::buffers::{get_context_state_display_list, setup_context_state_ex};
use crate::gpu_state::NlGx2State;
use crate::runtime::{Gx2, Shared, state_mut};
use crate::state::validate_context_state;
use crate::written::Written;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2SetContextState",
        run: set_context,
    },
    Call {
        symbol: "GX2SetupContextStateEx",
        run: setup_context,
    },
    Call {
        symbol: "GX2GetContextStateDisplayList",
        run: |_, guest| {
            get_context_state_display_list(guest.memory, guest.gpr[3], guest.gpr[4], guest.gpr[5])
        },
    },
    Call {
        symbol: "GX2SetDefaultState",
        run: |shared, _| {
            state_mut(shared).apply_defaults();
            Ok(())
        },
    },
];

fn save(gx2: &mut Gx2, context: u32) {
    gx2.contexts
        .entry(context)
        .or_default()
        .copy_context(&gx2.state);
    gx2.bindings.save_context(context);
}

fn set_context(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let next = guest.gpr[3];
    validate_context_state(guest.memory, next)?;
    let gx2 = &mut *shared.borrow_mut();
    let previous = gx2.state.context_state_address;
    if next != previous {
        save(gx2, previous);
        if let Some(saved) = gx2.contexts.get(&next) {
            gx2.state.copy_context(saved);
            gx2.bindings.load_context(next);
            gx2.written = Written::default();
        }
        gx2.state.context_state_address = next;
    }
    Ok(())
}

fn setup_context(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (address, flags) = (guest.gpr[3], guest.gpr[4]);
    setup_context_state_ex(guest.memory, address, flags)?;
    let gx2 = &mut *shared.borrow_mut();
    let previous = gx2.state.context_state_address;
    if address != previous {
        save(gx2, previous);
    }
    gx2.state.copy_context(&NlGx2State::default());
    gx2.bindings.reset_current();
    gx2.written = Written::default();
    gx2.state.apply_defaults();
    gx2.state.context_state_address = address;
    save(gx2, address);
    gx2.state.context_setup.set([address, flags]);
    Ok(())
}
