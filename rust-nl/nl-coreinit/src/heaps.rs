//! Frame and expanded heaps matching the console's memory-block headers.

use std::collections::BTreeMap;

use nl_guest::{Fault, Memory, NlAccess};

const MEM1_HEAP: u32 = 0xF400_0000;
pub(crate) const MEM2_HEAP: u32 = 0x1052_0000;
const FG_HEAP: u32 = 0xE000_0000;
const MEM1_START: u32 = 0xF400_004C;
const MEM1_END: u32 = 0xF600_0000;
const MEM2_START: u32 = 0x1052_0054;
const MEM2_END: u32 = 0x4DFA_0000;
const FG_START: u32 = 0xE000_004C;
const FG_END: u32 = 0xE280_0000;

const HEAP_TAG_OFFSET: u32 = 0x00;
const HEAP_DATA_START_OFFSET: u32 = 0x18;
const HEAP_DATA_END_OFFSET: u32 = 0x1C;
const HEAP_FLAGS_OFFSET: u32 = 0x30;
const FRAME_HEAP_HEAD_OFFSET: u32 = 0x40;
const FRAME_HEAP_TAIL_OFFSET: u32 = 0x44;
const FRAME_HEAP_SIZE: u32 = 0x4C;
const EXPANDED_HEAP_SIZE: u32 = 0x54;
const EXPANDED_HEAP_FREE_LIST_OFFSET: u32 = 0x40;
const EXPANDED_HEAP_USED_LIST_OFFSET: u32 = 0x48;
const EXPANDED_BLOCK_SIZE: u32 = 0x14;
const EXPANDED_BLOCK_ATTRIBS_OFFSET: u32 = 0x00;
const EXPANDED_BLOCK_DATA_SIZE_OFFSET: u32 = 0x04;
const EXPANDED_BLOCK_PREV_OFFSET: u32 = 0x08;
const EXPANDED_BLOCK_NEXT_OFFSET: u32 = 0x0C;
const EXPANDED_BLOCK_TAG_OFFSET: u32 = 0x10;
const EXPANDED_FREE_TAG: u16 = 0x4654;
const EXPANDED_USED_TAG: u16 = 0x5544;
const FRAME_HEAP_TAG: u32 = 0x4652_4D48;
const EXPANDED_HEAP_TAG: u32 = 0x4558_5048;

struct FrameHeap {
    handle: u32,
    start: u32,
    end: u32,
    head: u32,
    tail: u32,
    flags: u32,
}

#[derive(Clone, Copy)]
struct FreeBlock {
    address: u32,
    size: u32,
}

struct ExpandedAllocation {
    raw_address: u32,
    raw_size: u32,
    size: u32,
    from_end: bool,
}

struct ExpandedHeap {
    handle: u32,
    start: u32,
    end: u32,
    free: Vec<FreeBlock>,
    allocated: BTreeMap<u32, ExpandedAllocation>,
    flags: u32,
    mirror_blocks: bool,
}

fn read_u32(memory: &dyn Memory, base: u32, offset: u32) -> Result<u32, Fault> {
    let mut bytes = [0u8; 4];
    memory.read(base.wrapping_add(offset), &mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn write_u16(memory: &mut dyn Memory, base: u32, offset: u32, value: u16) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn write_u32(memory: &mut dyn Memory, base: u32, offset: u32, value: u32) -> Result<(), Fault> {
    memory.write(base.wrapping_add(offset), &value.to_be_bytes())
}

fn alignment_magnitude(
    memory: &mut dyn Memory,
    alignment: i32,
    address: u32,
) -> Result<u32, Fault> {
    if alignment == 0 || alignment == i32::MIN {
        return Err(memory.refuse("invalid heap alignment", address, NlAccess::Read));
    }
    let magnitude = alignment.unsigned_abs();
    if !magnitude.is_power_of_two() {
        return Err(memory.refuse("invalid heap alignment", address, NlAccess::Read));
    }
    Ok(magnitude)
}

fn align_up(
    memory: &mut dyn Memory,
    value: u32,
    alignment: u32,
    address: u32,
) -> Result<u32, Fault> {
    let mask = alignment - 1;
    if value > u32::MAX - mask {
        return Err(memory.refuse("heap alignment overflow", address, NlAccess::Read));
    }
    Ok((value + mask) & !mask)
}

const fn align_down(value: u32, alignment: u32) -> u32 {
    value & !(alignment - 1)
}

fn mirror_frame(memory: &mut dyn Memory, heap: &FrameHeap) -> Result<(), Fault> {
    write_u32(memory, heap.handle, FRAME_HEAP_HEAD_OFFSET, heap.head)?;
    write_u32(memory, heap.handle, FRAME_HEAP_TAIL_OFFSET, heap.tail)
}

fn mirror_expanded(memory: &mut dyn Memory, heap: &ExpandedHeap) -> Result<(), Fault> {
    if !heap.mirror_blocks {
        return Ok(());
    }
    let free_head = heap.free.first().map_or(0, |b| b.address);
    let free_tail = heap.free.last().map_or(0, |b| b.address);
    write_u32(
        memory,
        heap.handle,
        EXPANDED_HEAP_FREE_LIST_OFFSET,
        free_head,
    )?;
    write_u32(
        memory,
        heap.handle,
        EXPANDED_HEAP_FREE_LIST_OFFSET + 4,
        free_tail,
    )?;

    for (index, block) in heap.free.iter().enumerate() {
        let prev = if index == 0 {
            0
        } else {
            heap.free[index - 1].address
        };
        let next = heap.free.get(index + 1).map_or(0, |b| b.address);
        write_u32(memory, block.address, EXPANDED_BLOCK_ATTRIBS_OFFSET, 0)?;
        write_u32(
            memory,
            block.address,
            EXPANDED_BLOCK_DATA_SIZE_OFFSET,
            block.size - EXPANDED_BLOCK_SIZE,
        )?;
        write_u32(memory, block.address, EXPANDED_BLOCK_PREV_OFFSET, prev)?;
        write_u32(memory, block.address, EXPANDED_BLOCK_NEXT_OFFSET, next)?;
        write_u16(
            memory,
            block.address,
            EXPANDED_BLOCK_TAG_OFFSET,
            EXPANDED_FREE_TAG,
        )?;
    }

    let used_head = heap
        .allocated
        .first_key_value()
        .map_or(0, |(&addr, _)| addr - EXPANDED_BLOCK_SIZE);
    let used_tail = heap
        .allocated
        .last_key_value()
        .map_or(0, |(&addr, _)| addr - EXPANDED_BLOCK_SIZE);
    write_u32(
        memory,
        heap.handle,
        EXPANDED_HEAP_USED_LIST_OFFSET,
        used_head,
    )?;
    write_u32(
        memory,
        heap.handle,
        EXPANDED_HEAP_USED_LIST_OFFSET + 4,
        used_tail,
    )?;

    let mut previous = 0u32;
    let mut iter = heap.allocated.iter().peekable();
    while let Some((&address, allocation)) = iter.next() {
        let block = address - EXPANDED_BLOCK_SIZE;
        let next = iter
            .peek()
            .map_or(0, |&(&next_addr, _)| next_addr - EXPANDED_BLOCK_SIZE);
        let attribs = if allocation.from_end { 1u32 << 31 } else { 0 };
        write_u32(memory, block, EXPANDED_BLOCK_ATTRIBS_OFFSET, attribs)?;
        write_u32(
            memory,
            block,
            EXPANDED_BLOCK_DATA_SIZE_OFFSET,
            allocation.size,
        )?;
        write_u32(memory, block, EXPANDED_BLOCK_PREV_OFFSET, previous)?;
        write_u32(memory, block, EXPANDED_BLOCK_NEXT_OFFSET, next)?;
        write_u16(memory, block, EXPANDED_BLOCK_TAG_OFFSET, EXPANDED_USED_TAG)?;
        previous = block;
    }
    Ok(())
}

pub fn base_heap(memory: &mut dyn Memory, kind: u32) -> Result<u32, Fault> {
    match kind {
        0 => Ok(MEM1_HEAP),
        1 => Ok(MEM2_HEAP),
        8 => Ok(FG_HEAP),
        _ => Err(memory.refuse("invalid base heap", kind, NlAccess::Read)),
    }
}

pub struct Heaps {
    frame_heaps: BTreeMap<u32, FrameHeap>,
    expanded_heaps: BTreeMap<u32, ExpandedHeap>,
}

impl Default for Heaps {
    fn default() -> Self {
        Self::new()
    }
}

impl Heaps {
    pub fn new() -> Self {
        let mut frame_heaps = BTreeMap::new();
        for (handle, start, end) in [
            (MEM1_HEAP, MEM1_START, MEM1_END),
            (FG_HEAP, FG_START, FG_END),
        ] {
            frame_heaps.insert(
                handle,
                FrameHeap {
                    handle,
                    start,
                    end,
                    head: start,
                    tail: end,
                    flags: 0,
                },
            );
        }
        let mut expanded_heaps = BTreeMap::new();
        expanded_heaps.insert(
            MEM2_HEAP,
            ExpandedHeap {
                handle: MEM2_HEAP,
                start: MEM2_START,
                end: MEM2_END,
                free: vec![FreeBlock {
                    address: MEM2_START,
                    size: MEM2_END - MEM2_START,
                }],
                allocated: BTreeMap::new(),
                flags: 0,
                mirror_blocks: false,
            },
        );
        Self {
            frame_heaps,
            expanded_heaps,
        }
    }

    pub fn write_base_headers(&self, memory: &mut dyn Memory) -> Result<(), Fault> {
        for heap in self.frame_heaps.values() {
            write_u32(memory, heap.handle, HEAP_TAG_OFFSET, FRAME_HEAP_TAG)?;
            write_u32(memory, heap.handle, HEAP_DATA_START_OFFSET, heap.start)?;
            write_u32(memory, heap.handle, HEAP_DATA_END_OFFSET, heap.end)?;
            write_u32(memory, heap.handle, HEAP_FLAGS_OFFSET, heap.flags)?;
            mirror_frame(memory, heap)?;
        }
        for heap in self.expanded_heaps.values() {
            write_u32(memory, heap.handle, HEAP_TAG_OFFSET, EXPANDED_HEAP_TAG)?;
            write_u32(memory, heap.handle, HEAP_DATA_START_OFFSET, heap.start)?;
            write_u32(memory, heap.handle, HEAP_DATA_END_OFFSET, heap.end)?;
            write_u32(memory, heap.handle, HEAP_FLAGS_OFFSET, heap.flags)?;
        }
        Ok(())
    }

    fn check_frame(&self, memory: &mut dyn Memory, handle: u32) -> Result<(), Fault> {
        if !self.frame_heaps.contains_key(&handle)
            || read_u32(memory, handle, HEAP_TAG_OFFSET)? != FRAME_HEAP_TAG
        {
            return Err(memory.refuse("invalid frame heap", handle, NlAccess::Read));
        }
        Ok(())
    }

    fn check_expanded(&self, memory: &mut dyn Memory, handle: u32) -> Result<(), Fault> {
        if !self.expanded_heaps.contains_key(&handle)
            || read_u32(memory, handle, HEAP_TAG_OFFSET)? != EXPANDED_HEAP_TAG
        {
            return Err(memory.refuse("invalid expanded heap", handle, NlAccess::Read));
        }
        Ok(())
    }

    pub fn create_frame_heap(
        &mut self,
        memory: &mut dyn Memory,
        base: u32,
        size: u32,
        flags: u32,
    ) -> Result<u32, Fault> {
        const ALIGN: u32 = 4;
        if base == 0 || base > u32::MAX - (ALIGN - 1) || size > u32::MAX - base {
            return Ok(0);
        }
        let handle = (base + ALIGN - 1) & !(ALIGN - 1);
        let end = (base + size) & !(ALIGN - 1);
        if end <= handle || end - handle < FRAME_HEAP_SIZE || self.frame_heaps.contains_key(&handle)
        {
            return Ok(0);
        }
        memory.check(handle, end - handle, NlAccess::Write)?;

        let heap = FrameHeap {
            handle,
            start: handle + FRAME_HEAP_SIZE,
            end,
            head: handle + FRAME_HEAP_SIZE,
            tail: end,
            flags,
        };
        for offset in (0..FRAME_HEAP_SIZE).step_by(4) {
            write_u32(memory, handle, offset, 0)?;
        }
        write_u32(memory, handle, HEAP_TAG_OFFSET, FRAME_HEAP_TAG)?;
        write_u32(memory, handle, HEAP_DATA_START_OFFSET, heap.start)?;
        write_u32(memory, handle, HEAP_DATA_END_OFFSET, heap.end)?;
        write_u32(memory, handle, HEAP_FLAGS_OFFSET, heap.flags)?;
        mirror_frame(memory, &heap)?;
        self.frame_heaps.insert(handle, heap);
        Ok(handle)
    }

    pub fn destroy_frame_heap(
        &mut self,
        memory: &mut dyn Memory,
        handle: u32,
    ) -> Result<u32, Fault> {
        self.check_frame(memory, handle)?;
        write_u32(memory, handle, HEAP_TAG_OFFSET, 0)?;
        self.frame_heaps.remove(&handle);
        Ok(handle)
    }

    pub fn allocate_frame(
        &mut self,
        memory: &mut dyn Memory,
        handle: u32,
        size: u32,
        alignment: i32,
    ) -> Result<u32, Fault> {
        self.check_frame(memory, handle)?;
        let magnitude = alignment_magnitude(memory, alignment, handle)?;
        if size == 0 {
            return Ok(0);
        }
        let (head, tail) = {
            let heap = &self.frame_heaps[&handle];
            (heap.head, heap.tail)
        };
        let result = if alignment > 0 {
            let result = align_up(memory, head, magnitude, handle)?;
            if result > tail || size > tail - result {
                return Ok(0);
            }
            let heap = self
                .frame_heaps
                .get_mut(&handle)
                .expect("frame heap exists");
            heap.head = result + size;
            result
        } else {
            if size > tail - head {
                return Ok(0);
            }
            let result = align_down(tail - size, magnitude);
            if result < head {
                return Ok(0);
            }
            let heap = self
                .frame_heaps
                .get_mut(&handle)
                .expect("frame heap exists");
            heap.tail = result;
            result
        };
        mirror_frame(memory, &self.frame_heaps[&handle])?;
        Ok(result)
    }

    pub fn frame_allocatable(
        &self,
        memory: &mut dyn Memory,
        handle: u32,
        alignment: i32,
    ) -> Result<u32, Fault> {
        self.check_frame(memory, handle)?;
        let magnitude = alignment_magnitude(memory, alignment, handle)?;
        let heap = &self.frame_heaps[&handle];
        let begin = align_up(memory, heap.head, magnitude, handle)?;
        Ok(heap.tail.saturating_sub(begin))
    }

    pub fn create_expanded_heap(
        &mut self,
        memory: &mut dyn Memory,
        base: u32,
        size: u32,
        flags: u32,
    ) -> Result<u32, Fault> {
        const ALIGN: u32 = 4;
        if base == 0 || base > u32::MAX - (ALIGN - 1) || size > u32::MAX - base {
            return Ok(0);
        }
        let handle = (base + ALIGN - 1) & !(ALIGN - 1);
        let end = (base + size) & !(ALIGN - 1);
        if end <= handle
            || end - handle < EXPANDED_HEAP_SIZE + EXPANDED_BLOCK_SIZE + 4
            || self.expanded_heaps.contains_key(&handle)
        {
            return Ok(0);
        }
        memory.check(handle, end - handle, NlAccess::Write)?;

        let start = handle + EXPANDED_HEAP_SIZE;
        let heap = ExpandedHeap {
            handle,
            start,
            end,
            free: vec![FreeBlock {
                address: start,
                size: end - start,
            }],
            allocated: BTreeMap::new(),
            flags,
            mirror_blocks: true,
        };
        for offset in (0..EXPANDED_HEAP_SIZE).step_by(4) {
            write_u32(memory, handle, offset, 0)?;
        }
        write_u32(memory, handle, HEAP_TAG_OFFSET, EXPANDED_HEAP_TAG)?;
        write_u32(memory, handle, HEAP_DATA_START_OFFSET, start)?;
        write_u32(memory, handle, HEAP_DATA_END_OFFSET, end)?;
        write_u32(memory, handle, HEAP_FLAGS_OFFSET, flags)?;
        mirror_expanded(memory, &heap)?;
        self.expanded_heaps.insert(handle, heap);
        Ok(handle)
    }

    pub fn destroy_expanded_heap(
        &mut self,
        memory: &mut dyn Memory,
        handle: u32,
    ) -> Result<u32, Fault> {
        self.check_expanded(memory, handle)?;
        if !self.expanded_heaps[&handle].allocated.is_empty() {
            return Err(memory.refuse(
                "expanded heap has live allocations",
                handle,
                NlAccess::Read,
            ));
        }
        write_u32(memory, handle, HEAP_TAG_OFFSET, 0)?;
        self.expanded_heaps.remove(&handle);
        Ok(handle)
    }

    pub fn allocate_expanded(
        &mut self,
        memory: &mut dyn Memory,
        handle: u32,
        mut size: u32,
        alignment: i32,
    ) -> Result<u32, Fault> {
        self.check_expanded(memory, handle)?;
        let mut magnitude = alignment_magnitude(memory, alignment, handle)?;
        let mirror_blocks = self.expanded_heaps[&handle].mirror_blocks;
        let header = if mirror_blocks {
            EXPANDED_BLOCK_SIZE
        } else {
            0
        };
        let minimum_split = if mirror_blocks {
            EXPANDED_BLOCK_SIZE + 4
        } else {
            1
        };
        if mirror_blocks {
            magnitude = magnitude.max(4);
            if size == 0 {
                size = 1;
            }
            if size > u32::MAX - 3 {
                return Ok(0);
            }
            size = (size + 3) & !3;
        } else if size == 0 {
            return Ok(0);
        }

        let len = self.expanded_heaps[&handle].free.len();
        for step in 0..len {
            let index = if alignment > 0 { step } else { len - 1 - step };
            let block = self.expanded_heaps[&handle].free[index];
            let block_end = block.address + block.size;
            if block.size <= header {
                continue;
            }
            let result = if alignment > 0 {
                let result = align_up(memory, block.address + header, magnitude, handle)?;
                if result > block_end || size > block_end - result {
                    continue;
                }
                result
            } else {
                if size > block.size - header {
                    continue;
                }
                let result = align_down(block_end - size, magnitude);
                if result < block.address + header {
                    continue;
                }
                result
            };

            let mut allocation_start = result - header;
            let mut allocation_end = result + size;
            let prefix = allocation_start - block.address;
            let suffix = block_end - allocation_end;
            if prefix != 0 && prefix < minimum_split {
                allocation_start = block.address;
            }
            if suffix != 0 && suffix < minimum_split {
                allocation_end = block_end;
            }

            let heap = self
                .expanded_heaps
                .get_mut(&handle)
                .expect("expanded heap exists");
            heap.free.remove(index);
            let mut insert = index;
            if allocation_start > block.address {
                heap.free.insert(
                    insert,
                    FreeBlock {
                        address: block.address,
                        size: allocation_start - block.address,
                    },
                );
                insert += 1;
            }
            if allocation_end < block_end {
                heap.free.insert(
                    insert,
                    FreeBlock {
                        address: allocation_end,
                        size: block_end - allocation_end,
                    },
                );
            }
            heap.allocated.insert(
                result,
                ExpandedAllocation {
                    raw_address: allocation_start,
                    raw_size: allocation_end - allocation_start,
                    size: allocation_end - result,
                    from_end: alignment < 0,
                },
            );
            mirror_expanded(memory, heap)?;
            return Ok(result);
        }
        Ok(0)
    }

    pub fn free_expanded(
        &mut self,
        memory: &mut dyn Memory,
        handle: u32,
        address: u32,
    ) -> Result<(), Fault> {
        self.check_expanded(memory, handle)?;
        let allocation = self
            .expanded_heaps
            .get_mut(&handle)
            .expect("expanded heap exists")
            .allocated
            .remove(&address);
        let Some(allocation) = allocation else {
            return Err(memory.refuse("invalid expanded allocation", address, NlAccess::Read));
        };
        let released = FreeBlock {
            address: allocation.raw_address,
            size: allocation.raw_size,
        };
        let heap = self
            .expanded_heaps
            .get_mut(&handle)
            .expect("expanded heap exists");
        let mut index = heap
            .free
            .partition_point(|block| block.address < released.address);
        heap.free.insert(index, released);
        if index > 0
            && heap.free[index - 1].address + heap.free[index - 1].size == heap.free[index].address
        {
            let size = heap.free[index].size;
            heap.free[index - 1].size += size;
            heap.free.remove(index);
            index -= 1;
        }
        if index + 1 < heap.free.len()
            && heap.free[index].address + heap.free[index].size == heap.free[index + 1].address
        {
            let size = heap.free[index + 1].size;
            heap.free[index].size += size;
            heap.free.remove(index + 1);
        }
        mirror_expanded(memory, heap)
    }

    pub fn expanded_allocatable(
        &self,
        memory: &mut dyn Memory,
        handle: u32,
        alignment: i32,
    ) -> Result<u32, Fault> {
        self.check_expanded(memory, handle)?;
        let magnitude = alignment_magnitude(memory, alignment, handle)?;
        let heap = &self.expanded_heaps[&handle];
        let header = if heap.mirror_blocks {
            EXPANDED_BLOCK_SIZE
        } else {
            0
        };
        let magnitude = if heap.mirror_blocks {
            magnitude.max(4)
        } else {
            magnitude
        };
        let mut largest = 0u32;
        for block in &heap.free {
            if block.size <= header {
                continue;
            }
            let begin = align_up(memory, block.address + header, magnitude, handle)?;
            let end = block.address + block.size;
            if end > begin {
                largest = largest.max(end - begin);
            }
        }
        Ok(largest)
    }

    pub fn expanded_total_free(&self, memory: &mut dyn Memory, handle: u32) -> Result<u32, Fault> {
        self.check_expanded(memory, handle)?;
        let heap = &self.expanded_heaps[&handle];
        let header = if heap.mirror_blocks {
            EXPANDED_BLOCK_SIZE
        } else {
            0
        };
        let total: u64 = heap
            .free
            .iter()
            .filter(|block| block.size > header)
            .map(|block| u64::from(block.size - header))
            .sum();
        Ok(total as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn frame_heap_allocates_from_both_ends() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut heaps = Heaps::new();
        let handle = heaps.create_frame_heap(&mut ram, BASE, 0x400, 0).unwrap();
        assert_eq!(handle, BASE);
        let front = heaps.allocate_frame(&mut ram, handle, 0x20, 16).unwrap();
        let back = heaps.allocate_frame(&mut ram, handle, 0x40, -16).unwrap();
        assert_eq!(front % 16, 0);
        assert_eq!(back % 16, 0);
        assert!(back > front);
        assert_eq!(heaps.destroy_frame_heap(&mut ram, handle).unwrap(), handle);
        assert!(heaps.allocate_frame(&mut ram, handle, 4, 4).is_err());
    }

    #[test]
    fn expanded_heap_coalesces_and_mirrors_tags() {
        let mut ram = Ram(vec![0; 0x1000]);
        let mut heaps = Heaps::new();
        let handle = heaps
            .create_expanded_heap(&mut ram, BASE, 0x400, 0)
            .unwrap();
        assert_ne!(handle, 0);
        let before = heaps.expanded_total_free(&mut ram, handle).unwrap();
        let a = heaps.allocate_expanded(&mut ram, handle, 0x20, 8).unwrap();
        let b = heaps.allocate_expanded(&mut ram, handle, 0x40, 8).unwrap();
        assert!(heaps.destroy_expanded_heap(&mut ram, handle).is_err());
        heaps.free_expanded(&mut ram, handle, a).unwrap();
        heaps.free_expanded(&mut ram, handle, b).unwrap();
        assert_eq!(heaps.expanded_total_free(&mut ram, handle).unwrap(), before);
        assert_eq!(
            heaps.destroy_expanded_heap(&mut ram, handle).unwrap(),
            handle
        );
    }
}
