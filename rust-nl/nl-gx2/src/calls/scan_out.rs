//! The buffers that the TV and the GamePad show.

use nl_guest::{Call, Fault, Guest, NlAccess};
use nl_surface::{NlScanBuffer, NlScanError, gamepad_scan_buffer, tv_scan_buffer};

use crate::buffers::copy_color_buffer_to_scan;
use crate::gpu_state::NlGx2ScanBuffer;
use crate::memory::refuse;
use crate::runtime::{Event, Shared, notify, state_mut};
use crate::state;
use crate::texture::describe_last_frame;

const TARGET_TV: u32 = 1;
const GAMEPAD_WIDTH: u32 = 854;
const GAMEPAD_HEIGHT: u32 = 480;

type Layout = fn(u32, u32, u32) -> Result<NlScanBuffer, NlScanError>;

pub const CALLS: &[Call<Shared>] = &[
    Call {
        symbol: "GX2CalcTVSize",
        run: |_, guest| write_size(guest, tv_scan_buffer, "GX2CalcTVSize"),
    },
    Call {
        symbol: "GX2CalcDRCSize",
        run: |_, guest| write_size(guest, gamepad_scan_buffer, "GX2CalcDRCSize"),
    },
    Call {
        symbol: "GX2SetTVBuffer",
        run: set_tv_buffer,
    },
    Call {
        symbol: "GX2SetDRCBuffer",
        run: set_gamepad_buffer,
    },
    Call {
        symbol: "GX2SetTVEnable",
        run: |shared, guest| {
            state_mut(shared).tv_enabled = guest.gpr[3] != 0;
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetDRCEnable",
        run: |shared, guest| {
            state_mut(shared).drc_enabled = guest.gpr[3] != 0;
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetTVScale",
        run: |shared, guest| {
            state_mut(shared).tv_scale.set([guest.gpr[3], guest.gpr[4]]);
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetDRCScale",
        run: |shared, guest| {
            state_mut(shared)
                .drc_scale
                .set([guest.gpr[3], guest.gpr[4]]);
            Ok(())
        },
    },
    Call {
        symbol: "GX2CopyColorBufferToScanBuffer",
        run: copy_to_scan,
    },
    Call {
        symbol: "GX2GetLastFrame",
        run: last_frame,
    },
];

/// The size of a screen's buffer, from the arguments that begin at `gpr[first]`.
fn layout(
    guest: &mut Guest,
    size: Layout,
    service: &str,
    first: usize,
) -> Result<NlScanBuffer, Fault> {
    let [mode, format, buffering] = std::array::from_fn(|index| guest.gpr[first + index]);
    size(mode, format, buffering).map_err(|error| {
        let reason = format!(
            "unsupported GX2 surface layout: service={service} mode={mode} \
             format={format} buffering={buffering} error={}",
            error as u32
        );
        refuse(guest.memory, &reason, mode, NlAccess::Read)
    })
}

fn write_size(guest: &mut Guest, size: Layout, service: &str) -> Result<(), Fault> {
    let buffer = layout(guest, size, service, 3)?;
    state::write_scan_size_outputs(
        guest.memory,
        guest.gpr[6],
        guest.gpr[7],
        buffer.size,
        buffer.alignment,
    )
}

/// The buffer the title hands over, sized for `screen`.
fn new_buffer(
    guest: &mut Guest,
    size: Layout,
    service: &str,
    screen: &str,
) -> Result<NlGx2ScanBuffer, Fault> {
    let layout = layout(guest, size, service, 5)?;
    let [address, size, mode, format, buffering] =
        std::array::from_fn(|index| guest.gpr[3 + index]);
    if size != layout.size {
        let reason = format!("invalid GX2 {screen} scan-buffer size");
        return Err(refuse(guest.memory, &reason, address, NlAccess::Write));
    }
    guest.memory.check(address, size, NlAccess::Write)?;
    Ok(NlGx2ScanBuffer {
        valid: true,
        address,
        size,
        mode,
        format,
        buffering,
        width: layout.width,
        height: layout.height,
        pitch: layout.width,
    })
}

fn set_tv_buffer(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let buffer = new_buffer(guest, tv_scan_buffer, "GX2SetTVBuffer", "TV")?;
    state_mut(shared).tv_scan_buffer = buffer;
    Ok(())
}

fn set_gamepad_buffer(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let buffer = new_buffer(guest, gamepad_scan_buffer, "GX2SetDRCBuffer", "DRC")?;
    state_mut(shared).drc_scan_buffer = NlGx2ScanBuffer {
        width: GAMEPAD_WIDTH,
        height: GAMEPAD_HEIGHT,
        ..buffer
    };
    Ok(())
}

fn screen(shared: &Shared, target: u32) -> NlGx2ScanBuffer {
    let state = state_mut(shared);
    if target == TARGET_TV {
        state.tv_scan_buffer
    } else {
        state.drc_scan_buffer
    }
}

fn copy_to_scan(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let (color_buffer, target) = (guest.gpr[3], guest.gpr[4]);
    state::validate_scan_target(guest.memory, target)?;
    state::mark_color_buffer_copied(guest.memory, color_buffer)?;
    if !shared.borrow().gpu_surfaces {
        let scan = screen(shared, target).target();
        copy_color_buffer_to_scan(guest.memory, color_buffer, &scan)?;
    }
    {
        let mut state = state_mut(shared);
        state.last_scan_copy.set([color_buffer, target]);
        state.scan_copy_count = state.scan_copy_count.wrapping_add(1);
    }
    notify(shared, guest.memory, guest.console, Event::CopyScanBuffer)
}

fn last_frame(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let target = guest.gpr[3];
    state::validate_scan_target(guest.memory, target)?;
    let scan = screen(shared, target).target();
    let present = describe_last_frame(guest.memory, guest.gpr[4], &scan)?;
    guest.answer(present.into())
}
