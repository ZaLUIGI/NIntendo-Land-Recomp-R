//! `coreinit` fixed-block unit heaps (`MEMCreateUnitHeapEx` and friends).

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const UNIT_HEAP_MAGIC: u32 = 0x554E_5448; // "UNTH"
const HEAP_HEADER_SIZE: u32 = 0x48;
const HEAP_TAG_OFFSET: u32 = 0x00;
const HEAP_START_OFFSET: u32 = 0x18;
const HEAP_END_OFFSET: u32 = 0x1C;
const HEAP_FLAGS_OFFSET: u32 = 0x30;
const FREE_HEAD_OFFSET: u32 = 0x40;
const BLOCK_SIZE_OFFSET: u32 = 0x44;
const MIN_ALIGNMENT: u32 = 4;

pub fn library() -> Module<()> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<()>] = &[
    Call {
        symbol: "MEMCreateUnitHeapEx",
        run: create_unit_heap,
    },
    Call {
        symbol: "MEMDestroyUnitHeap",
        run: destroy_unit_heap,
    },
    Call {
        symbol: "MEMAllocFromUnitHeap",
        run: alloc_from_unit_heap,
    },
    Call {
        symbol: "MEMFreeToUnitHeap",
        run: free_to_unit_heap,
    },
    Call {
        symbol: "MEMCountFreeBlockForUnitHeap",
        run: count_free_blocks,
    },
];

fn align_up(value: u32, alignment: u32) -> Option<u32> {
    let mask = alignment.checked_sub(1)?;
    value.checked_add(mask).map(|sum| sum & !mask)
}

fn create_unit_heap(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let (mem_start, heap_size, block_size, alignment, flags) = (
        guest.gpr[3],
        guest.gpr[4],
        guest.gpr[5],
        guest.gpr[6],
        guest.gpr[7],
    );
    if mem_start == 0
        || block_size == 0
        || alignment < MIN_ALIGNMENT
        || !alignment.is_power_of_two()
    {
        return guest.answer(0);
    }
    let Some(start) = align_up(mem_start, MIN_ALIGNMENT) else {
        return guest.answer(0);
    };
    let Some(raw_end) = mem_start.checked_add(heap_size) else {
        return guest.answer(0);
    };
    let end = raw_end & !(MIN_ALIGNMENT - 1);
    if start >= end || end - start < HEAP_HEADER_SIZE {
        return guest.answer(0);
    }
    let Some(data_start) = start
        .checked_add(HEAP_HEADER_SIZE)
        .and_then(|value| align_up(value, alignment))
    else {
        return guest.answer(0);
    };
    let Some(stride) = align_up(block_size, alignment) else {
        return guest.answer(0);
    };
    if data_start >= end || stride == 0 {
        return guest.answer(0);
    }
    let count = (end - data_start) / stride;
    if count == 0 {
        return guest.answer(0);
    }
    let data_end = data_start + count * stride;
    guest
        .memory
        .check(start, data_end - start, NlAccess::Write)?;

    guest.memory.write(start, &[0u8; HEAP_HEADER_SIZE as usize])?;
    guest.write_word(start.wrapping_add(HEAP_TAG_OFFSET), UNIT_HEAP_MAGIC)?;
    guest.write_word(start.wrapping_add(HEAP_START_OFFSET), data_start)?;
    guest.write_word(start.wrapping_add(HEAP_END_OFFSET), data_end)?;
    guest.write_word(start.wrapping_add(HEAP_FLAGS_OFFSET), flags)?;
    guest.write_word(start.wrapping_add(FREE_HEAD_OFFSET), data_start)?;
    guest.write_word(start.wrapping_add(BLOCK_SIZE_OFFSET), stride)?;

    for index in 0..count {
        let block = data_start + index * stride;
        let next = if index + 1 < count {
            block + stride
        } else {
            0
        };
        guest.write_word(block, next)?;
    }
    guest.answer(start)
}

fn destroy_unit_heap(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let heap = guest.gpr[3];
    if heap != 0 {
        guest.write_word(heap.wrapping_add(HEAP_TAG_OFFSET), 0)?;
    }
    guest.answer(heap)
}

fn alloc_from_unit_heap(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let heap = guest.gpr[3];
    if heap == 0 || guest.read_word(heap.wrapping_add(HEAP_TAG_OFFSET))? != UNIT_HEAP_MAGIC {
        return guest.answer(0);
    }
    let block = guest.read_word(heap.wrapping_add(FREE_HEAD_OFFSET))?;
    if block == 0 {
        return guest.answer(0);
    }
    let next = guest.read_word(block)?;
    guest.write_word(heap.wrapping_add(FREE_HEAD_OFFSET), next)?;
    if guest.read_word(heap.wrapping_add(HEAP_FLAGS_OFFSET))? & 1 != 0 {
        let size = guest.read_word(heap.wrapping_add(BLOCK_SIZE_OFFSET))?;
        guest
            .memory
            .write(block, &vec![0u8; size as usize])?;
    }
    guest.answer(block)
}

fn free_to_unit_heap(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let (heap, block) = (guest.gpr[3], guest.gpr[4]);
    if heap == 0 || block == 0 {
        return Ok(());
    }
    if guest.read_word(heap.wrapping_add(HEAP_TAG_OFFSET))? != UNIT_HEAP_MAGIC {
        return Ok(());
    }
    let head = guest.read_word(heap.wrapping_add(FREE_HEAD_OFFSET))?;
    guest.write_word(block, head)?;
    guest.write_word(heap.wrapping_add(FREE_HEAD_OFFSET), block)
}

fn count_free_blocks(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let heap = guest.gpr[3];
    if heap == 0 || guest.read_word(heap.wrapping_add(HEAP_TAG_OFFSET))? != UNIT_HEAP_MAGIC {
        return guest.answer(0);
    }
    let mut count = 0u32;
    let mut block = guest.read_word(heap.wrapping_add(FREE_HEAD_OFFSET))?;
    while block != 0 {
        count = count.wrapping_add(1);
        block = guest.read_word(block)?;
    }
    guest.answer(count)
}
