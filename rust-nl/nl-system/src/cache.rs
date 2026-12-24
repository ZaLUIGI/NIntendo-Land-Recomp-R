//! Each core's locked cache: 16 KB that a title hands out in blocks and
//! copies to and from memory. Copies are done when the call returns.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

const CORES: usize = 3;
const BASE: u32 = 0xFFC0_0000;
const CORE_STRIDE: u32 = 0x4_0000;
const SIZE: u32 = 0x4000;
const BLOCK_SIZE: u32 = 0x200;
const BLOCKS: usize = (SIZE / BLOCK_SIZE) as usize;
const COPY_BLOCK_SIZE: u32 = 32;
const MOST_COPY_BLOCKS: u32 = 128;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Block {
    #[default]
    Free,
    Reserved,
    LastOfAllocation,
}

#[derive(Default)]
pub struct Caches([[Block; BLOCKS]; CORES]);

pub fn library() -> Module<Caches> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<Caches>] = &[
    Call {
        symbol: "LCGetMaxSize",
        run: |_, guest| guest.answer(SIZE),
    },
    Call {
        symbol: "LCAlloc",
        run: allocate,
    },
    Call {
        symbol: "LCDealloc",
        run: deallocate,
    },
    Call {
        symbol: "LCGetUnallocated",
        run: unallocated,
    },
    Call {
        symbol: "LCEnableDMA",
        run: |_, guest| guest.answer(1),
    },
    Call {
        symbol: "LCDisableDMA",
        run: |_, guest| guest.answer(1),
    },
    Call {
        symbol: "LCLoadDMABlocks",
        run: copy,
    },
    Call {
        symbol: "LCStoreDMABlocks",
        run: copy,
    },
    Call {
        symbol: "LCWaitDMAQueue",
        run: |_, guest| guest.answer(0),
    },
];

impl Caches {
    /// The calling core's blocks and the address of the first.
    fn current(&mut self, guest: &Guest) -> (&mut [Block; BLOCKS], u32) {
        let core = guest.console.core();
        (
            &mut self.0[core as usize % CORES],
            BASE + core * CORE_STRIDE,
        )
    }
}

fn allocate(caches: &mut Caches, guest: &mut Guest) -> Result<(), Fault> {
    let size = guest.gpr[3];
    if size == 0 || size > SIZE {
        return guest.answer(0);
    }
    let (blocks, base) = caches.current(guest);
    let wanted = size.div_ceil(BLOCK_SIZE) as usize;
    let is_free = |run: &[Block]| run.iter().all(|&block| block == Block::Free);
    let Some(first) = blocks.windows(wanted).position(is_free) else {
        return guest.answer(0);
    };
    let last = first + wanted - 1;
    blocks[first..last].fill(Block::Reserved);
    blocks[last] = Block::LastOfAllocation;
    guest.answer(base + first as u32 * BLOCK_SIZE)
}

fn deallocate(caches: &mut Caches, guest: &mut Guest) -> Result<(), Fault> {
    let (blocks, base) = caches.current(guest);
    let offset = guest.gpr[3].wrapping_sub(base);
    let first = (offset / BLOCK_SIZE) as usize;
    let starts_allocation = offset < SIZE
        && offset.is_multiple_of(BLOCK_SIZE)
        && blocks[first] != Block::Free
        && (first == 0 || blocks[first - 1] != Block::Reserved);
    if starts_allocation {
        for block in &mut blocks[first..] {
            if std::mem::take(block) == Block::LastOfAllocation {
                break;
            }
        }
    }
    guest.answer(0)
}

fn unallocated(caches: &mut Caches, guest: &mut Guest) -> Result<(), Fault> {
    let (blocks, _) = caches.current(guest);
    let free = blocks.iter().filter(|&&block| block == Block::Free).count();
    guest.answer(free as u32 * BLOCK_SIZE)
}

fn copy(_: &mut Caches, guest: &mut Guest) -> Result<(), Fault> {
    let (destination, source) = (guest.gpr[3], guest.gpr[4]);
    let blocks = match guest.gpr[5] {
        0 => MOST_COPY_BLOCKS,
        blocks => blocks,
    };
    let size = blocks.wrapping_mul(COPY_BLOCK_SIZE);
    guest.memory.check(source, size, NlAccess::Read)?;
    guest.memory.check(destination, size, NlAccess::Write)?;
    let mut bytes = vec![0; size as usize];
    guest.memory.read(source, &mut bytes)?;
    guest.memory.write(destination, &bytes)?;
    guest.answer(0)
}
