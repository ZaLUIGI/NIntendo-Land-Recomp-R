//! Alarms. The console's clock runs them; the object only shows their state.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const SIZE: u32 = 0x58;
const TAG: u32 = 0x614C_724D;

const HANDLER: u32 = 0x0C;
const NEXT_TICK: u32 = 0x18;
const PERIOD: u32 = 0x28;
const USER_DATA: u32 = 0x38;
const IS_ARMED: u32 = 0x3C;
const WAITERS_OWNER: u32 = 0x48;
const CONTEXT: u32 = 0x54;

pub fn library() -> Module<()> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<()>] = &[
    Call {
        symbol: "OSCreateAlarm",
        run: create,
    },
    Call {
        symbol: "OSSetAlarmUserData",
        run: |_, guest| {
            let alarm = existing(guest, NlAccess::Write)?;
            guest.write_word(alarm + USER_DATA, guest.gpr[4])
        },
    },
    Call {
        symbol: "OSGetAlarmUserData",
        run: |_, guest| {
            let alarm = existing(guest, NlAccess::Read)?;
            let data = guest.read_word(alarm + USER_DATA)?;
            guest.answer(data)
        },
    },
    Call {
        symbol: "OSSetAlarm",
        run: |_, guest| {
            let tick = guest.console.ticks().wrapping_add(ticks_in(guest, 5));
            arm(guest, tick, 0, guest.gpr[7])
        },
    },
    Call {
        symbol: "OSSetPeriodicAlarm",
        run: |_, guest| {
            let period = ticks_in(guest, 7);
            let tick = match ticks_in(guest, 5) {
                0 => guest.console.ticks().wrapping_add(period),
                start => start,
            };
            arm(guest, tick, period, guest.gpr[9])
        },
    },
    Call {
        symbol: "OSCancelAlarm",
        run: cancel,
    },
];

/// The 64-bit number in two registers from `first` on.
fn ticks_in(guest: &Guest, first: usize) -> u64 {
    u64::from(guest.gpr[first]) << 32 | u64::from(guest.gpr[first + 1])
}

fn write_ticks(guest: &mut Guest, address: u32, ticks: u64) -> Result<(), Fault> {
    guest.memory.write(address, &ticks.to_be_bytes())
}

/// The alarm in register 3, which the title must have created.
fn existing(guest: &mut Guest, access: NlAccess) -> Result<u32, Fault> {
    let alarm = guest.gpr[3];
    guest.memory.check(alarm, SIZE, NlAccess::Read)?;
    guest.memory.check(alarm, SIZE, access)?;
    if guest.read_word(alarm)? != TAG {
        return Err(guest.memory.refuse("invalid alarm", alarm, NlAccess::Read));
    }
    Ok(alarm)
}

fn create(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let alarm = guest.gpr[3];
    guest.memory.check(alarm, SIZE, NlAccess::Write)?;
    guest.console.disarm_alarm(alarm);
    guest.memory.write(alarm, &[0; SIZE as usize])?;
    guest.write_word(alarm, TAG)?;
    guest.write_word(alarm + WAITERS_OWNER, alarm)
}

fn arm(guest: &mut Guest, tick: u64, period: u64, handler: u32) -> Result<(), Fault> {
    let alarm = existing(guest, NlAccess::Write)?;
    guest.write_word(alarm + HANDLER, handler)?;
    write_ticks(guest, alarm + NEXT_TICK, tick)?;
    write_ticks(guest, alarm + PERIOD, period)?;
    guest.write_word(alarm + IS_ARMED, 1)?;
    guest.write_word(alarm + CONTEXT, 0)?;
    guest.console.arm_alarm(alarm, tick, period, handler);
    guest.answer(1)
}

fn cancel(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let alarm = existing(guest, NlAccess::Write)?;
    let was_armed = guest.console.disarm_alarm(alarm);
    guest.write_word(alarm + IS_ARMED, 0)?;
    guest.console.wake_waiters(alarm);
    guest.answer(u32::from(was_armed))
}
