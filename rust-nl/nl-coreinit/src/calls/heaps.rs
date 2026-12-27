//! The frame and expanded heaps.

use nl_guest::{Call, Fault, Guest};

use crate::heaps::MEM2_HEAP;
use crate::state::{NlHeapCall, Shared};

const DEFAULT_ALIGNMENT: u32 = 8;

macro_rules! heap_call {
    ($symbol:literal, $call:ident) => {
        Call {
            symbol: $symbol,
            run: |shared, guest| {
                let arguments = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
                answer(shared, guest, NlHeapCall::$call, arguments)
            },
        }
    };
}

pub const CALLS: &[Call<Shared>] = &[
    heap_call!("MEMGetBaseHeapHandle", BaseHeap),
    heap_call!("MEMCreateExpHeapEx", CreateExpanded),
    heap_call!("MEMDestroyExpHeap", DestroyExpanded),
    heap_call!("MEMAllocFromExpHeapEx", AllocExpanded),
    heap_call!("MEMGetAllocatableSizeForExpHeapEx", ExpandedAllocatable),
    heap_call!("MEMGetTotalFreeSizeForExpHeap", ExpandedTotalFree),
    heap_call!("MEMCreateFrmHeapEx", CreateFrame),
    heap_call!("MEMDestroyFrmHeap", DestroyFrame),
    heap_call!("MEMAllocFromFrmHeapEx", AllocFrame),
    heap_call!("MEMGetAllocatableSizeForFrmHeapEx", FrameAllocatable),
    Call {
        symbol: "MEMFreeToExpHeap",
        run: |shared, guest| {
            let [heap, block] = [guest.gpr[3], guest.gpr[4]];
            if block != 0 {
                free(shared, guest, heap, block)?;
            }
            Ok(())
        },
    },
    Call {
        symbol: "MEMAllocFromDefaultHeap",
        run: |shared, guest| {
            let arguments = [MEM2_HEAP, guest.gpr[3], DEFAULT_ALIGNMENT];
            answer(shared, guest, NlHeapCall::AllocExpanded, arguments)
        },
    },
    Call {
        symbol: "MEMAllocFromDefaultHeapEx",
        run: |shared, guest| {
            let arguments = [MEM2_HEAP, guest.gpr[3], guest.gpr[4]];
            answer(shared, guest, NlHeapCall::AllocExpanded, arguments)
        },
    },
    Call {
        symbol: "MEMFreeToDefaultHeap",
        run: |shared, guest| free(shared, guest, MEM2_HEAP, guest.gpr[3]),
    },
];

fn answer(
    shared: &Shared,
    guest: &mut Guest,
    call: NlHeapCall,
    arguments: [u32; 3],
) -> Result<(), Fault> {
    let result = shared.borrow_mut().heap(guest.memory, call, arguments)?;
    guest.answer(result)
}

fn free(shared: &Shared, guest: &mut Guest, heap: u32, block: u32) -> Result<(), Fault> {
    shared
        .borrow_mut()
        .heap(guest.memory, NlHeapCall::FreeExpanded, [heap, block, 0])?;
    Ok(())
}
