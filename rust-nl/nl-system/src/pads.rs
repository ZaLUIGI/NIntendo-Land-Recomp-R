//! `padscore` and `vpad`. Of the tuning a title sets only what it can ask back
//! is kept.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

use crate::NlControllers;

const NO_CONTROLLER: u32 = -1_i32 as u32;
const DEVICE_NOT_FOUND: u32 = 253;
const READ_NO_CONTROLLER: u32 = -2_i32 as u32;
const REMOTES: usize = 4;
const REMOTE_STATUS_SIZE: usize = 0xF0;
/// Titles read once a frame and get what the remote has sent since.
const READS_PER_SECOND: u32 = 60;
const REMOTE_SAMPLES_PER_SECOND: u32 = 200;
const REMOTE_TYPE_OFFSET: usize = 0x5C;
const REMOTE_FORMAT_OFFSET: usize = 0x5F;
const FORMAT_WITH_NUNCHUK: u8 = 5;
const REMOTE_ALONE: u8 = 0;
const REMOTE_WITH_NUNCHUK: u8 = 1;
const REMOTE_WITH_MOTION: u8 = 5;
const REMOTE_WITH_MOTION_AND_NUNCHUK: u8 = 6;
const REMOTE_BATTERY_FULL: u32 = 4;
const SPEAKER_VOLUME: u32 = 64;
const UNIFIED_STATUS_SIZE: u32 = 0x44;
const MOTION_WORK_SIZE: u32 = 0x5FE0;

const GAMEPADS: usize = 2;
const GAMEPAD_STATUS_SIZE: usize = 0xAC;
/// Where a reading says whether each touch position can be used.
const TOUCH_VALIDITY_OFFSETS: [usize; 3] = [0x59, 0x61, 0x69];
const TOUCH_UNUSABLE: u8 = 3;
const BATTERY_OFFSET: usize = 0xA1;
const BATTERY_FULL: u8 = 4;
const NO_SAMPLES: u32 = -1_i32 as u32;
const NO_GAMEPAD: u32 = -2_i32 as u32;
const TOUCH_RANGE: f32 = 4096.0;
const TOUCH_WIDTH: f32 = 1280.0;
const TOUCH_HEIGHT: f32 = 720.0;

const DRIFT_STANDARD: u32 = 1;
const DRIFT_NONE: u32 = 3;
const DPD_REVISE_DISABLED: f64 = -1.0;
const DPD_REVISE_APPLIED: f64 = 0.0;

type Run<S> = fn(&mut S, &mut Guest) -> Result<(), Fault>;

#[derive(Clone, Copy)]
struct Remote {
    drift_mode: u32,
    dpd_revise: bool,
    held: u32,
    /// Whether the title asked for the readings of the gyro.
    has_motion: bool,
    has_nunchuk: bool,
    /// The part of a sample not handed out yet, in shares of a frame's reads.
    sample_part: u32,
}

impl Remote {
    fn new_samples(&mut self) -> u32 {
        let due = self.sample_part + REMOTE_SAMPLES_PER_SECOND;
        self.sample_part = due % READS_PER_SECOND;
        due / READS_PER_SECOND
    }

    fn device_type(&self) -> u8 {
        match (self.has_motion, self.has_nunchuk) {
            (false, false) => REMOTE_ALONE,
            (false, true) => REMOTE_WITH_NUNCHUK,
            (true, false) => REMOTE_WITH_MOTION,
            (true, true) => REMOTE_WITH_MOTION_AND_NUNCHUK,
        }
    }
}

pub struct Remotes {
    source: NlControllers,
    remotes: [Remote; REMOTES],
}

impl Remotes {
    fn asked(&mut self, guest: &Guest) -> Option<&mut Remote> {
        self.remotes.get_mut(guest.gpr[3] as usize)
    }

    fn is_connected(&self, remote: u32) -> bool {
        // SAFETY: the caller of `nl_system_new` vouches for the source.
        (remote as usize) < REMOTES
            && unsafe { (self.source.has_remote)(self.source.context, remote) }
    }

    /// Reads the samples taken since the last read, the newest first, up to
    /// `room`. Each tells of the buttons pressed and released since then.
    /// Returns nothing if the remote is not connected.
    fn read(&mut self, index: u32, room: u32) -> Vec<[u8; REMOTE_STATUS_SIZE]> {
        // SAFETY: as above, and the status has the size it asks for.
        let read = |source: &NlControllers, status: &mut [u8; REMOTE_STATUS_SIZE]| unsafe {
            (source.read_remote)(source.context, index, status.as_mut_ptr())
        };
        let Some(remote) = self.remotes.get_mut(index as usize) else {
            return Vec::new();
        };
        let count = remote.new_samples().min(room) as usize;
        let mut samples = vec![[0; REMOTE_STATUS_SIZE]; count];
        let before = remote.held;
        for status in samples.iter_mut().rev() {
            if !read(&self.source, status) {
                remote.held = 0;
                return Vec::new();
            }
            remote.held = tell_changes(status, before);
            remote.has_nunchuk = status[REMOTE_FORMAT_OFFSET] == FORMAT_WITH_NUNCHUK;
            status[REMOTE_TYPE_OFFSET] = remote.device_type();
        }
        samples
    }
}

/// Fills in the buttons pressed and released since `before` was held, and
/// returns those held now, which a reading starts with.
fn tell_changes(status: &mut [u8], before: u32) -> u32 {
    let held = u32::from_be_bytes([status[0], status[1], status[2], status[3]]);
    status[4..8].copy_from_slice(&(held & !before).to_be_bytes());
    status[8..12].copy_from_slice(&(before & !held).to_be_bytes());
    held
}

pub struct Gamepads {
    source: NlControllers,
    held: u32,
    /// The zero drift mode of each gyro.
    drift_modes: [u32; GAMEPADS],
}

pub fn remotes(source: NlControllers) -> Module<Remotes> {
    let remote = Remote {
        drift_mode: DRIFT_STANDARD,
        dpd_revise: false,
        held: 0,
        has_motion: false,
        has_nunchuk: false,
        sample_part: 0,
    };
    let remotes = Remotes {
        source,
        remotes: [remote; REMOTES],
    };
    Module::with_state("padscore", REMOTE_CALLS, remotes)
}

pub fn gamepad(source: NlControllers) -> Module<Gamepads> {
    let gamepads = Gamepads {
        source,
        held: 0,
        drift_modes: [DRIFT_STANDARD; GAMEPADS],
    };
    Module::with_state("vpad", GAMEPAD_CALLS, gamepads)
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
        symbol: "WPADRegisterAllocator",
        run: IGNORE_REMOTE,
    },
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
        run: control_remote_motor,
    },
    Call {
        symbol: "WPADProbe",
        run: probe,
    },
    Call {
        symbol: "WPADIsMplsAttached",
        run: find_motion,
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
        run: remote_battery,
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
        run: |remotes, guest| set_motion(remotes, guest, true),
    },
    Call {
        symbol: "KPADDisableMpls",
        run: |remotes, guest| set_motion(remotes, guest, false),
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
        symbol: "VPADInit",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetAccParam",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetBtnRepeat",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetDpdSensitivity",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetGyroMagnification",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADSetSensorBar",
        run: IGNORE_GAMEPAD,
    },
    Call {
        symbol: "VPADRead",
        run: read_gamepad,
    },
    Call {
        symbol: "VPADGetTPCalibratedPoint",
        run: |_, guest| calibrate_touch(guest),
    },
    Call {
        symbol: "VPADControlMotor",
        run: control_gamepad_motor,
    },
    Call {
        symbol: "VPADStopMotor",
        run: stop_gamepad_motor,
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

fn probe(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    if remotes.is_connected(guest.gpr[3]) {
        let device = remotes
            .asked(guest)
            .map_or(0, |remote| remote.device_type());
        if guest.gpr[4] != 0 {
            guest.write_word(guest.gpr[4], device.into())?;
        }
        return guest.answer(0);
    }
    if guest.gpr[4] != 0 {
        guest.write_word(guest.gpr[4], DEVICE_NOT_FOUND)?;
    }
    guest.answer(NO_CONTROLLER)
}

/// Every remote has the gyro built in. The answer comes through a callback.
fn find_motion(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let [remote, output, callback] = [3, 4, 5].map(|index| guest.gpr[index]);
    if !remotes.is_connected(remote) {
        return guest.answer(NO_CONTROLLER);
    }
    guest.write_word(output, 1)?;
    guest.console.queue_callback(callback, remote, true)?;
    guest.answer(0)
}

fn set_motion(remotes: &mut Remotes, guest: &Guest, enabled: bool) -> Result<(), Fault> {
    if let Some(remote) = remotes.asked(guest) {
        remote.has_motion = enabled;
    }
    Ok(())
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

fn remote_battery(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let connected = remotes.is_connected(guest.gpr[3]);
    guest.answer(if connected { REMOTE_BATTERY_FULL } else { 0 })
}

fn read_remote(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let [index, output, room, error_output] = [3, 4, 5, 6].map(|index| guest.gpr[index]);
    let samples = remotes.read(index, room);
    if !samples.is_empty() {
        guest.memory.write(output, samples.as_flattened())?;
    }
    if error_output != 0 {
        let error = if samples.is_empty() {
            READ_NO_CONTROLLER
        } else {
            0
        };
        guest.write_word(error_output, error)?;
    }
    guest.answer(samples.len() as u32)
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

/// Writes the reading of a GamePad that only has buttons held: nothing touches
/// its screen, so both coordinates are marked unusable.
///
/// # Safety
/// `status` must be writable and as long as a GamePad reading.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_system_held_gamepad(buttons: u32, status: *mut u8) {
    // SAFETY: the caller vouches for the status.
    let status = unsafe { &mut *status.cast::<[u8; GAMEPAD_STATUS_SIZE]>() };
    write_held_gamepad(buttons, status);
}

fn write_held_gamepad(buttons: u32, status: &mut [u8; GAMEPAD_STATUS_SIZE]) {
    status[..4].copy_from_slice(&buttons.to_be_bytes());
    for offset in TOUCH_VALIDITY_OFFSETS {
        status[offset] = TOUCH_UNUSABLE;
    }
    status[BATTERY_OFFSET] = BATTERY_FULL;
}

impl Gamepads {
    /// Fills in one reading, with the buttons pressed and released since the
    /// last one. Returns false if there is no GamePad.
    fn read(&mut self, status: &mut [u8; GAMEPAD_STATUS_SIZE]) -> bool {
        // SAFETY: the caller of `nl_system_new` vouches for the source, and
        // the status has the size it asks for.
        if !unsafe { (self.source.read_gamepad)(self.source.context, status.as_mut_ptr()) } {
            return false;
        }
        self.held = tell_changes(status, self.held);
        true
    }
}

fn control_remote_motor(remotes: &mut Remotes, guest: &mut Guest) -> Result<(), Fault> {
    let chan = guest.gpr[3];
    if (chan as usize) < REMOTES {
        let on = guest.gpr[4] != 0;
        // SAFETY: the caller of `nl_system_new` vouches for the source.
        unsafe { (remotes.source.set_remote_motor)(remotes.source.context, chan, on) };
    }
    guest.answer(0)
}

fn control_gamepad_motor(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let [chan, pattern, length] = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
    if chan == 0 {
        let bits = length.min(120) as u8;
        if bits == 0 || pattern == 0 {
            unsafe {
                (gamepads.source.set_gamepad_motor)(gamepads.source.context, std::ptr::null(), 0)
            };
        } else {
            let mut bytes = [0u8; 15];
            let len = usize::from(bits).div_ceil(8);
            if guest.memory.read(pattern, &mut bytes[..len]).is_ok() {
                unsafe {
                    (gamepads.source.set_gamepad_motor)(
                        gamepads.source.context,
                        bytes.as_ptr(),
                        bits,
                    );
                }
            }
        }
    }
    guest.answer(0)
}

fn stop_gamepad_motor(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    if guest.gpr[3] == 0 {
        // SAFETY: the caller of `nl_system_new` vouches for the source.
        unsafe {
            (gamepads.source.set_gamepad_motor)(gamepads.source.context, std::ptr::null(), 0)
        };
    }
    guest.answer(0)
}

fn read_gamepad(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let [index, output, room, error_output] = [3, 4, 5, 6].map(|index| guest.gpr[index]);
    let error = if room == 0 {
        NO_SAMPLES
    } else if index as usize >= GAMEPADS {
        NO_GAMEPAD
    } else {
        let size = GAMEPAD_STATUS_SIZE as u32;
        guest.memory.check(output, size, NlAccess::Write)?;
        let mut status = [0; GAMEPAD_STATUS_SIZE];
        let has_read = index == 0 && gamepads.read(&mut status);
        guest.memory.write(output, &status)?;
        if has_read { 0 } else { NO_GAMEPAD }
    };
    if error_output != 0 {
        guest.write_word(error_output, error)?;
    }
    guest.answer(u32::from(error == 0))
}

/// Turns a raw touch, which counts up from the bottom, into a point on the
/// screen.
fn calibrate_touch(guest: &mut Guest) -> Result<(), Fault> {
    let (output, input) = (guest.gpr[4], guest.gpr[5]);
    let mut touch = [0; 8];
    guest.memory.read(input, &mut touch)?;
    let raw = |at: usize| f32::from(u16::from_be_bytes([touch[at], touch[at + 1]]));
    let x = raw(0) * (TOUCH_WIDTH / TOUCH_RANGE);
    let y = (TOUCH_RANGE - raw(2)) * (TOUCH_HEIGHT / TOUCH_RANGE);
    touch[..2].copy_from_slice(&(x as u16).to_be_bytes());
    touch[2..4].copy_from_slice(&(y as u16).to_be_bytes());
    guest.memory.write(output, &touch)
}

fn set_gamepad_drift(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let asked = gamepads.drift_modes.get_mut(guest.gpr[3] as usize);
    if let (Some(mode), 0..=DRIFT_NONE) = (asked, guest.gpr[4]) {
        *mode = guest.gpr[4];
    }
    Ok(())
}

fn gamepad_drift(gamepads: &mut Gamepads, guest: &mut Guest) -> Result<(), Fault> {
    let mode = gamepads
        .drift_modes
        .get(guest.gpr[3] as usize)
        .copied()
        .unwrap_or(DRIFT_NONE);
    guest.write_word(guest.gpr[4], mode)?;
    guest.answer(0)
}

#[cfg(test)]
mod held_tests {
    use super::*;

    #[test]
    fn held_buttons_come_with_an_untouched_screen() {
        let mut status = [0; GAMEPAD_STATUS_SIZE];
        write_held_gamepad(0x0102_0304, &mut status);
        assert_eq!(status[..4], [1, 2, 3, 4]);
        assert_eq!([status[0x59], status[0x61], status[0x69]], [3, 3, 3]);
        assert_eq!(status[0xA1], 4);
    }
}
