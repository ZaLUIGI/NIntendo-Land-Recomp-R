//! `padscore` and `vpad` calls that do not read a controller. No Wii Remote
//! is ever connected, so of the tuning a title sets only what it can ask back
//! is kept.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const NO_CONTROLLER: u32 = -1_i32 as u32;
const DEVICE_NOT_FOUND: u32 = 253;
const READ_NO_CONTROLLER: u32 = -2_i32 as u32;
const SPEAKER_VOLUME: u32 = 64;
const UNIFIED_STATUS_SIZE: u32 = 0x44;
const MOTION_WORK_SIZE: u32 = 0x5FE0;

const DRIFT_STANDARD: u32 = 1;
const DRIFT_NONE: u32 = 3;
const DPD_REVISE_DISABLED: f64 = -1.0;
const DPD_REVISE_APPLIED: f64 = 0.0;

type Run<S> = fn(&mut S, &mut Guest) -> Result<(), Fault>;

#[derive(Clone, Copy)]
struct Remote {
    drift_mode: u32,
    dpd_revise: bool,
}

pub struct Remotes([Remote; 4]);

impl Remotes {
    fn asked(&mut self, guest: &Guest) -> Option<&mut Remote> {
        self.0.get_mut(guest.gpr[3] as usize)
    }
}

/// The zero drift mode of each GamePad's gyro.
pub struct Gamepads([u32; 2]);

pub fn remotes() -> Module<Remotes> {
    let remote = Remote {
        drift_mode: DRIFT_STANDARD,
        dpd_revise: false,
    };
    Module::with_state("padscore", REMOTE_CALLS, Remotes([remote; 4]))
}

pub fn gamepad() -> Module<Gamepads> {
    Module::with_state("vpad", GAMEPAD_CALLS, Gamepads([DRIFT_STANDARD; 2]))
}

pub fn gamepad_base() -> Module<()> {
    let calls = &[Call::<()> {
        symbol: "VPADBASEGetHeadphoneStatus",
        run: |_, guest| guest.answer(0),
    }];
    Module::new("vpadbase", calls)
}

const IGNORE_REMOTE: Run<Remotes> = |_, _| Ok(());
const IGNORE_GAMEPAD: Run<Gamepads> = |_, _| Ok(());

static REMOTE_CALLS: &[Call<Remotes>] = &[
    Call {
        symbol: "WPADEnableURCC",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "WPADEnableWiiRemote",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "WPADDisconnect",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "WPADControlMotor",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "WPADProbe",
        run: probe,
    },
    Call {
        symbol: "WPADIsMplsAttached",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "WPADControlSpeaker",
        run: |_, guest| guest.answer(NO_CONTROLLER),
    },
    Call {
        symbol: "WPADCanSendStreamData",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "WPADSendStreamData",
        run: |_, guest| guest.answer(NO_CONTROLLER),
    },
    Call {
        symbol: "WPADGetBatteryLevel",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "WPADIsMotorEnabled",
        run: |_, guest| guest.answer(1),
    },
    Call {
        symbol: "WPADGetSpeakerVolume",
        run: |_, guest| guest.answer(SPEAKER_VOLUME),
    },
    Call {
        symbol: "KPADInitEx",
        run: init_remotes,
    },
    Call {
        symbol: "KPADReadEx",
        run: read_remote,
    },
    Call {
        symbol: "KPADGetMplsWorkSize",
        run: |_, guest| guest.answer(MOTION_WORK_SIZE),
    },
    Call {
        symbol: "KPADSetMplsWorkarea",
        run: set_motion_work,
    },
    Call {
        symbol: "KPADSetPosParam",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADEnableStickCrossClamp",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADEnableMpls",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADDisableMpls",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADSetMplsDirection",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADSetMplsDirReviseBase",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADSetMplsDirReviseParam",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADEnableMplsDirRevise",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADDisableMplsDirRevise",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADSetMplsDpdReviseParam",
        run: IGNORE_REMOTE,
    },
    Call {
        symbol: "KPADEnableMplsDpdRevise",
        run: |remotes, guest| dpd_revise(remotes, guest, true),
    },
    Call {
        symbol: "KPADDisableMplsDpdRevise",
        run: |remotes, guest| dpd_revise(remotes, guest, false),
    },
    Call {
        symbol: "KPADIsEnableMplsDpdRevise",
        run: is_dpd_revised,
    },
    Call {
        symbol: "KPADSetMplsZeroDriftMode",
        run: set_remote_drift,
    },
    Call {
        symbol: "KPADGetMplsZeroDriftMode",
        run: remote_drift,
    },
];

static GAMEPAD_CALLS: &[Call<Gamepads>] = &[
    Call {
        symbol: "VPADControlMotor",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "VPADStopMotor",
        run: |_, guest| guest.answer(0),
    },
    Call {
        symbol: "VPADSetGyroDirection",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetGyroDirReviseBase",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetGyroDirReviseParam",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADEnableGyroDirRevise",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADDisableGyroDirRevise",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetGyroZeroDriftMode",
        run: set_gamepad_drift,
    },
    Call {
        symbol: "VPADGetGyroZeroDriftMode",
        run: gamepad_drift,
    },
];

fn probe(_: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[4] != 0 {
        guest.write_word(guest.gpr[4], DEVICE_NOT_FOUND)?;
    }
    guest.answer(NO_CONTROLLER)
}

fn init_remotes(_: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let (buffer, count) = (guest.gpr[3], guest.gpr[4]);
    let Some(size) = count.checked_mul(UNIFIED_STATUS_SIZE) else {
        let reason = "KPAD ring buffer size overflow";
        return Err(guest.memory.refuse(reason, buffer, NlAccess::Write));
    };
    if size == 0 {
        return Ok(());
    }
    guest.memory.check(buffer, size, NlAccess::Write)
}

fn read_remote(_: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[6] != 0 {
        guest.write_word(guest.gpr[6], READ_NO_CONTROLLER)?;
    }
    guest.answer(0)
}

fn set_motion_work(_: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    guest
        .memory
        .check(guest.gpr[3], MOTION_WORK_SIZE, NlAccess::Write)
}

fn dpd_revise(remotes: &mut Remotes, guest: &Guest, enabled: bool) -> Result<(), Fault> {
    if let Some(remote) = remotes.asked(guest) {
        remote.dpd_revise = enabled;
    }
    Ok(())
}

fn is_dpd_revised(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let revised = remotes.asked(guest).is_some_and(|remote| remote.dpd_revise);
    guest.answer_float(if revised {
        DPD_REVISE_APPLIED
    } else {
        DPD_REVISE_DISABLED
    })
}

fn set_remote_drift(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    if let Some(remote) = remotes.asked(guest) {
        remote.drift_mode = guest.gpr[4];
    }
    Ok(())
}

fn remote_drift(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let mode = remotes
        .asked(guest)
        .map_or(DRIFT_STANDARD, |remote| remote.drift_mode);
    guest.write_word(guest.gpr[4], mode)
}

fn set_gamepad_drift(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let asked = gamepads.0.get_mut(guest.gpr[3] as usize);
    if let (Some(mode), 0..=DRIFT_NONE) = (asked, guest.gpr[4]) {
        *mode = guest.gpr[4];
    }
    Ok(())
}

fn gamepad_drift(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let mode = gamepads
        .0
        .get(guest.gpr[3] as usize)
        .copied()
        .unwrap_or(DRIFT_NONE);
    guest.write_word(guest.gpr[4], mode)?;
    guest.answer(0)
}
