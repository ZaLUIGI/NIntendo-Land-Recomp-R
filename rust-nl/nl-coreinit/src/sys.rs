//! Coreinit system configuration, dynamic loader stubs, and thread-struct
//! initialization matching the console's big-endian memory layouts.

use nl_guest::{Fault, Memory, NlAccess};

const ERREULA_HANDLE: u32 = 0x4552_5245;
const SWKBD_HANDLE: u32 = 0x5357_4B42;
const ERREULA_STUB: u32 = 0xC100_0000;

const SETTING_SIZE: u32 = 0x54;
const LANGUAGE_KEY: &[u8] = b"cafe.language\0";
const COUNTRY_KEY: &[u8] = b"cafe.cntry_reg\0";
const PARENTAL_PREFIX: &[u8] = b"p_acct1.";
pub(crate) const LANGUAGE_ENGLISH: u32 = 1;
const COUNTRY_UNITED_STATES: u32 = 49;

const OS_CONTEXT_TAG: u64 = 0x4F53_436F_6E74_7874;
const OS_CONTEXT_GPR_OFFSET: u32 = 0x08;
const OS_CONTEXT_LR_OFFSET: u32 = 0x8C;
const OS_CONTEXT_SRR0_OFFSET: u32 = 0x98;
const OS_CONTEXT_FPSCR_OFFSET: u32 = 0xB4;
const OS_CONTEXT_GQR_OFFSET: u32 = 0x1BC;
const OS_CONTEXT_PIR_OFFSET: u32 = 0x1DC;
const OS_CONTEXT_ATTR_OFFSET: u32 = 0x304;

pub(crate) const OS_THREAD_SIZE: u32 = 0x6A0;
const OS_THREAD_TAG_OFFSET: u32 = 0x320;
const OS_THREAD_STATE_OFFSET: u32 = 0x324;
pub(crate) const OS_THREAD_ATTR_OFFSET: u32 = 0x325;
const OS_THREAD_ID_OFFSET: u32 = 0x326;
pub(crate) const OS_THREAD_SUSPEND_OFFSET: u32 = 0x328;
const OS_THREAD_PRIORITY_OFFSET: u32 = 0x32C;
const OS_THREAD_BASE_PRIORITY_OFFSET: u32 = 0x330;
const OS_THREAD_STACK_START_OFFSET: u32 = 0x394;
const OS_THREAD_STACK_END_OFFSET: u32 = 0x398;
const OS_THREAD_ENTRY_OFFSET: u32 = 0x39C;
const OS_THREAD_SPECIFIC_OFFSET: u32 = 0x57C;
const OS_THREAD_NAME_OFFSET: u32 = 0x5C0;
const OS_THREAD_TYPE_OFFSET: u32 = 0x5BC;
const OS_THREAD_TAG: u32 = 0x7448_7244;
pub(crate) const OS_SYSTEM_INFO: u32 = 0x0100_0DA0;
const BUS_CLOCK_SPEED: u32 = 248_625_000;
const CORE_CLOCK_SPEED: u32 = 1_243_125_000;
const THREAD_READY: u8 = 1;
pub(crate) const THREAD_QUEUE_SIZE: u32 = 0x0C;
pub(crate) const RENDEZVOUS_SIZE: u32 = 0x0C;
pub(crate) const CALENDAR_TIME_SIZE: u32 = 0x28;
const INVALID_DC_BEGIN: u32 = 0xE800_0000;
const INVALID_DC_END: u32 = 0xEC00_0000;
pub(crate) const GHS_IOB_ENTRY_SIZE: u32 = 16;
pub(crate) const GHS_IOB_COUNT: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadCreateParams {
    pub thread: u32,
    pub entry: u32,
    pub stack: u32,
    pub stack_size: u32,
    pub priority: i32,
    pub attributes: u8,
    pub caller_thread: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadCreateLayout {
    pub stack_end: u32,
    pub aligned_stack: u32,
    pub attributes: u8,
    pub affinity: u8,
}

fn read_u8(memory: &dyn Memory, address: u32) -> Result<u8, Fault> {
    let mut byte = [0u8; 1];
    memory.read(address, &mut byte)?;
    Ok(byte[0])
}

fn read_u32(memory: &dyn Memory, address: u32) -> Result<u32, Fault> {
    let mut bytes = [0u8; 4];
    memory.read(address, &mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn write_u8(memory: &mut dyn Memory, base: u32, offset: u32, value: u8) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &[value])
}

fn write_u16(memory: &mut dyn Memory, base: u32, offset: u32, value: u16) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn write_u32(memory: &mut dyn Memory, base: u32, offset: u32, value: u32) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn write_u64(memory: &mut dyn Memory, base: u32, offset: u32, value: u64) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn guest_matches(memory: &dyn Memory, address: u32, expected: &[u8]) -> Result<bool, Fault> {
    let mut bytes = vec![0u8; expected.len()];
    memory.read(address, &mut bytes)?;
    Ok(bytes == expected)
}

pub fn uc_read_sys_config(
    memory: &mut dyn Memory,
    handle: u32,
    count: u32,
    settings: u32,
    language: u32,
) -> Result<u32, Fault> {
    if handle != 1 {
        return Ok(u32::MAX);
    }
    let total_bytes = count
        .checked_mul(SETTING_SIZE)
        .ok_or_else(|| memory.refuse("invalid UCReadSysConfig count", settings, NlAccess::Read))?;
    memory.check(settings, total_bytes, NlAccess::Read)?;
    memory.check(settings, total_bytes, NlAccess::Write)?;

    for index in 0..count {
        let setting = settings.wrapping_add(index * SETTING_SIZE);
        let is_language = guest_matches(memory, setting, LANGUAGE_KEY)?;
        let is_country = guest_matches(memory, setting, COUNTRY_KEY)?;
        let is_parental = guest_matches(memory, setting, PARENTAL_PREFIX)?;
        let kind = read_u32(memory, setting.wrapping_add(0x44))?;
        let size = read_u32(memory, setting.wrapping_add(0x4C))?;
        let output = read_u32(memory, setting.wrapping_add(0x50))?;
        let is_word = is_language || is_country;
        if (!is_word || kind != 3 || size < 4) && (!is_parental || kind != 1 || size < 1) {
            return Err(memory.refuse(
                "unsupported UCReadSysConfig setting",
                setting,
                NlAccess::Read,
            ));
        }
        memory.check(output, if is_word { 4 } else { 1 }, NlAccess::Write)?;
    }

    for index in 0..count {
        let setting = settings.wrapping_add(index * SETTING_SIZE);
        let is_language = guest_matches(memory, setting, LANGUAGE_KEY)?;
        let is_country = guest_matches(memory, setting, COUNTRY_KEY)?;
        let output = read_u32(memory, setting.wrapping_add(0x50))?;
        write_u32(memory, setting, 0x48, 0)?;
        if is_language {
            write_u32(memory, output, 0, language)?;
        } else if is_country {
            write_u32(memory, output, 0, COUNTRY_UNITED_STATES)?;
        } else {
            write_u8(memory, output, 0, 0)?;
        }
    }
    Ok(0)
}

pub fn dynload_acquire(memory: &mut dyn Memory, name: u32, out_handle: u32) -> Result<u32, Fault> {
    const INVALID_NAME_POINTER: u32 = 0xBAD1_000F;
    const INVALID_NAME: u32 = 0xBAD1_0010;
    const INVALID_HANDLE_POINTER: u32 = 0xBAD1_0011;
    const MODULE_NOT_FOUND: u32 = 0xBAD1_0023;
    if out_handle == 0 {
        return Ok(INVALID_HANDLE_POINTER);
    }
    if name == 0 {
        return Ok(INVALID_NAME_POINTER);
    }
    memory.check(out_handle, 4, NlAccess::Write)?;
    if read_u8(memory, name)? == 0 {
        return Ok(INVALID_NAME);
    }
    if guest_matches(memory, name, b"erreula.rpl\0")? {
        write_u32(memory, out_handle, 0, ERREULA_HANDLE)?;
        return Ok(0);
    }
    if guest_matches(memory, name, b"swkbd.rpl\0")? {
        write_u32(memory, out_handle, 0, SWKBD_HANDLE)?;
        return Ok(0);
    }
    write_u32(memory, out_handle, 0, 0)?;
    Ok(MODULE_NOT_FOUND)
}

pub fn dynload_find_export(
    memory: &mut dyn Memory,
    handle: u32,
    is_data: u32,
    name: u32,
    out_address: u32,
) -> Result<u32, Fault> {
    const INVALID_ARGUMENT: u32 = 0xBAD1_000F;
    const EXPORT_NOT_FOUND: u32 = 0xBAD1_0028;
    if out_address == 0 {
        return Ok(INVALID_ARGUMENT);
    }
    memory.check(out_address, 4, NlAccess::Write)?;
    if (handle != ERREULA_HANDLE && handle != SWKBD_HANDLE)
        || is_data != 0
        || name == 0
        || read_u8(memory, name)? == 0
    {
        write_u32(memory, out_address, 0, 0)?;
        return Ok(EXPORT_NOT_FOUND);
    }
    write_u32(memory, out_address, 0, ERREULA_STUB)?;
    Ok(0)
}

#[derive(Clone, Copy, Debug)]
pub struct ThreadInit {
    pub thread: u32,
    pub entry: u32,
    pub lr: u32,
    pub argc: u32,
    pub argv: u32,
    pub stack: u32,
    pub stack_end: u32,
    pub sp: u32,
    pub r2: u32,
    pub r13: u32,
    pub fpscr: u32,
    pub priority: i32,
    pub thread_id: u16,
    pub attributes: u8,
    pub affinity: u8,
}

/// Clears and writes the initial OSContext, OSThread, and stack guard words.
pub fn write_thread_struct(memory: &mut dyn Memory, init: &ThreadInit) -> Result<(), Fault> {
    let thread = init.thread;
    let aligned_stack = init.stack & !7;
    memory.write(thread, &[0u8; OS_THREAD_SIZE as usize])?;
    write_u64(memory, thread, 0, OS_CONTEXT_TAG)?;
    write_u32(memory, thread, OS_CONTEXT_GPR_OFFSET + 4, init.sp)?;
    write_u32(memory, thread, OS_CONTEXT_GPR_OFFSET + 2 * 4, init.r2)?;
    write_u32(memory, thread, OS_CONTEXT_GPR_OFFSET + 3 * 4, init.argc)?;
    write_u32(memory, thread, OS_CONTEXT_GPR_OFFSET + 4 * 4, init.argv)?;
    write_u32(memory, thread, OS_CONTEXT_GPR_OFFSET + 13 * 4, init.r13)?;
    write_u32(memory, thread, OS_CONTEXT_LR_OFFSET, init.lr)?;
    write_u32(memory, thread, OS_CONTEXT_SRR0_OFFSET, init.entry)?;
    write_u32(memory, thread, OS_CONTEXT_FPSCR_OFFSET, init.fpscr)?;
    write_u32(memory, thread, OS_CONTEXT_GQR_OFFSET + 2 * 4, 0x0004_0004)?;
    write_u32(memory, thread, OS_CONTEXT_GQR_OFFSET + 3 * 4, 0x0005_0005)?;
    write_u32(memory, thread, OS_CONTEXT_GQR_OFFSET + 4 * 4, 0x0006_0006)?;
    write_u32(memory, thread, OS_CONTEXT_GQR_OFFSET + 5 * 4, 0x0007_0007)?;
    write_u32(memory, thread, OS_CONTEXT_PIR_OFFSET, 1)?;
    write_u32(
        memory,
        thread,
        OS_CONTEXT_ATTR_OFFSET,
        u32::from(init.affinity),
    )?;

    write_u32(memory, thread, OS_THREAD_TAG_OFFSET, OS_THREAD_TAG)?;
    write_u8(memory, thread, OS_THREAD_STATE_OFFSET, THREAD_READY)?;
    write_u8(memory, thread, OS_THREAD_ATTR_OFFSET, init.attributes)?;
    write_u16(memory, thread, OS_THREAD_ID_OFFSET, init.thread_id)?;
    write_u32(memory, thread, OS_THREAD_SUSPEND_OFFSET, 1)?;
    let priority = (init.priority + 64) as u32;
    write_u32(memory, thread, OS_THREAD_PRIORITY_OFFSET, priority)?;
    write_u32(memory, thread, OS_THREAD_BASE_PRIORITY_OFFSET, priority)?;
    write_u32(memory, thread, 0x334, u32::MAX)?;
    write_u32(memory, thread, 0x370, thread)?;
    write_u32(memory, thread, 0x384, thread)?;
    write_u32(memory, thread, OS_THREAD_STACK_START_OFFSET, init.stack)?;
    write_u32(memory, thread, OS_THREAD_STACK_END_OFFSET, init.stack_end)?;
    write_u32(memory, thread, OS_THREAD_ENTRY_OFFSET, init.entry)?;
    write_u32(memory, thread, OS_THREAD_TYPE_OFFSET, 2)?;
    write_u32(memory, thread, 0x5D4, 1)?;
    write_u32(memory, thread, 0x5E0, u32::MAX)?;
    write_u32(memory, thread, 0x5EC, thread)?;
    write_u64(memory, thread, 0x620, 0x7FFF_FFFF_FFFF_FFFF)?;

    write_u32(memory, aligned_stack.wrapping_sub(4), 0, 0)?;
    write_u32(memory, aligned_stack.wrapping_sub(8), 0, 0)?;
    write_u32(memory, init.stack_end, 0, 0xDEAD_BABE)
}

pub fn write_system_info(memory: &mut dyn Memory) -> Result<(), Fault> {
    write_u32(memory, OS_SYSTEM_INFO, 0x00, BUS_CLOCK_SPEED)?;
    write_u32(memory, OS_SYSTEM_INFO, 0x04, CORE_CLOCK_SPEED)?;
    write_u64(memory, OS_SYSTEM_INFO, 0x08, 0)?;
    write_u32(memory, OS_SYSTEM_INFO, 0x10, 512 * 1024)?;
    write_u32(memory, OS_SYSTEM_INFO, 0x14, 2 * 1024 * 1024)?;
    write_u32(memory, OS_SYSTEM_INFO, 0x18, 512 * 1024)?;
    write_u32(memory, OS_SYSTEM_INFO, 0x1C, 5)
}

pub fn init_boot_thread(
    memory: &mut dyn Memory,
    address: u32,
    id: u16,
    priority: i32,
    stack_start: u32,
    stack_end: u32,
) -> Result<(), Fault> {
    memory.check(address, OS_THREAD_SIZE, NlAccess::Write)?;
    write_u64(memory, address, 0, OS_CONTEXT_TAG)?;
    write_u32(memory, address, OS_THREAD_TAG_OFFSET, OS_THREAD_TAG)?;
    write_u8(memory, address, OS_THREAD_STATE_OFFSET, THREAD_READY)?;
    write_u8(memory, address, OS_THREAD_ATTR_OFFSET, 7)?;
    write_u16(memory, address, OS_THREAD_ID_OFFSET, id)?;
    let stored = (priority + 64) as u32;
    write_u32(memory, address, OS_THREAD_PRIORITY_OFFSET, stored)?;
    write_u32(memory, address, OS_THREAD_BASE_PRIORITY_OFFSET, stored)?;
    write_u32(memory, address, OS_THREAD_STACK_START_OFFSET, stack_start)?;
    write_u32(memory, address, OS_THREAD_STACK_END_OFFSET, stack_end)?;
    write_u32(memory, address, OS_THREAD_TYPE_OFFSET, 2)
}

pub fn get_thread_priority(memory: &mut dyn Memory, thread: u32) -> Result<u32, Fault> {
    memory.check(thread, OS_THREAD_SIZE, NlAccess::Read)?;
    let base_priority = read_u32(memory, thread.wrapping_add(OS_THREAD_BASE_PRIORITY_OFFSET))?;
    match read_u32(memory, thread.wrapping_add(OS_THREAD_TYPE_OFFSET))? {
        0 => Ok(base_priority),
        1 => Ok(base_priority.wrapping_sub(32)),
        2 => Ok(base_priority.wrapping_sub(64)),
        _ => Err(memory.refuse(
            "invalid thread type",
            thread.wrapping_add(OS_THREAD_TYPE_OFFSET),
            NlAccess::Read,
        )),
    }
}

/// Decrements a thread's suspend counter and returns the previous count.
pub fn resume_thread_counter(memory: &mut dyn Memory, thread: u32) -> Result<u32, Fault> {
    let counter_addr = thread.wrapping_add(OS_THREAD_SUSPEND_OFFSET);
    memory.check(counter_addr, 4, NlAccess::Read)?;
    memory.check(counter_addr, 4, NlAccess::Write)?;
    let old = read_u32(memory, counter_addr)? as i32;
    let next = if old > 0 { old - 1 } else { 0 };
    write_u32(memory, counter_addr, 0, next as u32)?;
    Ok(old as u32)
}

pub fn set_thread_affinity(
    memory: &mut dyn Memory,
    thread: u32,
    affinity: u8,
) -> Result<(), Fault> {
    let attr_addr = thread.wrapping_add(OS_THREAD_ATTR_OFFSET);
    memory.check(attr_addr, 1, NlAccess::Write)?;
    let current = read_u8(memory, attr_addr)?;
    write_u8(memory, attr_addr, 0, (current & !7) | (affinity & 7))
}

pub fn get_thread_specific(memory: &mut dyn Memory, thread: u32, index: u32) -> Result<u32, Fault> {
    if index >= 16 {
        return Err(memory.refuse("invalid thread-specific id", index, NlAccess::Read));
    }
    read_u32(
        memory,
        thread
            .wrapping_add(OS_THREAD_SPECIFIC_OFFSET)
            .wrapping_add(index * 4),
    )
}

pub fn set_thread_specific(
    memory: &mut dyn Memory,
    thread: u32,
    index: u32,
    value: u32,
) -> Result<(), Fault> {
    if index >= 16 {
        return Err(memory.refuse("invalid thread-specific id", index, NlAccess::Write));
    }
    write_u32(memory, thread, OS_THREAD_SPECIFIC_OFFSET + index * 4, value)
}

pub fn set_thread_name(memory: &mut dyn Memory, thread: u32, name: u32) -> Result<(), Fault> {
    write_u32(memory, thread, OS_THREAD_NAME_OFFSET, name)
}

pub fn init_thread_queue(memory: &mut dyn Memory, queue: u32) -> Result<(), Fault> {
    memory.check(queue, THREAD_QUEUE_SIZE, NlAccess::Write)?;
    write_u32(memory, queue, 0, 0)?;
    write_u32(memory, queue, 4, 0)?;
    write_u32(memory, queue, 8, 0)
}

pub fn init_rendezvous(memory: &mut dyn Memory, rendezvous: u32) -> Result<(), Fault> {
    memory.check(rendezvous, RENDEZVOUS_SIZE, NlAccess::Write)?;
    for offset in [0u32, 4, 8] {
        write_u32(memory, rendezvous, offset, 0)?;
    }
    Ok(())
}

/// Marks `core` as arrived and returns true once all masked cores have arrived.
pub fn wait_rendezvous(
    memory: &mut dyn Memory,
    rendezvous: u32,
    core: u32,
    core_mask: u32,
) -> Result<bool, Fault> {
    memory.check(rendezvous, RENDEZVOUS_SIZE, NlAccess::Read)?;
    memory.check(rendezvous, RENDEZVOUS_SIZE, NlAccess::Write)?;
    write_u32(memory, rendezvous, core * 4, 1)?;
    let mut complete = true;
    for index in 0..3u32 {
        if (core_mask & (1 << index)) != 0
            && read_u32(memory, rendezvous.wrapping_add(index * 4))? == 0
        {
            complete = false;
        }
    }
    Ok(complete)
}

pub const fn is_address_range_dc_valid(begin: u32, size: u32) -> bool {
    let end = begin.wrapping_add(size).wrapping_sub(1);
    (begin < INVALID_DC_BEGIN && end < INVALID_DC_BEGIN)
        || (begin > INVALID_DC_END && end > INVALID_DC_END)
}

pub fn write_calendar_time(memory: &mut dyn Memory, out: u32, ticks: i64) -> Result<(), Fault> {
    memory.check(out, CALENDAR_TIME_SIZE, NlAccess::Write)?;
    let time = crate::time::ticks_to_calendar(ticks);
    let fields = [
        time.second,
        time.minute,
        time.hour,
        time.day_of_month,
        time.month,
        time.year,
        time.day_of_week,
        time.day_of_year,
        time.millisecond,
        time.microsecond,
    ];
    for (index, field) in fields.into_iter().enumerate() {
        write_u32(memory, out, index as u32 * 4, field as u32)?;
    }
    Ok(())
}

/// Validates `OSCreateThread` arguments and resolves inherited core affinity.
pub fn validate_create_thread(
    memory: &mut dyn Memory,
    params: &ThreadCreateParams,
) -> Result<ThreadCreateLayout, Fault> {
    if (params.thread & 7) != 0 {
        return Err(memory.refuse("invalid OSThread alignment", params.thread, NlAccess::Write));
    }
    if params.entry == 0 || (params.entry & 3) != 0 {
        return Err(memory.refuse("invalid thread entry", params.entry, NlAccess::Execute));
    }
    if (params.stack & 3) != 0
        || params.stack_size < 8
        || (params.stack_size & 3) != 0
        || params.stack < params.stack_size
    {
        return Err(memory.refuse("invalid thread stack", params.stack, NlAccess::Write));
    }
    if !(0..=31).contains(&params.priority) {
        return Err(memory.refuse(
            "thread priority out of range",
            params.priority as u32,
            NlAccess::Read,
        ));
    }
    let stack_end = params.stack - params.stack_size;
    let aligned_stack = params.stack & !7;
    memory.check(params.thread, OS_THREAD_SIZE, NlAccess::Write)?;
    memory.check(stack_end, params.stack_size, NlAccess::Write)?;
    memory.check(params.entry, 4, NlAccess::Execute)?;

    let mut attributes = params.attributes;
    if (attributes & 7) == 0 {
        let caller_attr = read_u8(
            memory,
            params.caller_thread.wrapping_add(OS_THREAD_ATTR_OFFSET),
        )?;
        attributes |= caller_attr & 7;
    }
    let affinity = attributes & 7;
    if affinity == 0 {
        return Err(memory.refuse("thread has no affinity", params.thread, NlAccess::Write));
    }
    Ok(ThreadCreateLayout {
        stack_end,
        aligned_stack,
        attributes,
        affinity,
    })
}

/// Checks whether `pointer` refers to a valid GHS `FILE` entry starting at `base`.
pub fn ghs_flock_ptr(base: u32, alias: u32, pointer: u32, flocks_base: u32) -> Option<u32> {
    let span = GHS_IOB_ENTRY_SIZE * GHS_IOB_COUNT;
    let index_in = |candidate: u32| -> Option<u32> {
        let offset = pointer.checked_sub(candidate)?;
        (offset < span && offset.is_multiple_of(GHS_IOB_ENTRY_SIZE))
            .then_some(offset / GHS_IOB_ENTRY_SIZE)
    };
    let index = index_in(base).or_else(|| (alias != 0).then(|| index_in(alias)).flatten())?;
    Some(flocks_base.wrapping_add(index * 4))
}

/// Writes the shared font pointer and byte length for `OSGetSharedData`.
pub fn write_shared_font_ptrs(
    memory: &mut dyn Memory,
    out_address: u32,
    out_size: u32,
    address: u32,
    size: u32,
) -> Result<(), Fault> {
    memory.check(out_address, 4, NlAccess::Write)?;
    memory.check(out_size, 4, NlAccess::Write)?;
    write_u32(memory, out_address, 0, address)?;
    write_u32(memory, out_size, 0, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn sys_config_returns_english_us_and_zero_parental() {
        let mut ram = Ram(vec![0; 0x200]);
        let s0 = BASE;
        let s1 = BASE + SETTING_SIZE;
        let out0 = BASE + 0x100;
        let out1 = BASE + 0x104;
        ram.write(s0, LANGUAGE_KEY).unwrap();
        write_u32(&mut ram, s0, 0x44, 3).unwrap();
        write_u32(&mut ram, s0, 0x4C, 4).unwrap();
        write_u32(&mut ram, s0, 0x50, out0).unwrap();
        ram.write(s1, b"p_acct1.pin\0").unwrap();
        write_u32(&mut ram, s1, 0x44, 1).unwrap();
        write_u32(&mut ram, s1, 0x4C, 1).unwrap();
        write_u32(&mut ram, s1, 0x50, out1).unwrap();
        assert_eq!(
            uc_read_sys_config(&mut ram, 1, 2, BASE, LANGUAGE_ENGLISH).unwrap(),
            0
        );
        assert_eq!(read_u32(&ram, out0).unwrap(), LANGUAGE_ENGLISH);
        assert_eq!(uc_read_sys_config(&mut ram, 1, 2, BASE, 2).unwrap(), 0);
        assert_eq!(read_u32(&ram, out0).unwrap(), 2);
        assert_eq!(read_u8(&ram, out1).unwrap(), 0);
    }

    #[test]
    fn dynload_resolves_only_known_stub_modules() {
        let mut ram = Ram(vec![0; 0x100]);
        let name = BASE;
        let out = BASE + 0x40;
        ram.write(name, b"erreula.rpl\0").unwrap();
        assert_eq!(dynload_acquire(&mut ram, name, out).unwrap(), 0);
        let handle = read_u32(&ram, out).unwrap();
        assert_eq!(handle, ERREULA_HANDLE);
        assert_eq!(
            dynload_find_export(&mut ram, handle, 0, name, out).unwrap(),
            0
        );
        assert_eq!(read_u32(&ram, out).unwrap(), ERREULA_STUB);
    }

    #[test]
    fn thread_helpers_and_rendezvous_work() {
        let mut ram = Ram(vec![0; 0x800]);
        init_boot_thread(&mut ram, BASE, 7, 16, BASE + 0x700, BASE + 0x600).unwrap();
        assert_eq!(get_thread_priority(&mut ram, BASE).unwrap(), 16);

        write_u32(&mut ram, BASE, OS_THREAD_SUSPEND_OFFSET, 2).unwrap();
        assert_eq!(resume_thread_counter(&mut ram, BASE).unwrap(), 2);
        assert_eq!(resume_thread_counter(&mut ram, BASE).unwrap(), 1);
        assert_eq!(resume_thread_counter(&mut ram, BASE).unwrap(), 0);

        set_thread_affinity(&mut ram, BASE, 3).unwrap();
        assert_eq!(read_u8(&ram, BASE + OS_THREAD_ATTR_OFFSET).unwrap() & 7, 3);

        set_thread_specific(&mut ram, BASE, 5, 0x1234_5678).unwrap();
        assert_eq!(get_thread_specific(&mut ram, BASE, 5).unwrap(), 0x1234_5678);
        assert!(get_thread_specific(&mut ram, BASE, 16).is_err());

        let rdv = BASE + 0x740;
        init_rendezvous(&mut ram, rdv).unwrap();
        assert!(!wait_rendezvous(&mut ram, rdv, 0, 0b011).unwrap());
        assert!(wait_rendezvous(&mut ram, rdv, 1, 0b011).unwrap());

        assert!(is_address_range_dc_valid(0x1000_0000, 0x100));
        assert!(!is_address_range_dc_valid(0xE800_1000, 0x100));
    }

    #[test]
    fn create_thread_validation_inherits_affinity_and_rejects_bad_inputs() {
        let mut ram = Ram(vec![0; 0x1000]);
        let caller = BASE;
        let thread = BASE + 0x700;
        let stack_top = BASE + 0xF04;
        write_u8(&mut ram, caller, OS_THREAD_ATTR_OFFSET, 0b010).unwrap();

        let params = ThreadCreateParams {
            thread,
            entry: BASE + 0x100,
            stack: stack_top,
            stack_size: 0x100,
            priority: 16,
            attributes: 0,
            caller_thread: caller,
        };
        let layout = validate_create_thread(&mut ram, &params).unwrap();
        assert_eq!(layout.stack_end, stack_top - 0x100);
        assert_eq!(layout.aligned_stack, stack_top & !7);
        assert_eq!(layout.affinity, 0b010);

        let mut bad = params;
        bad.priority = 32;
        assert!(validate_create_thread(&mut ram, &bad).is_err());

        bad = params;
        bad.entry = BASE + 0x101;
        assert!(validate_create_thread(&mut ram, &bad).is_err());

        bad = params;
        bad.thread = thread + 4;
        assert!(validate_create_thread(&mut ram, &bad).is_err());
    }

    #[test]
    fn ghs_flock_ptr_and_shared_font_ptrs_work() {
        let base = 0x0100_1000;
        let alias = 0xC000_5AB0;
        let flocks = 0x0100_2000;
        assert_eq!(ghs_flock_ptr(base, alias, base, flocks), Some(flocks));
        assert_eq!(
            ghs_flock_ptr(base, alias, base + 0x20, flocks),
            Some(flocks + 8)
        );
        assert_eq!(
            ghs_flock_ptr(base, alias, alias + 0x10, flocks),
            Some(flocks + 4)
        );
        assert_eq!(ghs_flock_ptr(base, alias, base + 0x04, flocks), None);
        assert_eq!(
            ghs_flock_ptr(
                base,
                alias,
                base + GHS_IOB_COUNT * GHS_IOB_ENTRY_SIZE,
                flocks
            ),
            None
        );

        let mut ram = Ram(vec![0; 0x20]);
        write_shared_font_ptrs(&mut ram, BASE, BASE + 4, 0x1234_0000, 0x5678).unwrap();
        assert_eq!(read_u32(&ram, BASE).unwrap(), 0x1234_0000);
        assert_eq!(read_u32(&ram, BASE + 4).unwrap(), 0x5678);
    }
}
