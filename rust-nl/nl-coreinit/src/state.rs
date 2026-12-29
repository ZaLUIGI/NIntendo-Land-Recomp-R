//! The coreinit library's state, shared by the title's calls and the runtime.

use std::cell::RefCell;
use std::rc::Rc;

use nl_guest::{Fault, Memory, NlAccess};

use crate::heaps::{self, Heaps};
use crate::sync::{OS_MUTEX_SIZE, Sync};

pub const EXCEPTION_TYPES: usize = 15;
pub const CORES: usize = 3;
const FIRST_CREATED_THREAD_ID: u16 = 2;

/// The functions the title hands `OSDynLoad` to get memory with.
#[repr(C)]
#[derive(Default)]
pub struct NlDynloadAllocator {
    pub alloc: u32,
    pub free: u32,
}

/// A heap function, with its arguments in the order the title passes them.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum NlHeapCall {
    BaseHeap,
    CreateExpanded,
    DestroyExpanded,
    CreateFrame,
    DestroyFrame,
    AllocFrame,
    FrameAllocatable,
    AllocExpanded,
    FreeExpanded,
    ExpandedAllocatable,
    ExpandedTotalFree,
}

/// A mutex that one piece of code takes before the mutex it asks for, because
/// another thread takes the two in that order.
#[derive(Default)]
pub struct LockFirst {
    /// The word to read and the offset of the mutex from what it holds.
    pub path: [u32; 2],
    /// Where the code's calls to lock and to unlock return to.
    pub returns: [u32; 2],
    /// The threads in that code and the mutex each took first.
    pub held: Vec<(u32, u32)>,
}

pub struct Coreinit {
    pub heaps: Heaps,
    pub sync: Sync,
    pub dynload: NlDynloadAllocator,
    pub exception_callbacks: [u32; EXCEPTION_TYPES],
    pub next_thread_id: u16,
    /// The time without a scheduler, and what the scheduler counts from.
    pub ticks: u64,
    pub home_button_menu: bool,
    pub dimming: bool,
    /// Only the mask is kept: no device raises a guest interrupt.
    pub interrupts: [bool; CORES],
    pub font: Vec<u8>,
    /// Where the title finds the font, or zero until it asks.
    pub font_address: u32,
    /// The import a thread returns to when its function ends.
    pub exit_thread: Option<u32>,
    /// Where the title imported `_iob`, or zero.
    pub iob_alias: u32,
    /// Value returned for `cafe.language` in `UCReadSysConfig`.
    pub language: u32,
    pub lock_first: LockFirst,
}

impl Default for Coreinit {
    fn default() -> Self {
        Self {
            heaps: Heaps::new(),
            sync: Sync::default(),
            dynload: NlDynloadAllocator::default(),
            exception_callbacks: [0; EXCEPTION_TYPES],
            next_thread_id: FIRST_CREATED_THREAD_ID,
            ticks: 0,
            home_button_menu: true,
            dimming: true,
            interrupts: [true; CORES],
            font: Vec::new(),
            font_address: 0,
            exit_thread: None,
            iob_alias: 0,
            language: crate::sys::LANGUAGE_ENGLISH,
            lock_first: LockFirst::default(),
        }
    }
}

pub type Shared = Rc<RefCell<Coreinit>>;

impl Coreinit {
    pub fn heap(
        &mut self,
        memory: &mut dyn Memory,
        call: NlHeapCall,
        [first, second, third]: [u32; 3],
    ) -> Result<u32, Fault> {
        let heaps = &mut self.heaps;
        match call {
            NlHeapCall::BaseHeap => heaps::base_heap(memory, first),
            NlHeapCall::CreateExpanded => heaps.create_expanded_heap(memory, first, second, third),
            NlHeapCall::DestroyExpanded => heaps.destroy_expanded_heap(memory, first),
            NlHeapCall::CreateFrame => heaps.create_frame_heap(memory, first, second, third),
            NlHeapCall::DestroyFrame => heaps.destroy_frame_heap(memory, first),
            NlHeapCall::AllocFrame => heaps.allocate_frame(memory, first, second, third as i32),
            NlHeapCall::FrameAllocatable => heaps.frame_allocatable(memory, first, second as i32),
            NlHeapCall::AllocExpanded => {
                heaps.allocate_expanded(memory, first, second, third as i32)
            }
            NlHeapCall::FreeExpanded => {
                heaps.free_expanded(memory, first, second)?;
                Ok(0)
            }
            NlHeapCall::ExpandedAllocatable => {
                heaps.expanded_allocatable(memory, first, second as i32)
            }
            NlHeapCall::ExpandedTotalFree => heaps.expanded_total_free(memory, first),
        }
    }

    pub fn init_mutex(&mut self, memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
        check_mutex_alignment(memory, address)?;
        memory.check_whole(address, OS_MUTEX_SIZE, NlAccess::Write)?;
        self.sync.init_mutex(memory, address)
    }
}

pub fn check_mutex_alignment(memory: &mut dyn Memory, address: u32) -> Result<(), Fault> {
    if address & 3 != 0 {
        return Err(memory.refuse_sized(
            "invalid mutex alignment",
            address,
            OS_MUTEX_SIZE,
            NlAccess::Read,
        ));
    }
    Ok(())
}
