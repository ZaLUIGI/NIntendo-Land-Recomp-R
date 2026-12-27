//! Coreinit mutexes, events, and message queues with priority-ordered wait queues.

use std::collections::BTreeMap;
use std::ffi::c_void;

use crate::time::nanoseconds_to_ticks;
use nl_guest::{Fault, Memory, NlAccess};

const OS_MUTEX_SIZE: u32 = 0x2C;
const MUTEX_TAG_OFFSET: u32 = 0x00;
const MUTEX_QUEUE_HEAD_OFFSET: u32 = 0x0C;
const MUTEX_OWNER_OFFSET: u32 = 0x1C;
const MUTEX_RECURSION_OFFSET: u32 = 0x20;
const OS_MUTEX_TAG: u32 = 0x6D55_7458;

const OS_MESSAGE_QUEUE_SIZE: u32 = 0x3C;
const MESSAGE_QUEUE_TAG_OFFSET: u32 = 0x00;
const MESSAGE_QUEUE_NAME_OFFSET: u32 = 0x04;
const MESSAGE_QUEUE_SEND_QUEUE_OFFSET: u32 = 0x0C;
const MESSAGE_QUEUE_RECV_QUEUE_OFFSET: u32 = 0x1C;
const MESSAGE_QUEUE_MESSAGES_OFFSET: u32 = 0x2C;
const MESSAGE_QUEUE_SIZE_OFFSET: u32 = 0x30;
const MESSAGE_QUEUE_FIRST_OFFSET: u32 = 0x34;
const MESSAGE_QUEUE_USED_OFFSET: u32 = 0x38;
const THREAD_QUEUE_HEAD_OFFSET: u32 = 0x00;
const THREAD_QUEUE_TAIL_OFFSET: u32 = 0x04;
const THREAD_QUEUE_PARENT_OFFSET: u32 = 0x08;
const OS_MESSAGE_QUEUE_TAG: u32 = 0x6D53_6751;
const OS_MESSAGE_SIZE: u32 = 0x10;
const MESSAGE_FLAG_BLOCKING: u32 = 0x1;
const MESSAGE_FLAG_HIGH_PRIORITY: u32 = 0x2;

const OS_EVENT_SIZE: u32 = 0x24;
const OS_EVENT_TAG: u32 = 0x6556_6E54;
const EVENT_NAME_OFFSET: u32 = 0x04;
const EVENT_VALUE_OFFSET: u32 = 0x0C;
const EVENT_QUEUE_OFFSET: u32 = 0x10;
const EVENT_MODE_OFFSET: u32 = 0x20;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlSyncOutcome {
    Return,
    Block,
    BlockTimed,
    Reschedule,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NlSyncResult {
    pub outcome: NlSyncOutcome,
    pub write_r3: bool,
    pub return_value: u32,
    pub wait_object: u32,
    pub timeout_ticks: u64,
}

impl NlSyncResult {
    const fn ret() -> Self {
        Self {
            outcome: NlSyncOutcome::Return,
            write_r3: false,
            return_value: 0,
            wait_object: 0,
            timeout_ticks: 0,
        }
    }

    const fn ret_val(value: u32) -> Self {
        Self {
            outcome: NlSyncOutcome::Return,
            write_r3: true,
            return_value: value,
            wait_object: 0,
            timeout_ticks: 0,
        }
    }

    const fn block(object: u32) -> Self {
        Self {
            outcome: NlSyncOutcome::Block,
            write_r3: false,
            return_value: 0,
            wait_object: object,
            timeout_ticks: 0,
        }
    }

    const fn block_timed(object: u32, timeout_ticks: u64) -> Self {
        Self {
            outcome: NlSyncOutcome::BlockTimed,
            write_r3: false,
            return_value: 0,
            wait_object: object,
            timeout_ticks,
        }
    }

    const fn reschedule(write_r3: bool, return_value: u32) -> Self {
        Self {
            outcome: NlSyncOutcome::Reschedule,
            write_r3,
            return_value,
            wait_object: 0,
            timeout_ticks: 0,
        }
    }
}

pub type WakeCallback = unsafe extern "C" fn(context: *mut c_void, thread: u32);

#[derive(Clone, Copy)]
struct Waiter {
    thread: u32,
    priority: i32,
    sequence: u64,
}

#[derive(Default)]
struct MutexState {
    owner: u32,
    recursion: u32,
    granted: u32,
    waiters: Vec<Waiter>,
}

#[derive(Default)]
struct MessageQueueState {
    send_waiters: Vec<Waiter>,
    recv_waiters: Vec<Waiter>,
}

#[derive(Default)]
struct EventState {
    waiters: Vec<Waiter>,
    granted: Vec<u32>,
}

fn waiter_key(waiter: &Waiter) -> (i32, u64) {
    (waiter.priority, waiter.sequence)
}

fn read_u32(memory: &dyn Memory, base: u32, offset: u32) -> Result<u32, Fault> {
    let mut bytes = [0u8; 4];
    memory.read(base.wrapping_add(offset), &mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn write_u32(memory: &mut dyn Memory, base: u32, offset: u32, value: u32) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn mirror_thread_queue(
    memory: &mut dyn Memory,
    base: u32,
    head_offset: u32,
    waiters: &[Waiter],
) -> Result<(), Fault> {
    let head = waiters.iter().min_by_key(|w| waiter_key(w)).map_or(0, |w| w.thread);
    let tail = waiters.iter().max_by_key(|w| waiter_key(w)).map_or(0, |w| w.thread);
    write_u32(memory, base, head_offset, head)?;
    write_u32(memory, base, head_offset + 4, tail)
}

fn mirror_mutex(memory: &mut dyn Memory, address: u32, state: &MutexState) -> Result<(), Fault> {
    mirror_thread_queue(memory, address, MUTEX_QUEUE_HEAD_OFFSET, &state.waiters)?;
    write_u32(memory, address, MUTEX_OWNER_OFFSET, state.owner)?;
    write_u32(memory, address, MUTEX_RECURSION_OFFSET, state.recursion)
}

#[derive(Default)]
pub struct Sync {
    mutexes: BTreeMap<u32, MutexState>,
    events: BTreeMap<u32, EventState>,
    queues: BTreeMap<u32, MessageQueueState>,
    wait_sequence: u64,
}

impl Sync {
    pub fn seed_mutex(&mut self, address: u32, owner: u32, recursion: u32) {
        self.mutexes.insert(
            address,
            MutexState {
                owner,
                recursion,
                granted: 0,
                waiters: Vec::new(),
            },
        );
    }

    pub fn mutex_owner(&self, address: u32) -> u32 {
        self.mutexes[&address].owner
    }

    pub fn mutex_recursion(&self, address: u32) -> u32 {
        self.mutexes[&address].recursion
    }

    pub fn seed_message_queue(&mut self, address: u32) {
        self.queues.insert(address, MessageQueueState::default());
    }

    pub fn erase_mutex(&mut self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        self.check_mutex(memory, address)?;
        let state = &self.mutexes[&address];
        if state.owner != 0 || !state.waiters.is_empty() {
            return Err(memory.refuse("destroying locked GHS mutex", address, NlAccess::Read));
        }
        self.mutexes.remove(&address);
        Ok(())
    }

    fn next_sequence(&mut self) -> u64 {
        let value = self.wait_sequence;
        self.wait_sequence = self.wait_sequence.wrapping_add(1);
        value
    }

    fn check_mutex(&self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        if address & 3 != 0 {
            return Err(memory.refuse("invalid mutex alignment", address, NlAccess::Read));
        }
        memory.check(address, OS_MUTEX_SIZE, NlAccess::Read)?;
        if !self.mutexes.contains_key(&address)
            || read_u32(memory, address, MUTEX_TAG_OFFSET)? != OS_MUTEX_TAG
        {
            return Err(memory.refuse("invalid mutex", address, NlAccess::Read));
        }
        Ok(())
    }

    fn check_event(&self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        memory.check(address, OS_EVENT_SIZE, NlAccess::Read)?;
        if !self.events.contains_key(&address) || read_u32(memory, address, 0)? != OS_EVENT_TAG {
            return Err(memory.refuse("invalid event", address, NlAccess::Read));
        }
        Ok(())
    }

    fn check_queue(&self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        memory.check(address, OS_MESSAGE_QUEUE_SIZE, NlAccess::Read)?;
        if !self.queues.contains_key(&address)
            || read_u32(memory, address, MESSAGE_QUEUE_TAG_OFFSET)? != OS_MESSAGE_QUEUE_TAG
        {
            return Err(memory.refuse("invalid message queue", address, NlAccess::Read));
        }
        Ok(())
    }

    pub fn init_mutex(&mut self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        if address & 3 != 0 {
            return Err(memory.refuse("invalid mutex alignment", address, NlAccess::Read));
        }
        memory.check(address, OS_MUTEX_SIZE, NlAccess::Write)?;
        memory.write(address, &[0u8; OS_MUTEX_SIZE as usize])?;
        write_u32(memory, address, MUTEX_TAG_OFFSET, OS_MUTEX_TAG)?;
        self.mutexes.insert(address, MutexState::default());
        Ok(())
    }

    pub fn lock_mutex(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        current: u32,
        priority: i32,
    ) -> Result<NlSyncResult, Fault> {
        self.check_mutex(memory, address)?;
        let sequence = self.next_sequence();
        let state = self.mutexes.get_mut(&address).expect("mutex exists");
        if state.owner == 0 {
            state.owner = current;
            state.recursion = 1;
            state.granted = 0;
            mirror_mutex(memory, address, state)?;
            return Ok(NlSyncResult::ret());
        }
        if state.owner == current {
            if state.granted == current {
                state.granted = 0;
            } else {
                if state.recursion == u32::MAX {
                    return Err(memory.refuse("mutex recursion overflow", address, NlAccess::Read));
                }
                state.recursion += 1;
            }
            mirror_mutex(memory, address, state)?;
            return Ok(NlSyncResult::ret());
        }
        if state.waiters.iter().all(|w| w.thread != current) {
            state.waiters.push(Waiter {
                thread: current,
                priority,
                sequence,
            });
        }
        mirror_mutex(memory, address, state)?;
        Ok(NlSyncResult::block(address))
    }

    pub fn try_lock_mutex(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        current: u32,
    ) -> Result<u32, Fault> {
        self.check_mutex(memory, address)?;
        let state = self.mutexes.get_mut(&address).expect("mutex exists");
        if state.owner != 0 && state.owner != current {
            return Ok(0);
        }
        if state.owner == current && state.recursion == u32::MAX {
            return Err(memory.refuse("mutex recursion overflow", address, NlAccess::Read));
        }
        memory.check(address, OS_MUTEX_SIZE, NlAccess::Write)?;
        if state.owner == 0 {
            state.owner = current;
            state.recursion = 1;
            state.granted = 0;
        } else {
            state.recursion += 1;
        }
        mirror_mutex(memory, address, state)?;
        Ok(1)
    }

    /// # Safety
    /// `wake` must be safe to call with `context`.
    pub unsafe fn unlock_mutex(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        current: u32,
        context: *mut c_void,
        wake: WakeCallback,
    ) -> Result<(), Fault> {
        self.check_mutex(memory, address)?;
        let state = self.mutexes.get_mut(&address).expect("mutex exists");
        if state.owner != current {
            return Err(memory.refuse("mutex unlock by non-owner", address, NlAccess::Read));
        }
        if state.recursion > 1 {
            state.recursion -= 1;
            return mirror_mutex(memory, address, state);
        }
        if state.waiters.is_empty() {
            state.owner = 0;
            state.recursion = 0;
            state.granted = 0;
            return mirror_mutex(memory, address, state);
        }
        let next = state
            .waiters
            .iter()
            .enumerate()
            .min_by_key(|(_, w)| waiter_key(w))
            .map(|(i, _)| i)
            .expect("waiters is non-empty");
        let woken = state.waiters.remove(next).thread;
        state.owner = woken;
        state.recursion = 1;
        state.granted = woken;
        mirror_mutex(memory, address, state)?;
        unsafe { wake(context, woken) };
        Ok(())
    }

    pub fn init_event(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        value: bool,
        mode: u32,
    ) -> Result<(), Fault> {
        memory.check(address, OS_EVENT_SIZE, NlAccess::Write)?;
        write_u32(memory, address, 0, OS_EVENT_TAG)?;
        write_u32(memory, address, EVENT_NAME_OFFSET, 0)?;
        write_u32(memory, address, EVENT_VALUE_OFFSET, u32::from(value))?;
        write_u32(memory, address, EVENT_QUEUE_OFFSET, 0)?;
        write_u32(memory, address, EVENT_QUEUE_OFFSET + 4, 0)?;
        write_u32(memory, address, EVENT_QUEUE_OFFSET + 8, address)?;
        write_u32(memory, address, EVENT_MODE_OFFSET, mode)?;
        self.events.insert(address, EventState::default());
        Ok(())
    }

    pub fn reset_event(&mut self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        self.check_event(memory, address)?;
        write_u32(memory, address, EVENT_VALUE_OFFSET, 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn wait_event(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        current: u32,
        priority: i32,
        timed: bool,
        timeout_nanoseconds: u64,
        timed_out: bool,
    ) -> Result<NlSyncResult, Fault> {
        self.check_event(memory, address)?;
        memory.check(address, OS_EVENT_SIZE, NlAccess::Write)?;
        let mode = read_u32(memory, address, EVENT_MODE_OFFSET)?;
        if mode > 1 {
            return Err(memory.refuse("invalid event mode", address, NlAccess::Read));
        }
        let finish = |signalled: bool| {
            if timed {
                NlSyncResult::ret_val(u32::from(signalled))
            } else {
                NlSyncResult::ret()
            }
        };
        if timed && timed_out {
            return Ok(finish(false));
        }
        let sequence = self.next_sequence();
        let state = self.events.get_mut(&address).expect("event exists");
        if let Some(pos) = state.granted.iter().position(|&t| t == current) {
            state.granted.remove(pos);
            return Ok(finish(true));
        }
        if read_u32(memory, address, EVENT_VALUE_OFFSET)? != 0 {
            if mode == 1 {
                write_u32(memory, address, EVENT_VALUE_OFFSET, 0)?;
            }
            return Ok(finish(true));
        }
        if timed && timeout_nanoseconds == 0 {
            return Ok(finish(false));
        }
        if state.waiters.iter().all(|w| w.thread != current) {
            state.waiters.push(Waiter {
                thread: current,
                priority,
                sequence,
            });
            mirror_thread_queue(memory, address, EVENT_QUEUE_OFFSET, &state.waiters)?;
        }
        if timed {
            Ok(NlSyncResult::block_timed(
                address,
                nanoseconds_to_ticks(timeout_nanoseconds),
            ))
        } else {
            Ok(NlSyncResult::block(address))
        }
    }

    pub fn cancel_timed_wait(
        &mut self,
        memory: &mut dyn Memory,
        thread: u32,
        wait_object: u32,
    ) -> Result<(), Fault> {
        let Some(state) = self.events.get_mut(&wait_object) else {
            return Ok(());
        };
        state.waiters.retain(|w| w.thread != thread);
        mirror_thread_queue(memory, wait_object, EVENT_QUEUE_OFFSET, &state.waiters)
    }

    /// # Safety
    /// `wake` must be safe to call with `context`.
    pub unsafe fn signal_event(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        all: bool,
        context: *mut c_void,
        wake: WakeCallback,
    ) -> Result<NlSyncResult, Fault> {
        self.check_event(memory, address)?;
        memory.check(address, OS_EVENT_SIZE, NlAccess::Write)?;
        let mode = read_u32(memory, address, EVENT_MODE_OFFSET)?;
        if mode > 1 {
            return Err(memory.refuse("invalid event mode", address, NlAccess::Read));
        }
        if read_u32(memory, address, EVENT_VALUE_OFFSET)? != 0 {
            return Ok(NlSyncResult::ret());
        }
        let state = self.events.get_mut(&address).expect("event exists");
        if state.waiters.is_empty() {
            write_u32(memory, address, EVENT_VALUE_OFFSET, 1)?;
            return Ok(NlSyncResult::ret());
        }
        if mode == 1 && !all {
            let next = state
                .waiters
                .iter()
                .enumerate()
                .min_by_key(|(_, w)| waiter_key(w))
                .map(|(i, _)| i)
                .expect("waiters is non-empty");
            let thread = state.waiters.remove(next).thread;
            state.granted.push(thread);
            mirror_thread_queue(memory, address, EVENT_QUEUE_OFFSET, &state.waiters)?;
            unsafe { wake(context, thread) };
        } else {
            if mode == 0 {
                write_u32(memory, address, EVENT_VALUE_OFFSET, 1)?;
            }
            for waiter in state.waiters.drain(..) {
                if mode == 1 {
                    state.granted.push(waiter.thread);
                }
                unsafe { wake(context, waiter.thread) };
            }
            mirror_thread_queue(memory, address, EVENT_QUEUE_OFFSET, &state.waiters)?;
        }
        Ok(NlSyncResult::reschedule(false, 0))
    }

    pub fn init_message_queue(
        &mut self,
        memory: &mut dyn Memory,
        queue: u32,
        messages: u32,
        size: u32,
    ) -> Result<(), Fault> {
        memory.check(queue, OS_MESSAGE_QUEUE_SIZE, NlAccess::Write)?;
        write_u32(memory, queue, MESSAGE_QUEUE_TAG_OFFSET, OS_MESSAGE_QUEUE_TAG)?;
        write_u32(memory, queue, MESSAGE_QUEUE_NAME_OFFSET, 0)?;
        for offset in [MESSAGE_QUEUE_SEND_QUEUE_OFFSET, MESSAGE_QUEUE_RECV_QUEUE_OFFSET] {
            write_u32(memory, queue, offset + THREAD_QUEUE_HEAD_OFFSET, 0)?;
            write_u32(memory, queue, offset + THREAD_QUEUE_TAIL_OFFSET, 0)?;
            write_u32(memory, queue, offset + THREAD_QUEUE_PARENT_OFFSET, queue)?;
        }
        write_u32(memory, queue, MESSAGE_QUEUE_MESSAGES_OFFSET, messages)?;
        write_u32(memory, queue, MESSAGE_QUEUE_SIZE_OFFSET, size)?;
        write_u32(memory, queue, MESSAGE_QUEUE_FIRST_OFFSET, 0)?;
        write_u32(memory, queue, MESSAGE_QUEUE_USED_OFFSET, 0)?;
        self.queues.insert(queue, MessageQueueState::default());
        Ok(())
    }

    /// # Safety
    /// `wake` must be safe to call with `context`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn send_message(
        &mut self,
        memory: &mut dyn Memory,
        queue: u32,
        message: u32,
        flags: u32,
        current: u32,
        priority: i32,
        context: *mut c_void,
        wake: WakeCallback,
    ) -> Result<NlSyncResult, Fault> {
        self.check_queue(memory, queue)?;
        memory.check(queue, OS_MESSAGE_QUEUE_SIZE, NlAccess::Write)?;
        let messages = read_u32(memory, queue, MESSAGE_QUEUE_MESSAGES_OFFSET)?;
        let size = read_u32(memory, queue, MESSAGE_QUEUE_SIZE_OFFSET)?;
        let first = read_u32(memory, queue, MESSAGE_QUEUE_FIRST_OFFSET)?;
        let used = read_u32(memory, queue, MESSAGE_QUEUE_USED_OFFSET)?;
        if used > size || (size != 0 && first >= size) {
            return Err(memory.refuse("corrupt message queue ring", queue, NlAccess::Read));
        }
        let buffer_bytes = u64::from(size) * u64::from(OS_MESSAGE_SIZE);
        let buffer_bytes = u32::try_from(buffer_bytes)
            .map_err(|_| memory.refuse("message buffer overflow", messages, NlAccess::Write))?;
        memory.check(messages, buffer_bytes, NlAccess::Write)?;
        memory.check(message, OS_MESSAGE_SIZE, NlAccess::Read)?;

        let sequence = self.next_sequence();
        let state = self.queues.get_mut(&queue).expect("queue exists");
        if used == size {
            if flags & MESSAGE_FLAG_BLOCKING == 0 {
                return Ok(NlSyncResult::ret_val(0));
            }
            if state.send_waiters.iter().all(|w| w.thread != current) {
                state.send_waiters.push(Waiter {
                    thread: current,
                    priority,
                    sequence,
                });
                mirror_thread_queue(
                    memory,
                    queue,
                    MESSAGE_QUEUE_SEND_QUEUE_OFFSET,
                    &state.send_waiters,
                )?;
            }
            return Ok(NlSyncResult::block(queue));
        }
        if let Some(pos) = state.send_waiters.iter().position(|w| w.thread == current) {
            state.send_waiters.remove(pos);
            mirror_thread_queue(
                memory,
                queue,
                MESSAGE_QUEUE_SEND_QUEUE_OFFSET,
                &state.send_waiters,
            )?;
        }

        let slot = if flags & MESSAGE_FLAG_HIGH_PRIORITY != 0 {
            let slot = if first == 0 { size - 1 } else { first - 1 };
            write_u32(memory, queue, MESSAGE_QUEUE_FIRST_OFFSET, slot)?;
            slot
        } else {
            (first + used) % size
        };
        let mut payload = [0u8; OS_MESSAGE_SIZE as usize];
        memory.read(message, &mut payload)?;
        memory.write(messages.wrapping_add(slot * OS_MESSAGE_SIZE), &payload)?;
        write_u32(memory, queue, MESSAGE_QUEUE_USED_OFFSET, used + 1)?;
        if !state.recv_waiters.is_empty() {
            let next = state
                .recv_waiters
                .iter()
                .enumerate()
                .min_by_key(|(_, w)| waiter_key(w))
                .map(|(i, _)| i)
                .expect("waiters is non-empty");
            let thread = state.recv_waiters.remove(next).thread;
            mirror_thread_queue(
                memory,
                queue,
                MESSAGE_QUEUE_RECV_QUEUE_OFFSET,
                &state.recv_waiters,
            )?;
            unsafe { wake(context, thread) };
            return Ok(NlSyncResult::reschedule(true, 1));
        }
        Ok(NlSyncResult::ret_val(1))
    }

    /// # Safety
    /// `wake` must be safe to call with `context`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn receive_message(
        &mut self,
        memory: &mut dyn Memory,
        queue: u32,
        message: u32,
        flags: u32,
        current: u32,
        priority: i32,
        context: *mut c_void,
        wake: WakeCallback,
    ) -> Result<NlSyncResult, Fault> {
        self.check_queue(memory, queue)?;
        memory.check(queue, OS_MESSAGE_QUEUE_SIZE, NlAccess::Write)?;
        let messages = read_u32(memory, queue, MESSAGE_QUEUE_MESSAGES_OFFSET)?;
        let size = read_u32(memory, queue, MESSAGE_QUEUE_SIZE_OFFSET)?;
        let first = read_u32(memory, queue, MESSAGE_QUEUE_FIRST_OFFSET)?;
        let used = read_u32(memory, queue, MESSAGE_QUEUE_USED_OFFSET)?;
        if used > size || (size != 0 && first >= size) {
            return Err(memory.refuse("corrupt message queue ring", queue, NlAccess::Read));
        }
        let buffer_bytes = u64::from(size) * u64::from(OS_MESSAGE_SIZE);
        let buffer_bytes = u32::try_from(buffer_bytes)
            .map_err(|_| memory.refuse("message buffer overflow", messages, NlAccess::Read))?;
        memory.check(messages, buffer_bytes, NlAccess::Read)?;
        memory.check(message, OS_MESSAGE_SIZE, NlAccess::Write)?;

        let sequence = self.next_sequence();
        let state = self.queues.get_mut(&queue).expect("queue exists");
        if used == 0 {
            if flags & MESSAGE_FLAG_BLOCKING == 0 {
                return Ok(NlSyncResult::ret_val(0));
            }
            if state.recv_waiters.iter().all(|w| w.thread != current) {
                state.recv_waiters.push(Waiter {
                    thread: current,
                    priority,
                    sequence,
                });
                mirror_thread_queue(
                    memory,
                    queue,
                    MESSAGE_QUEUE_RECV_QUEUE_OFFSET,
                    &state.recv_waiters,
                )?;
            }
            return Ok(NlSyncResult::block(queue));
        }
        if let Some(pos) = state.recv_waiters.iter().position(|w| w.thread == current) {
            state.recv_waiters.remove(pos);
            mirror_thread_queue(
                memory,
                queue,
                MESSAGE_QUEUE_RECV_QUEUE_OFFSET,
                &state.recv_waiters,
            )?;
        }

        let mut payload = [0u8; OS_MESSAGE_SIZE as usize];
        memory.read(messages.wrapping_add(first * OS_MESSAGE_SIZE), &mut payload)?;
        memory.write(message, &payload)?;
        write_u32(memory, queue, MESSAGE_QUEUE_FIRST_OFFSET, (first + 1) % size)?;
        write_u32(memory, queue, MESSAGE_QUEUE_USED_OFFSET, used - 1)?;
        if !state.send_waiters.is_empty() {
            let next = state
                .send_waiters
                .iter()
                .enumerate()
                .min_by_key(|(_, w)| waiter_key(w))
                .map(|(i, _)| i)
                .expect("waiters is non-empty");
            let thread = state.send_waiters.remove(next).thread;
            mirror_thread_queue(
                memory,
                queue,
                MESSAGE_QUEUE_SEND_QUEUE_OFFSET,
                &state.send_waiters,
            )?;
            unsafe { wake(context, thread) };
            return Ok(NlSyncResult::reschedule(true, 1));
        }
        Ok(NlSyncResult::ret_val(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};
    use std::cell::RefCell;

    unsafe extern "C" fn record_wake(context: *mut c_void, thread: u32) {
        unsafe { &*context.cast::<RefCell<Vec<u32>>>() }
            .borrow_mut()
            .push(thread);
    }

    #[test]
    fn mutex_hands_ownership_to_highest_priority_waiter() {
        let mut ram = Ram(vec![0; 0x200]);
        let mut sync = Sync::default();
        sync.init_mutex(&mut ram, BASE).unwrap();
        assert_eq!(sync.lock_mutex(&mut ram, BASE, 1, 16).unwrap().outcome, NlSyncOutcome::Return);
        assert_eq!(sync.lock_mutex(&mut ram, BASE, 2, 20).unwrap().outcome, NlSyncOutcome::Block);
        assert_eq!(sync.lock_mutex(&mut ram, BASE, 3, 10).unwrap().outcome, NlSyncOutcome::Block);

        let woken = RefCell::new(Vec::new());
        unsafe {
            sync.unlock_mutex(
                &mut ram,
                BASE,
                1,
                (&woken as *const RefCell<Vec<u32>>).cast_mut().cast(),
                record_wake,
            )
            .unwrap();
        }
        assert_eq!(*woken.borrow(), [3u32]);
        assert_eq!(sync.mutex_owner(BASE), 3);
    }

    #[test]
    fn message_queue_orders_normal_and_high_priority_messages() {
        let mut ram = Ram(vec![0; 0x400]);
        let mut sync = Sync::default();
        let queue = BASE;
        let ring = BASE + 0x100;
        let msg_a = BASE + 0x200;
        let msg_b = BASE + 0x220;
        let out = BASE + 0x240;
        ram.write(msg_a, &[1; 16]).unwrap();
        ram.write(msg_b, &[2; 16]).unwrap();
        sync.init_message_queue(&mut ram, queue, ring, 2).unwrap();
        let woken = RefCell::new(Vec::new());
        let ctx = (&woken as *const RefCell<Vec<u32>>).cast_mut().cast();
        unsafe {
            sync.send_message(&mut ram, queue, msg_a, 0, 1, 16, ctx, record_wake)
                .unwrap();
            sync.send_message(&mut ram, queue, msg_b, MESSAGE_FLAG_HIGH_PRIORITY, 1, 16, ctx, record_wake)
                .unwrap();
            sync.receive_message(&mut ram, queue, out, 0, 1, 16, ctx, record_wake)
                .unwrap();
        }
        let mut got = [0u8; 16];
        ram.read(out, &mut got).unwrap();
        assert_eq!(got, [2; 16]);
    }
}
