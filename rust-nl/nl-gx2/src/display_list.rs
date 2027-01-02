//! Display-list command storage, copy detection, and replay-arena booking.
//! Every word of a stored list holds its id, so a copy made elsewhere by the
//! game is still found when called.

use std::collections::HashMap;
use std::rc::Rc;

use crate::commands::gx2_command_struct_size;
use crate::memory::{read_be32, refuse};
use nl_guest::{Fault, Memory, NlAccess};

const REPLAY_SCRATCH_BASE: u32 = 0x5000_0000;
const REPLAY_SCRATCH_SIZE: u32 = 0x0400_0000;
/// The graphics state points into the arena after a call, so lists in use
/// leave one half for the other well before it is written again.
const REPLAY_HALF: u32 = REPLAY_SCRATCH_SIZE / 2;
const REPLAY_MOVING_ROOM: u32 = REPLAY_HALF / 4;
/// Room at the start of a half for a command's stack arguments.
const REPLAY_START_CURSOR: u32 = 0x1000;
const DATA_ALIGNMENT: usize = 16;
const COMMAND_TOKEN_SIZE: u32 = 4;
const STACK_ARGUMENT_OFFSET: u32 = 8;
const NO_EXTRA: u32 = u32::MAX;
const NO_DATA: u8 = u8::MAX;
const ZERO_FPR: [u64; 8] = [0; 8];
// No GPU packet starts with this word.
const FIRST_LIST_ID: u32 = 0x7D00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadKind {
    Struct,
    IndexedDraw,
    UniformReg,
}

/// What a command needs kept besides its registers.
#[derive(Clone, Copy, Debug)]
pub struct CommandShape {
    pub stack_words: u8,
    pub payload: PayloadKind,
    pub struct_bytes: u32,
    pub traced_uniforms: bool,
    pub uses_fpr: bool,
}

impl CommandShape {
    pub fn of(symbol: &str) -> Self {
        let payload = match symbol {
            "GX2DrawIndexedEx" => PayloadKind::IndexedDraw,
            "GX2SetVertexUniformReg" | "GX2SetPixelUniformReg" => PayloadKind::UniformReg,
            _ => PayloadKind::Struct,
        };
        Self {
            stack_words: match symbol {
                "GX2SetDepthStencilControl" => 5,
                "GX2SetPolygonControl" => 1,
                _ => 0,
            },
            payload,
            struct_bytes: gx2_command_struct_size(symbol),
            traced_uniforms: symbol == "GX2SetVertexUniformReg",
            uses_fpr: matches!(
                symbol,
                "GX2SetPolygonOffset"
                    | "GX2SetBlendConstantColor"
                    | "GX2SetViewport"
                    | "GX2SetTVGamma"
                    | "GX2SetDRCGamma"
                    | "GX2SetAlphaTest"
                    | "GX2ClearColor"
                    | "GX2ClearBuffersEx"
                    | "GX2ClearDepthStencilEx"
                    | "GX2InitSamplerLOD"
                    | "GX2SetClearDepthStencil"
            ),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct RecordedCommand {
    command: u32,
    gpr: [u32; 8],
    data_offset: u32,
    /// Index into `Contents::extra_fpr`, or `NO_EXTRA`.
    fpr_index: u32,
    /// Index into `Contents::extra_stack`, or `NO_EXTRA`.
    stack_index: u32,
    stack_words: u8,
    /// Argument register pointing at the data when replayed, or `NO_DATA`.
    data_register: u8,
}

/// Commands and the data they point at, laid out as in the replay arena.
#[derive(Default, PartialEq, Eq)]
struct Contents {
    commands: Vec<RecordedCommand>,
    data: Vec<u8>,
    extra_fpr: Vec<[u64; 8]>,
    extra_stack: Vec<[u32; 5]>,
}

impl Clone for Contents {
    fn clone(&self) -> Self {
        Self {
            commands: self.commands.clone(),
            data: self.data.clone(),
            extra_fpr: self.extra_fpr.clone(),
            extra_stack: self.extra_stack.clone(),
        }
    }

    /// Keeps the room it has.
    fn clone_from(&mut self, from: &Self) {
        self.commands.clone_from(&from.commands);
        self.data.clone_from(&from.data);
        self.extra_fpr.clone_from(&from.extra_fpr);
        self.extra_stack.clone_from(&from.extra_stack);
    }
}

impl Contents {
    fn clear(&mut self) {
        self.commands.clear();
        self.data.clear();
        self.extra_fpr.clear();
        self.extra_stack.clear();
    }

    fn shrink(&mut self) {
        self.commands.shrink_to_fit();
        self.data.shrink_to_fit();
        self.extra_fpr.shrink_to_fit();
        self.extra_stack.shrink_to_fit();
    }

    fn replace_from(&mut self, from: &Self) {
        self.clone_from(from);
        if self.commands.capacity() > self.commands.len().max(16) * 4 {
            self.commands.shrink_to(self.commands.len().max(16));
        }
        if self.data.capacity() > self.data.len().max(64) * 4 {
            self.data.shrink_to(self.data.len().max(64));
        }
        if self.extra_fpr.capacity() > self.extra_fpr.len().max(4) * 4 {
            self.extra_fpr.shrink_to(self.extra_fpr.len().max(4));
        }
        if self.extra_stack.capacity() > self.extra_stack.len().max(4) * 4 {
            self.extra_stack.shrink_to(self.extra_stack.len().max(4));
        }
    }
}

/// Where the list with this id is kept.
fn list_index(id: u32) -> usize {
    id.wrapping_sub(FIRST_LIST_ID) as usize
}

struct RecordedList {
    address: u32,
    size: u32,
    replay_address: u32,
    replay_capacity: u32,
    contents: Rc<Contents>,
    called_in_place: bool,
    copied: bool,
    /// True once payload bytes have been written to `replay_address`.
    data_written: bool,
}

fn contents_hash(contents: &Contents) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let mut mix = |value: u64| {
        hash = (hash ^ value).wrapping_mul(0x0000_0100_0000_01B3);
    };
    for command in &contents.commands {
        mix(u64::from(command.command));
        for &value in &command.gpr {
            mix(u64::from(value));
        }
    }
    let (words, _) = contents.data.as_chunks::<8>();
    for &word in words {
        mix(u64::from_le_bytes(word));
    }
    hash
}

/// The registers a command is replayed with. `stack_pointer` is zero unless the
/// command takes arguments from the stack.
pub struct Replayed<'a> {
    pub command: u32,
    pub gpr: &'a [u32; 8],
    pub fpr: &'a [u64; 8],
    pub stack_pointer: u32,
}

/// One stored list and how much of it a call covers.
pub struct Part {
    pub len: u32,
    id: u32,
    address: u32,
    list_size: u32,
    replay_address: u32,
    skip_data_write: bool,
    contents: Rc<Contents>,
}

pub struct DisplayLists {
    /// The list with the first id is the first one. None is ever taken out.
    lists: Vec<RecordedList>,
    built_at: HashMap<u32, u32>,
    copied_by_contents: HashMap<u64, Vec<u32>>,
    /// The start of the half that is being filled, and the end of what is.
    replay_half: u32,
    replay_cursor: u32,
    recording: [Contents; 3],
    recording_stack: [Vec<Contents>; 3],
}

impl Default for DisplayLists {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayLists {
    pub fn new() -> Self {
        Self {
            lists: Vec::new(),
            built_at: HashMap::new(),
            copied_by_contents: HashMap::new(),
            replay_half: REPLAY_SCRATCH_BASE,
            replay_cursor: REPLAY_SCRATCH_BASE + REPLAY_START_CURSOR,
            recording: Default::default(),
            recording_stack: Default::default(),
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
        shape: CommandShape,
        gpr: [u32; 8],
        fpr: [u64; 8],
        stack_base: u32,
    ) -> Result<(), Fault> {
        let mut stack = [0u32; 5];
        let words = stack.iter_mut().take(usize::from(shape.stack_words));
        for (index, slot) in words.enumerate() {
            *slot = read_be32(memory, stack_base.wrapping_add(index as u32 * 4))?;
        }

        let (data_register, data_size) = match shape.payload {
            PayloadKind::IndexedDraw => {
                let index_size = if gpr[2] == 0 || gpr[2] == 4 {
                    2u32
                } else {
                    4u32
                };
                let bytes = gpr[1].checked_mul(index_size).ok_or_else(|| {
                    refuse(
                        memory,
                        "GX2 display list index data is too large",
                        gpr[3],
                        NlAccess::Read,
                    )
                })?;
                (3, bytes)
            }
            PayloadKind::UniformReg => {
                let bytes = gpr[1].checked_mul(4).ok_or_else(|| {
                    refuse(
                        memory,
                        "GX2 display list uniform data is too large",
                        gpr[2],
                        NlAccess::Read,
                    )
                })?;
                (2, bytes)
            }
            PayloadKind::Struct if gpr[0] != 0 => (0, shape.struct_bytes),
            PayloadKind::Struct => (0, 0),
        };

        let Contents {
            commands,
            data,
            extra_fpr,
            extra_stack,
        } = &mut self.recording[core];
        let start = data.len();
        if data_size != 0 {
            memory.check(gpr[data_register], data_size, NlAccess::Read)?;
            let end = start + data_size as usize;
            data.resize(end.next_multiple_of(DATA_ALIGNMENT), 0);
            memory.read(gpr[data_register], &mut data[start..end])?;
        }

        let fpr_index = if shape.uses_fpr && fpr != ZERO_FPR {
            let index = extra_fpr.len() as u32;
            extra_fpr.push(fpr);
            index
        } else {
            NO_EXTRA
        };
        let stack_index = if shape.stack_words != 0 {
            let index = extra_stack.len() as u32;
            extra_stack.push(stack);
            index
        } else {
            NO_EXTRA
        };
        commands.push(RecordedCommand {
            command,
            gpr,
            data_offset: start as u32,
            fpr_index,
            stack_index,
            stack_words: shape.stack_words,
            data_register: if data_size != 0 {
                data_register as u8
            } else {
                NO_DATA
            },
        });
        Ok(())
    }

    pub fn end(&mut self, core: usize, address: u32, size: u32, pop: bool) -> u32 {
        // The list takes a copy of its own size; the buffer stays for the next.
        let mut contents = std::mem::take(&mut self.recording[core]);
        let id = self.store(address, size, &contents);
        self.recording[core] = if pop {
            self.recording_stack[core].pop().unwrap_or_default()
        } else {
            contents.clear();
            contents
        };
        id
    }

    fn find_copied(&self, hash: u64, contents: &Contents) -> Option<u32> {
        let ids = self.copied_by_contents.get(&hash)?;
        ids.iter().copied().find(|id| {
            self.lists
                .get(list_index(*id))
                .is_some_and(|list| *list.contents == *contents)
        })
    }

    fn store(&mut self, address: u32, size: u32, contents: &Contents) -> u32 {
        if let Some(&id) = self.built_at.get(&address) {
            let previous = &mut self.lists[list_index(id)];
            // Empty lists write no tokens to guest memory, so no copy can reference them.
            if (previous.called_in_place || previous.size == 0) && !previous.copied {
                previous.size = size;
                match Rc::get_mut(&mut previous.contents) {
                    Some(kept) if size == 0 => {
                        kept.clear();
                        kept.shrink();
                    }
                    Some(kept) => kept.replace_from(contents),
                    None => previous.contents = Rc::new(contents.clone()),
                }
                previous.called_in_place = false;
                previous.data_written = false;
                return id;
            }
            if size == 0 {
                return 0;
            }
            // Built but not called here: the game built it to copy it.
            if !previous.copied {
                if let Some(kept) = Rc::get_mut(&mut previous.contents) {
                    kept.shrink();
                }
                previous.copied = true;
                let hash = contents_hash(&previous.contents);
                self.copied_by_contents.entry(hash).or_default().push(id);
            }
            let hash = contents_hash(contents);
            if let Some(same) = self.find_copied(hash, contents) {
                self.built_at.insert(address, same);
                return same;
            }
        } else if size == 0 {
            return 0;
        }

        let id = FIRST_LIST_ID + self.lists.len() as u32;
        self.lists.push(RecordedList {
            address,
            size,
            replay_address: 0,
            replay_capacity: 0,
            contents: Rc::new(contents.clone()),
            called_in_place: false,
            copied: false,
            data_written: false,
        });
        self.built_at.insert(address, id);
        id
    }

    fn mark_called(&mut self, id: u32, address: u32) -> Option<u32> {
        let list = self.lists.get_mut(list_index(id))?;
        if address == list.address {
            list.called_in_place = true;
        } else if !list.copied {
            if let Some(kept) = Rc::get_mut(&mut list.contents) {
                kept.shrink();
            }
            list.copied = true;
            let hash = contents_hash(&list.contents);
            self.copied_by_contents.entry(hash).or_default().push(id);
        }
        Some(id)
    }

    fn reserve_replay_data(&mut self, id: u32, memory: &mut dyn Memory) -> Result<(), Fault> {
        let list = &self.lists[list_index(id)];
        let required = list.contents.data.len() as u64;
        let end = self.replay_half + REPLAY_HALF;
        let moves = end - self.replay_cursor < REPLAY_MOVING_ROOM
            && !(self.replay_half..end).contains(&list.replay_address);
        if required == 0 || (required <= u64::from(list.replay_capacity) && !moves) {
            return Ok(());
        }
        if required > u64::from(REPLAY_HALF - REPLAY_START_CURSOR) {
            return Err(refuse(
                memory,
                "GX2 display list data is too large",
                list.address,
                NlAccess::Write,
            ));
        }
        let mut start = (self.replay_cursor + 15) & !15;
        if u64::from(start) + required > u64::from(end) {
            self.start_other_half();
            start = self.replay_cursor;
        }
        self.replay_cursor = start + required as u32;
        let list = &mut self.lists[list_index(id)];
        list.replay_address = start;
        list.replay_capacity = required as u32;
        list.data_written = false;
        Ok(())
    }

    fn start_other_half(&mut self) {
        self.replay_half = if self.replay_half == REPLAY_SCRATCH_BASE {
            REPLAY_SCRATCH_BASE + REPLAY_HALF
        } else {
            REPLAY_SCRATCH_BASE
        };
        self.replay_cursor = self.replay_half + REPLAY_START_CURSOR;
        let half = self.replay_half..self.replay_half + REPLAY_HALF;
        for list in &mut self.lists {
            if half.contains(&list.replay_address) {
                list.replay_capacity = 0;
            }
        }
    }

    /// Looks up the list copied to `address` and books room for its data.
    /// Returns nothing if there is no more to replay.
    pub fn prepare(
        &mut self,
        memory: &mut dyn Memory,
        address: u32,
        size: u32,
    ) -> Result<Option<Part>, Fault> {
        let id = read_be32(memory, address)?;
        let Some(id) = self.mark_called(id, address) else {
            return Ok(None);
        };
        if self.lists[list_index(id)].size == 0 {
            return Ok(None);
        }
        self.reserve_replay_data(id, memory)?;
        let list = &self.lists[list_index(id)];
        Ok(Some(Part {
            len: size.min(list.size),
            id,
            address: list.address,
            list_size: list.size,
            replay_address: list.replay_address,
            skip_data_write: list.data_written && size >= list.size,
            contents: Rc::clone(&list.contents),
        }))
    }

    pub fn mark_data_written(&mut self, id: u32) {
        if let Some(list) = self.lists.get_mut(list_index(id)) {
            list.data_written = true;
        }
    }
}

impl Part {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn finished_full_data(&self) -> bool {
        !self.skip_data_write && self.len == self.list_size
    }

    /// Writes the data back and hands each command to `run`, which returns false
    /// to stop.
    pub fn replay(
        &self,
        memory: &mut dyn Memory,
        run: &mut dyn FnMut(Replayed) -> bool,
    ) -> Result<(), Fault> {
        let mut size = self.len;
        let Contents {
            commands,
            data,
            extra_fpr,
            extra_stack,
        } = &*self.contents;
        if !self.skip_data_write && !data.is_empty() {
            memory.write(self.replay_address, data)?;
        }
        for recorded in commands {
            if size < self.list_size {
                if COMMAND_TOKEN_SIZE > size {
                    return Err(refuse(
                        memory,
                        "GX2 display list ends within an HLE command",
                        self.address,
                        NlAccess::Read,
                    ));
                }
                size -= COMMAND_TOKEN_SIZE;
            }
            let mut stack_pointer = 0u32;
            if recorded.stack_words != 0 {
                let words = extra_stack[recorded.stack_index as usize]
                    .iter()
                    .take(recorded.stack_words.into());
                for (index, &word) in words.enumerate() {
                    memory.write(
                        REPLAY_SCRATCH_BASE.wrapping_add(index as u32 * 4),
                        &word.to_be_bytes(),
                    )?;
                }
                stack_pointer = REPLAY_SCRATCH_BASE.wrapping_sub(STACK_ARGUMENT_OFFSET);
            }
            let mut gpr = recorded.gpr;
            if recorded.data_register != NO_DATA {
                gpr[usize::from(recorded.data_register)] =
                    self.replay_address + recorded.data_offset;
            }
            let fpr = if recorded.fpr_index != NO_EXTRA {
                &extra_fpr[recorded.fpr_index as usize]
            } else {
                &ZERO_FPR
            };
            let command = Replayed {
                command: recorded.command,
                gpr: &gpr,
                fpr,
                stack_pointer,
            };
            if !run(command) {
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

    fn sample(command: u32, payload: &[u8]) -> Contents {
        let recorded = RecordedCommand {
            command,
            gpr: [1, 2, 3, 4, 5, 6, 7, 8],
            data_offset: 0,
            fpr_index: NO_EXTRA,
            stack_index: NO_EXTRA,
            stack_words: 0,
            data_register: 0,
        };
        let mut data = payload.to_vec();
        data.resize(data.len().next_multiple_of(DATA_ALIGNMENT), 0);
        Contents {
            commands: vec![recorded],
            data,
            extra_fpr: Vec::new(),
            extra_stack: Vec::new(),
        }
    }

    #[test]
    fn reuses_id_for_identical_copied_lists_and_overwrites_in_place() {
        let mut store = DisplayLists::new();
        let a = store.store(BASE, 4, &sample(7, &[1, 2, 3]));
        assert!(store.mark_called(a, BASE).is_some());
        let a2 = store.store(BASE, 4, &sample(8, &[4]));
        assert_eq!(a, a2, "called-in-place list reuses its slot");

        // Never called in place: marked copied, identical rebuild reuses id.
        let b = store.store(BASE, 4, &sample(9, &[5, 6]));
        assert_ne!(a, b);
        let c = store.store(BASE, 4, &sample(8, &[4]));
        assert_eq!(a, c, "identical copied contents reuse existing id");
    }

    #[test]
    fn each_command_finds_its_own_data_when_replayed() {
        let mut ram = Ram(vec![0; 0x200]);
        ram.write(BASE, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let mut store = DisplayLists::new();
        let shape = CommandShape::of("GX2SetVertexUniformReg");
        store.begin(0, false);
        for (count, source) in [(1, BASE), (2, BASE)] {
            let gpr = [0, count, source, 0, 0, 0, 0, 0];
            store.record(&mut ram, 0, 1, shape, gpr, [0; 8], 0).unwrap();
        }
        let id = store.end(0, BASE + 0x40, 8, false);
        let part = Part {
            len: 8,
            id,
            address: BASE + 0x40,
            list_size: 8,
            replay_address: BASE + 0x100,
            skip_data_write: false,
            contents: Rc::clone(&store.lists[list_index(id)].contents),
        };
        let mut sources = Vec::new();
        part.replay(&mut ram, &mut |command| {
            sources.push(command.gpr[2]);
            true
        })
        .unwrap();
        assert_eq!(sources, [BASE + 0x100, BASE + 0x110]);
        let mut second = [0; 8];
        ram.read(BASE + 0x110, &mut second).unwrap();
        assert_eq!(second, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_small_list_recorded_after_a_large_one_takes_little_room() {
        let mut ram = Ram(vec![0; 0x4000]);
        let mut store = DisplayLists::new();
        let shape = CommandShape::of("GX2SetVertexUniformReg");
        for (place, count) in [(0x3000, 1024), (0x3100, 1), (0x3000, 1), (0x3200, 1)] {
            store.begin(0, false);
            let gpr = [0, count, BASE, 0, 0, 0, 0, 0];
            store.record(&mut ram, 0, 1, shape, gpr, [0; 8], 0).unwrap();
            let id = store.end(0, BASE + place, 4, false);
            if count == 1 {
                assert!(store.lists[list_index(id)].contents.data.capacity() < 64);
            }
        }
    }

    #[test]
    fn new_lists_never_run_out_of_room_or_overwrite_one_in_use() {
        let mut ram = Ram(Vec::new());
        let mut store = DisplayLists::new();
        let in_use = store.store(BASE, 4, &sample(1, &[1; 64]));
        for index in 1..200 {
            store.reserve_replay_data(in_use, &mut ram).unwrap();
            let kept = store.lists[list_index(in_use)].replay_address;
            let id = store.store(BASE + 4 * index, 4, &sample(2, &[2; 0x40_0000]));
            store.reserve_replay_data(id, &mut ram).unwrap();
            let new = &store.lists[list_index(id)];
            let taken = new.replay_address..new.replay_address + new.replay_capacity;
            assert!(!taken.contains(&kept), "{kept:#x} in {taken:#x?}");
        }
    }

    #[test]
    fn record_and_end_round_trip_nested_lists() {
        let mut ram = Ram(vec![0; 0x200]);
        ram.write(BASE, &[0xAA, 0xBB, 0xCC, 0xDD]).unwrap();
        let mut store = DisplayLists::new();
        let shape = |struct_bytes| CommandShape {
            struct_bytes,
            ..CommandShape::of("GX2SetPixelShader")
        };
        let gpr = [BASE, 0, 0, 0, 0, 0, 0, 0];
        store.begin(0, false);
        store
            .record(&mut ram, 0, 1, shape(4), gpr, [0; 8], 0)
            .unwrap();
        store.begin(0, true);
        store
            .record(&mut ram, 0, 2, shape(0), [0; 8], [0; 8], 0)
            .unwrap();
        let inner = store.end(0, BASE + 0x40, 4, true);
        let outer = store.end(0, BASE + 0x80, 4, false);
        assert_ne!(inner, outer);
        assert_eq!(store.lists[list_index(inner)].contents.commands.len(), 1);
        assert_eq!(store.lists[list_index(outer)].contents.commands.len(), 1);
        assert_eq!(
            store.lists[list_index(outer)].contents.data[..4],
            [0xAA, 0xBB, 0xCC, 0xDD]
        );
    }

    #[test]
    fn empty_lists_do_not_pile_up_or_keep_capacity() {
        let mut store = DisplayLists::new();
        assert_eq!(store.store(BASE, 0, &Contents::default()), 0);
        assert!(store.lists.is_empty());

        let big = Contents {
            commands: vec![sample(1, &[0]).commands[0].clone(); 200],
            data: vec![7; 4096],
            extra_fpr: Vec::new(),
            extra_stack: Vec::new(),
        };
        assert!(size_of::<RecordedCommand>() <= 56);
        let id = store.store(BASE, 800, &big);
        assert!(store.mark_called(id, BASE).is_some());

        // Overwrite with empty, then non-empty: reuses the same slot without
        // recording an empty copied entry.
        assert_eq!(store.store(BASE, 0, &Contents::default()), id);
        assert_eq!(store.lists[list_index(id)].contents.commands.capacity(), 0);
        assert_eq!(store.lists[list_index(id)].contents.data.capacity(), 0);
        assert_eq!(store.store(BASE, 4, &sample(2, &[1; 16])), id);
        assert_eq!(store.lists.len(), 1);
        assert!(store.copied_by_contents.is_empty());

        // Calling from another address shrinks excess capacity from an earlier peak.
        let id2 = store.store(BASE + 0x100, 800, &big);
        assert!(store.mark_called(id2, BASE + 0x100).is_some());
        assert_eq!(store.store(BASE + 0x100, 4, &sample(3, &[2; 16])), id2);
        assert!(store.lists[list_index(id2)].contents.commands.capacity() <= 16);
        assert!(store.lists[list_index(id2)].contents.data.capacity() <= 64);
        assert!(store.mark_called(id2, BASE + 0x200).is_some());
        assert_eq!(store.lists[list_index(id2)].contents.commands.capacity(), 1);
        assert_eq!(store.lists[list_index(id2)].contents.data.capacity(), 16);
    }
}
