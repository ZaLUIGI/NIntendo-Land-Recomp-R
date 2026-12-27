//! A title that always stays in the foreground, on retail hardware.

use std::collections::HashSet;

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const CALLBACK_TYPES: u32 = 6;
const DRIVER_CALLBACKS: usize = 5;
const HARDWARE_VERSION: u32 = 0x1100_0000;
const AMERICAN_REGION: u64 = 0x100;

/// The title of each system application in the Japanese region, by the
/// number `sysapp` gives it.
const SYSTEM_TITLES: [u64; 12] = [
    0x0005_0010_1004_0000, // Wii U Menu
    0x0005_0010_1004_7000, // System Settings
    0x0005_0010_1004_8000, // Parental Controls
    0x0005_0010_1004_9000, // User Settings
    0x0005_0010_1004_A000, // Mii Maker
    0x0005_0010_1004_B000, // Account Settings
    0x0005_0010_1004_C000, // Daily Log
    0x0005_0010_1004_D000, // Notifications
    0x0005_0010_1004_E000, // Health and Safety Information
    0x0005_001B_1005_9000, // Electronic Manual
    0x0005_0010_1005_A000, // Wii U Chat
    0x0005_0010_1006_2000, // Data Transfer
];

/// The module and number of each driver.
pub type Drivers = HashSet<(u32, u32)>;

pub fn foreground() -> Module<()> {
    Module::new("proc_ui", FOREGROUND_CALLS)
}

pub fn hardware() -> Module<Drivers> {
    Module::new("coreinit", HARDWARE_CALLS)
}

/// The state is whether pictures of the screen may be taken.
pub fn title() -> Module<bool> {
    Module::with_state("coreinit", TITLE_CALLS, true)
}

pub fn applications() -> Module<()> {
    let calls = &[
        Call::<()> {
            symbol: "_SYSGetSystemApplicationTitleId",
            run: system_title,
        },
        Call::<()> {
            symbol: "_SYSGetMiiStudioArgs",
            run: mii_studio_args,
        },
        Call::<()> {
            symbol: "SYSLaunchMenu",
            run: |_, guest| guest.answer(0),
        },
        Call::<()> {
            symbol: "SYSRelaunchTitle",
            run: |_, guest| guest.answer(0),
        },
        Call::<()> {
            symbol: "_SYSReturnToCallerWithStandardResult",
            run: |_, guest| guest.answer(0),
        },
    ];
    Module::new("sysapp", calls)
}

static FOREGROUND_CALLS: &[Call<()>] = &[
    Call {
        symbol: "ProcUIInit",
        run: |_, guest| check_callback(guest, guest.gpr[3]),
    },
    Call {
        symbol: "ProcUIShutdown",
        run: |_, _| Ok(()),
    },
    Call {
        symbol: "ProcUIProcessMessages",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "ProcUIInShutdown",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "ProcUIDrawDoneRelease",
        run: |_, _| Ok(()),
    },
    Call {
        symbol: "ProcUIRegisterCallback",
        run: register_callback,
    },
];

static HARDWARE_CALLS: &[Call<Drivers>] = &[
    Call {
        symbol: "bspGetHardwareVersion",
        run: hardware_version,
    },
    Call {
        symbol: "OSDriver_Register",
        run: register_driver,
    },
];

static TITLE_CALLS: &[Call<bool>] = &[
    Call {
        symbol: "OSIsThreadTerminated",
        run: |_, guest| {
            let thread = guest.gpr[3];
            if thread == 0 {
                return guest.answer(1);
            }
            let mut state = [0u8; 1];
            guest.memory.read(thread.wrapping_add(0x324), &mut state)?;
            guest.answer(u32::from(state[0] == 0 || state[0] == 8))
        },
    },
    Call {
        symbol: "OSBlockThreadsOnExit",
        run: |_, _| Ok(()),
    },
    Call {
        symbol: "OSSavesDone_ReadyToRelease",
        run: |_, _| Ok(()),
    },
    Call {
        symbol: "ENVGetEnvironmentVariable",
        run: environment_variable,
    },
    Call {
        symbol: "OSSetScreenCapturePermission",
        run: |allowed, guest| {
            let before = std::mem::replace(allowed, guest.gpr[3] != 0);
            guest.answer(u32::from(before))
        },
    },
];

/// No variable is set, so every value reads as empty.
fn environment_variable(_: &mut bool, guest: &mut Guest) -> Result<(), Fault> {
    let (value, size) = (guest.gpr[4], guest.gpr[5]);
    if value != 0 && size != 0 {
        guest.memory.write(value, &[0])?;
    }
    guest.answer(0)
}

/// The callbacks belong to leaving the foreground, so none is ever run.
fn check_callback(guest: &mut Guest, callback: u32) -> Result<(), Fault> {
    if callback == 0 || !callback.is_multiple_of(4) {
        return Err(guest
            .memory
            .refuse("invalid ProcUI callback", callback, NlAccess::Execute));
    }
    guest.memory.check(callback, 4, NlAccess::Execute)
}

fn register_callback(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let kind = guest.gpr[3];
    if kind >= CALLBACK_TYPES {
        return Err(guest
            .memory
            .refuse("invalid ProcUI callback type", kind, NlAccess::Read));
    }
    check_callback(guest, guest.gpr[4])
}

fn hardware_version(_: &mut Drivers, guest: &mut Guest) -> Result<(), Fault> {
    guest.write_word(guest.gpr[3], HARDWARE_VERSION)?;
    guest.answer(1)
}

fn register_driver(drivers: &mut Drivers, guest: &mut Guest) -> Result<(), Fault> {
    let (module, interface, driver) = (guest.gpr[3], guest.gpr[5], guest.gpr[6]);
    guest
        .memory
        .read(interface, &mut [0; DRIVER_CALLBACKS * 4])?;
    if !drivers.insert((module, driver)) {
        let reason = format!("driver {} is already registered", driver as i32);
        return Err(guest.memory.refuse(&reason, interface, NlAccess::Read));
    }
    guest.answer(0)
}

/// Zeroes the 36-byte Mii Studio launch args for a standalone launch.
fn mii_studio_args(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[3] != 0 {
        guest.memory.write(guest.gpr[3], &[0u8; 0x24])?;
    }
    guest.answer(0)
}

fn system_title(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let title = SYSTEM_TITLES
        .get(guest.gpr[3] as usize)
        .map_or(0, |title| title + AMERICAN_REGION);
    guest.gpr[4] = title as u32;
    guest.answer((title >> 32) as u32)
}
