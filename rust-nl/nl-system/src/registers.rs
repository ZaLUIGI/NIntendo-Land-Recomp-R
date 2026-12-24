//! The hardware registers a title may reach: the serial bus and the old
//! video interface.

mod serial;
mod video;

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

use serial::Serial;
use video::Video;

const DIRECT_VIDEO: u32 = 0;
const VIDEO_WINDOW: u32 = 3;
const SERIAL: u32 = 6;

#[derive(Default)]
pub struct Registers {
    serial: Serial,
    video: Video,
}

pub fn library() -> Module<Registers> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<Registers>] = &[
    Call {
        symbol: "__OSReadRegister32Ex",
        run: |registers, guest| {
            let (interface, register) = (guest.gpr[3], guest.gpr[4]);
            let ticks = guest.console.ticks();
            let value = registers.read(interface, register, ticks);
            let value = accepted(guest, value)?;
            guest.answer(value)
        },
    },
    Call {
        symbol: "__OSWriteRegister32Ex",
        run: |registers, guest| {
            let (interface, register, value) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
            let ticks = guest.console.ticks();
            let written = registers.write(interface, register, value, ticks);
            accepted(guest, written)
        },
    },
    Call {
        symbol: "OSReadRegister16",
        run: |registers, guest| {
            let value = registers.direct(guest.gpr[3], guest.gpr[4]).copied();
            let value = accepted(guest, value)?;
            guest.answer(u32::from(value))
        },
    },
    Call {
        symbol: "OSWriteRegister16",
        run: |registers, guest| {
            let value = guest.gpr[3] as u16;
            let written = registers
                .direct(guest.gpr[4], guest.gpr[5])
                .map(|register| *register = value);
            accepted(guest, written)
        },
    },
    Call {
        symbol: "OSEnforceInorderIO",
        run: |_, _| Ok(()),
    },
];

/// Stops the title, with the reason, if it used a register it may not.
fn accepted<T>(guest: &mut Guest, result: Result<T, String>) -> Result<T, Fault> {
    let register = guest.gpr[4];
    result.map_err(|reason| guest.memory.refuse(&reason, register, NlAccess::Read))
}

impl Registers {
    fn read(&mut self, interface: u32, register: u32, ticks: u64) -> Result<u32, String> {
        match interface {
            VIDEO_WINDOW => self.video.read(register),
            SERIAL => self.serial.read(register, ticks),
            _ => Err(format!("unmodelled register interface {interface}")),
        }
    }

    fn write(
        &mut self,
        interface: u32,
        register: u32,
        value: u32,
        ticks: u64,
    ) -> Result<(), String> {
        match interface {
            VIDEO_WINDOW => self.video.write(register, value),
            SERIAL => self.serial.write(register, value, ticks),
            _ => Err(format!("unmodelled register interface {interface}")),
        }
    }

    fn direct(&mut self, interface: u32, offset: u32) -> Result<&mut u16, String> {
        if interface != DIRECT_VIDEO {
            return Err(format!("unmodelled 16-bit register interface {interface}"));
        }
        self.video.direct(offset)
    }
}
