//! Display-list command storage, copy detection, and replay-arena booking.
//! Every word of a stored list holds its id, so a copy made elsewhere by the
//! game is still found when called.

use std::collections::HashMap;
use std::ffi::c_void;

use crate::memory::{read_be32, refuse};
use nl_guest::{Fault, Memory, NlAccess};

const REPLAY_SCRATCH_BASE: u32 = 0x5000_0000;
const REPLAY_SCRATCH_SIZE: u32 = 0x1000_0000;
const REPLAY_START_CURSOR: u32 = 0x1000;
const COMMAND_TOKEN_SIZE: u32 = 4;
const STACK_ARGUMENT_OFFSET: u32 = 8;
// No GPU packet starts with this word.
const FIRST_LIST_ID: u32 = 0x7D00_0000;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlPayloadKind {
    None,
    Struct,
    IndexedDraw,
    UniformReg,
}

#[derive(Clone, PartialEq, Eq)]
struct RecordedCommand {
    command: u32,
    gpr: [u32; 8],
    fpr: [u64; 8],
    stack: [u32; 5],
    stack_words: u8,
    data: Vec<u8>,
}

struct RecordedList {
    address: u32,
    size: u32,
    replay_address: u32,
    replay_capacity: u32,
    commands: Vec<RecordedCommand>,
    called_in_place: bool,
    copied: bool,
}

fn contents_hash(commands: &[RecordedCommand]) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let mut mix = |value: u64| {
        hash = (hash ^ value).wrapping_mul(0x0000_0100_0000_01B3);
    };
    for command in commands {
        mix(u64::from(command.command));
        for &value in &command.gpr {
            mix(u64::from(value));
        }
        for &byte in &command.data {
            mix(u64::from(byte));
        }
    }
    hash
}

/// Callback invoked for each replayed command. Returning false stops replay
/// with the fault already captured on the caller side.
pub type ReplayDispatch = unsafe extern "C" fn(
    context: *mut c_void,
    command: u32,
    gpr: *const u32,
    fpr: *const u64,
    stack_pointer: u32,
    data_address: u32,
) -> bool;

pub struct DisplayLists {
    lists: HashMap<u32, RecordedList>,
    built_at: HashMap<u32, u32>,
    copied_by_contents: HashMap<u64, Vec<u32>>,
    next_id: u32,
    replay_cursor: u32,
    recording: [Vec<RecordedCommand>; 3],
    recording_stack: [Vec<Vec<RecordedCommand>>; 3],
}

impl Default for DisplayLists {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayLists {
    pub fn new() -> Self {
        Self {
            lists: HashMap::new(),
            built_at: HashMap::new(),
            copied_by_contents: HashMap::new(),
            next_id: FIRST_LIST_ID,
            replay_cursor: REPLAY_START_CURSOR,
            recording: std::array::from_fn(|_| Vec::new()),
            recording_stack: std::array::from_fn(|_| Vec::new()),
        }
    }

    pub fn begin(&mut self, core: usize, nested: bool) {
        let current = &mut self.recording[core];
        if nested {
            let outer = std::mem::take(current);
            self.recording_stack[core].push(outer);
        } else {
            current.clear();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        memory: &mut dyn Memory,
        core: usize,
        command: u32,
        gpr: [u32; 8],
        fpr: [u64; 8],
        stack_base: u32,
        stack_words: u8,
        payload_kind: NlPayloadKind,
        payload_bytes: u32,
    ) -> Result<(), Fault> {
        let mut stack = [0u32; 5];
        for (index, slot) in stack.iter_mut().take(stack_words as usize).enumerate() {
            *slot = read_be32(memory, stack_base.wrapping_add(index as u32 * 4))?;
        }

        let (data_source, data_size) = match payload_kind {
            NlPayloadKind::None => (0, 0),
            NlPayloadKind::IndexedDraw => {
                let index_size = if gpr[2] == 0 || gpr[2] == 4 { 2u32 } else { 4u32 };
                let bytes = gpr[1].checked_mul(index_size).ok_or_else(|| {
                    refuse(
                        memory,
                        "GX2 display list index data is too large",
                        gpr[3],
                        NlAccess::Read,
                    )
                })?;
                (gpr[3], bytes)
            }
            NlPayloadKind::UniformReg => {
                let bytes = gpr[1].checked_mul(4).ok_or_else(|| {
                    refuse(
                        memory,
                        "GX2 display list uniform data is too large",
                        gpr[2],
                        NlAccess::Read,
                    )
                })?;
                (gpr[2], bytes)
            }
            NlPayloadKind::Struct => {
                if payload_bytes != 0 && gpr[0] != 0 {
                    (gpr[0], payload_bytes)
                } else {
                    (0, 0)
                }
            }
        };

        let mut data = Vec::new();
        if data_size != 0 {
            data.resize(data_size as usize, 0);
            memory.read(data_source, &mut data)?;
        }

        self.recording[core].push(RecordedCommand {
            command,
            gpr,
            fpr,
            stack,
            stack_words,
            data,
        });
        Ok(())
    }

    pub fn end(&mut self, core: usize, address: u32, size: u32, pop: bool) -> u32 {
        let commands = std::mem::take(&mut self.recording[core]);
        let id = self.store(address, size, commands);
        if pop {
            if let Some(outer) = self.recording_stack[core].pop() {
                self.recording[core] = outer;
            }
        } else {
            self.recording[core].clear();
        }
        id
    }

    fn find_copied(&self, hash: u64, commands: &[RecordedCommand]) -> Option<u32> {
        let ids = self.copied_by_contents.get(&hash)?;
        ids.iter()
            .copied()
            .find(|id| self.lists.get(id).is_some_and(|list| list.commands == commands))
    }

    fn store(&mut self, address: u32, size: u32, commands: Vec<RecordedCommand>) -> u32 {
        if let Some(&id) = self.built_at.get(&address) {
            let previous = self.lists.get_mut(&id).expect("built_at references a live list");
            if previous.called_in_place && !previous.copied {
                previous.size = size;
                previous.commands = commands;
                previous.called_in_place = false;
                return id;
            }
            // Built but not called here: the game built it to copy it.
            if !previous.copied {
                previous.copied = true;
                let hash = contents_hash(&previous.commands);
                self.copied_by_contents.entry(hash).or_default().push(id);
            }
            let hash = contents_hash(&commands);
            if let Some(same) = self.find_copied(hash, &commands) {
                self.built_at.insert(address, same);
                return same;
            }
        }

        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.lists.insert(
            id,
            RecordedList {
                address,
                size,
                replay_address: 0,
                replay_capacity: 0,
                commands,
                called_in_place: false,
                copied: false,
            },
        );
        self.built_at.insert(address, id);
        id
    }

    fn mark_called(&mut self, id: u32, address: u32) -> Option<u32> {
        let list = self.lists.get_mut(&id)?;
        if address == list.address {
            list.called_in_place = true;
        } else if !list.copied {
            list.copied = true;
            let hash = contents_hash(&list.commands);
            self.copied_by_contents.entry(hash).or_default().push(id);
        }
        Some(id)
    }

    fn reserve_replay_data(&mut self, id: u32, memory: &mut dyn Memory) -> Result<(), Fault> {
        let list = self.lists.get_mut(&id).expect("list id is valid");
        let mut required = 0u64;
        for command in &list.commands {
            if !command.data.is_empty() {
                required = (required + 15) & !15;
                required += command.data.len() as u64;
            }
        }
        if required <= u64::from(list.replay_capacity) {
            return Ok(());
        }
        self.replay_cursor = (self.replay_cursor + 15) & !15;
        if required > u64::from(REPLAY_SCRATCH_SIZE.saturating_sub(self.replay_cursor)) {
            return Err(refuse(
                memory,
                "GX2 display list replay arena exhausted",
                REPLAY_SCRATCH_BASE.wrapping_add(self.replay_cursor),
                NlAccess::Write,
            ));
        }
        list.replay_address = REPLAY_SCRATCH_BASE.wrapping_add(self.replay_cursor);
        list.replay_capacity = required as u32;
        self.replay_cursor += list.replay_capacity;
        Ok(())
    }

    /// Replays one or more lists referenced at `address` covering `size` bytes.
    ///
    /// # Safety
    /// `dispatch` must honour the contract of `ReplayDispatch` for `context`.
    pub unsafe fn call(
        &mut self,
        memory: &mut dyn Memory,
        mut address: u32,
        mut size: u32,
        context: *mut c_void,
        dispatch: ReplayDispatch,
    ) -> Result<(), Fault> {
        while size != 0 {
            let id = read_be32(memory, address)?;
            let Some(id) = self.mark_called(id, address) else {
                return Ok(());
            };
            let list_size = self.lists[&id].size;
            if list_size == 0 {
                return Ok(());
            }
            let part = size.min(list_size);
            self.reserve_replay_data(id, memory)?;
            unsafe { self.replay_list(id, part, memory, context, dispatch)? };
            address = address.wrapping_add(part);
            size -= part;
        }
        Ok(())
    }

    unsafe fn replay_list(
        &self,
        id: u32,
        mut size: u32,
        memory: &mut dyn Memory,
        context: *mut c_void,
        dispatch: ReplayDispatch,
    ) -> Result<(), Fault> {
        let list = &self.lists[&id];
        let mut replay_data_offset = 0u32;

        for recorded in &list.commands {
            if size < list.size {
                if COMMAND_TOKEN_SIZE > size {
                    return Err(refuse(
                        memory,
                        "GX2 display list ends within an HLE command",
                        list.address,
                        NlAccess::Read,
                    ));
                }
                size -= COMMAND_TOKEN_SIZE;
            }
            let mut stack_pointer = 0u32;
            if recorded.stack_words != 0 {
                for (index, &word) in recorded
                    .stack
                    .iter()
                    .take(recorded.stack_words as usize)
                    .enumerate()
                {
                    memory.write(
                        REPLAY_SCRATCH_BASE.wrapping_add(index as u32 * 4),
                        &word.to_be_bytes(),
                    )?;
                }
                stack_pointer = REPLAY_SCRATCH_BASE.wrapping_sub(STACK_ARGUMENT_OFFSET);
            }
            let mut data_address = 0u32;
            if !recorded.data.is_empty() {
                replay_data_offset = (replay_data_offset + 15) & !15;
                data_address = list.replay_address.wrapping_add(replay_data_offset);
                if recorded.data.len() as u64
                    > u64::from(list.replay_capacity.saturating_sub(replay_data_offset))
                {
                    return Err(refuse(
                        memory,
                        "GX2 display list payload is too large",
                        data_address,
                        NlAccess::Write,
                    ));
                }
                memory.write(data_address, &recorded.data)?;
                replay_data_offset += recorded.data.len() as u32;
            }
            let ok = unsafe {
                dispatch(
                    context,
                    recorded.command,
                    recorded.gpr.as_ptr(),
                    recorded.fpr.as_ptr(),
                    stack_pointer,
                    data_address,
                )
            };
            if !ok {
                return Err(Fault);
            }
            if size == 0 {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    fn sample_command(command: u32, payload: &[u8]) -> RecordedCommand {
        RecordedCommand {
            command,
            gpr: [1, 2, 3, 4, 5, 6, 7, 8],
            fpr: [0; 8],
            stack: [0; 5],
            stack_words: 0,
            data: payload.to_vec(),
        }
    }

    #[test]
    fn reuses_id_for_identical_copied_lists_and_overwrites_in_place() {
        let mut store = DisplayLists::new();
        let a = store.store(BASE, 4, vec![sample_command(7, &[1, 2, 3])]);
        assert!(store.mark_called(a, BASE).is_some());
        let a2 = store.store(BASE, 4, vec![sample_command(8, &[4])]);
        assert_eq!(a, a2, "called-in-place list reuses its slot");

        // Never called in place: marked copied, identical rebuild reuses id.
        let b = store.store(BASE, 4, vec![sample_command(9, &[5, 6])]);
        assert_ne!(a, b);
        let c = store.store(BASE, 4, vec![sample_command(8, &[4])]);
        assert_eq!(a, c, "identical copied contents reuse existing id");
    }

    #[test]
    fn record_and_end_round_trip_nested_lists() {
        let mut ram = Ram(vec![0; 0x200]);
        ram.write(BASE, &[0xAA, 0xBB, 0xCC, 0xDD]).unwrap();
        let mut store = DisplayLists::new();
        store.begin(0, false);
        store
            .record(
                &mut ram,
                0,
                1,
                [BASE, 0, 0, 0, 0, 0, 0, 0],
                [0; 8],
                0,
                0,
                NlPayloadKind::Struct,
                4,
            )
            .unwrap();
        store.begin(0, true);
        store
            .record(
                &mut ram,
                0,
                2,
                [0; 8],
                [0; 8],
                0,
                0,
                NlPayloadKind::None,
                0,
            )
            .unwrap();
        let inner = store.end(0, BASE + 0x40, 4, true);
        let outer = store.end(0, BASE + 0x80, 4, false);
        assert_ne!(inner, outer);
        assert_eq!(store.lists[&inner].commands.len(), 1);
        assert_eq!(store.lists[&outer].commands.len(), 1);
        assert_eq!(store.lists[&outer].commands[0].data, [0xAA, 0xBB, 0xCC, 0xDD]);
    }
}
