//! Runs guest code: registered native blocks and patches, the runtime's
//! handlers for imports, and the interpreter for the rest.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, c_void};

use nl_guest::NlText;
use nl_ppc::Memory;

use crate::context::Context;
use crate::fault::NlFault;
use crate::float_mode::FloatMode;
use crate::interpreter;
use crate::memory_ffi::{NlMemory, state};

pub const TRACE_CAPACITY: usize = 32;
const PAGES: usize = 0x10000;
const PAGE_WORDS: usize = 0x4000;
/// The code that one table of blocks covers.
#[cfg(test)]
pub const NATIVE_PAGE_SPAN: u32 = PAGE_WORDS as u32 * 4;

/// Runs native code from the current program counter on.
pub type NlThunk = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void);

/// Something to run where the runtime catches what it throws.
pub type NlWork = unsafe extern "C-unwind" fn(*mut c_void);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlImport {
    pub module: NlText,
    pub symbol: NlText,
    pub handled: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// The runtime makes the values.
#[allow(dead_code)]
pub enum NlHleResult {
    Return,
    Reschedule,
    Exit,
    Threw,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlSliceEnd {
    /// The instruction endpoint is reached.
    Quantum,
    Reschedule,
    Exit,
    MissingImport,
    /// The interpreter refused; the fault is filled in.
    Fault,
    /// The runtime caught something and keeps it.
    Threw,
}

/// What the executor needs from the runtime. `executor` is the runtime's
/// `Executor`. Nothing here lets an exception through; the functions that
/// return `false` or `Threw` have kept it.
#[repr(C)]
pub struct NlExecutorHost {
    pub import: unsafe extern "C" fn(*mut NlExecutor, u32, *mut NlImport) -> bool,
    pub branch_override: unsafe extern "C" fn(*mut NlExecutor, u32, *mut u32) -> bool,
    /// Runs the block with `run_blocks` and leaves what that returns in the
    /// last argument.
    pub call_blocks: unsafe extern "C-unwind" fn(
        *mut NlExecutor,
        NlThunk,
        *mut c_void,
        *mut c_void,
        *mut u32,
    ) -> bool,
    pub call_hle: unsafe extern "C-unwind" fn(*mut NlExecutor, *mut c_void) -> NlHleResult,
    pub guard: unsafe extern "C-unwind" fn(*mut NlExecutor, NlWork, *mut c_void) -> bool,
}

/// The first field of the runtime's `Executor`.
#[repr(C)]
pub struct NlExecutor {
    pub state: *mut ExecutorState,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlHleCall {
    pub address: u32,
    pub thread_id: u32,
    pub module: NlText,
    pub symbol: NlText,
    pub returned: bool,
}

/// The last calls of imports, for stop reports.
#[derive(Default)]
pub struct Trace {
    pub enabled: bool,
    calls: Vec<NlHleCall>,
    cursor: usize,
    truncated: bool,
}

impl Trace {
    pub fn enter(&mut self, call: NlHleCall) -> Option<usize> {
        if !self.enabled {
            return None;
        }
        let slot = self.cursor;
        if self.calls.len() < TRACE_CAPACITY {
            self.calls.push(call);
        } else {
            self.calls[slot] = call;
            self.truncated = true;
        }
        self.cursor = (self.cursor + 1) % TRACE_CAPACITY;
        Some(slot)
    }

    fn returned(&mut self, slot: usize) {
        self.calls[slot].returned = true;
    }

    /// The calls from the oldest on, and whether older ones are lost.
    pub fn ordered(&self) -> (impl Iterator<Item = &NlHleCall>, bool) {
        let oldest = if self.calls.len() < TRACE_CAPACITY {
            0
        } else {
            self.cursor
        };
        let (newer, older) = self.calls.split_at(oldest);
        (older.iter().chain(newer), self.truncated)
    }
}

/// What is registered for one instruction address.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlBlockSlot {
    /// The instructions the block stands for, or 0 for no block.
    pub count: u64,
    pub thunk: Option<unsafe extern "C-unwind" fn(*mut c_void, *mut c_void)>,
}

/// The state of going from block to block.
#[repr(C)]
pub struct NlDispatch {
    /// One table per 64 KiB of code, or null. The list itself never moves.
    pub pages: *const *const NlBlockSlot,
    /// Blocks run so far.
    pub dispatched: u64,
    /// Where the last block began.
    pub last_entry: u32,
    /// Calls of recompiled code by recompiled code that are open.
    pub depth: u32,
}

/// Bounds what recursion in the game takes of the host's stack. Deeper calls
/// work as well, but come back the long way.
const DEEPEST_CALL: u32 = 128;

const STRETCH_SHIFT: u32 = 10;
const STRETCHES: usize = 1 << (32 - STRETCH_SHIFT);

/// Where no block begins.
const NO_ENTRY: u32 = u32::MAX;

type Page = [NlBlockSlot; PAGE_WORDS];

/// Native code by address.
pub struct Natives {
    pages: Box<[Option<Box<Page>>]>,
    unaligned: BTreeMap<u32, NlBlockSlot>,
    patched_min: u32,
    patched_max: u32,
    patched_len: u8,
    patched_inline: [u32; 8],
    patched: BTreeSet<u32>,
    /// A bit for each stretch of addresses that holds a patch.
    patched_stretches: Box<[u64]>,
}

impl Default for Natives {
    fn default() -> Self {
        Self {
            pages: std::iter::repeat_with(|| None).take(PAGES).collect(),
            unaligned: BTreeMap::new(),
            patched_min: u32::MAX,
            patched_max: 0,
            patched_len: 0,
            patched_inline: [0; 8],
            patched: BTreeSet::new(),
            patched_stretches: vec![0; STRETCHES / 64].into(),
        }
    }
}

impl Natives {
    fn slot(&mut self, address: u32) -> &mut NlBlockSlot {
        let page = self.pages[(address >> 16) as usize]
            .get_or_insert_with(|| Box::new([NlBlockSlot::default(); PAGE_WORDS]));
        &mut page[(address & 0xFFFF) as usize >> 2]
    }

    /// The tables as `NlDispatch` has them: an empty box is a null pointer.
    pub fn pages(&self) -> *const *const NlBlockSlot {
        self.pages.as_ptr().cast()
    }

    /// A patch stays, whatever is registered over it.
    pub fn register(&mut self, address: u32, count: u64, thunk: NlThunk) {
        if self.patched.contains(&address) {
            return;
        }
        let native = NlBlockSlot {
            count,
            thunk: Some(thunk),
        };
        if address.is_multiple_of(4) {
            *self.slot(address) = native;
        } else {
            self.unaligned.insert(address, native);
        }
    }

    pub fn patch(&mut self, address: u32, thunk: NlThunk) -> Result<(), &'static CStr> {
        if !address.is_multiple_of(4) {
            return Err(c"patch address must be word aligned");
        }
        if !self.patched.insert(address) {
            return Err(c"patch address already registered");
        }
        if address < self.patched_min {
            self.patched_min = address;
        }
        if address > self.patched_max {
            self.patched_max = address;
        }
        let stretch = address >> STRETCH_SHIFT;
        self.patched_stretches[stretch as usize / 64] |= 1 << (stretch % 64);
        if usize::from(self.patched_len) < self.patched_inline.len() {
            self.patched_inline[usize::from(self.patched_len)] = address;
            self.patched_len += 1;
        } else {
            self.patched_len = u8::MAX;
        }
        *self.slot(address) = NlBlockSlot {
            count: 1,
            thunk: Some(thunk),
        };
        Ok(())
    }

    fn may_have_patch(&self, first: u32, last: u32) -> bool {
        let first_word = first >> (STRETCH_SHIFT + 6);
        let last_word = last >> (STRETCH_SHIFT + 6);
        if first_word == last_word {
            let lo = (first >> STRETCH_SHIFT) & 63;
            let hi = (last >> STRETCH_SHIFT) & 63;
            let mask = (u64::MAX >> (63 - (hi - lo))) << lo;
            return self.patched_stretches[first_word as usize] & mask != 0;
        }
        (first >> STRETCH_SHIFT..=last >> STRETCH_SHIFT).any(|stretch| {
            self.patched_stretches[stretch as usize / 64] & (1 << (stretch % 64)) != 0
        })
    }

    /// Whether a patch sits from `start` up to `end`.
    #[inline]
    pub fn has_patch(&self, start: u32, end: u32) -> bool {
        if start >= end || end <= self.patched_min || start > self.patched_max {
            return false;
        }
        let within = start..end;
        match self.patched_inline.get(..usize::from(self.patched_len)) {
            Some(patched) => patched.iter().any(|address| within.contains(address)),
            None => {
                self.may_have_patch(start, end - 1) && self.patched.range(within).next().is_some()
            }
        }
    }

    /// The block at `address` and how many instructions it stands for.
    #[inline]
    pub fn find(&self, address: u32) -> Option<(NlThunk, u64)> {
        let native = if address.is_multiple_of(4) {
            let page = self.pages[(address >> 16) as usize].as_ref()?;
            page[(address & 0xFFFF) as usize >> 2]
        } else {
            *self.unaligned.get(&address)?
        };
        match native {
            NlBlockSlot { count: 0, .. } => None,
            NlBlockSlot { count, thunk } => thunk.map(|thunk| (thunk, count)),
        }
    }
}

pub struct ExecutorState {
    pub host: &'static NlExecutorHost,
    pub natives: Natives,
    pub trace: Trace,
    pub dispatch: NlDispatch,
    pub fallbacks: u64,
    /// The guest thread of this slice, for the trace.
    thread: u32,
    /// How a handler that recompiled code called wants the slice to end.
    ended: Option<NlSliceEnd>,
}

impl ExecutorState {
    pub fn new(host: &'static NlExecutorHost, natives: Natives, dispatch: NlDispatch) -> Self {
        Self {
            host,
            natives,
            trace: Trace::default(),
            dispatch,
            fallbacks: 0,
            thread: 0,
            ended: None,
        }
    }

    #[inline]
    pub fn is_patched(&self, address: u32) -> bool {
        let natives = &self.natives;
        if address < natives.patched_min || address > natives.patched_max {
            return false;
        }
        let len = natives.patched_len;
        if len != u8::MAX {
            return natives.patched_inline[..usize::from(len)].contains(&address);
        }
        natives.patched.contains(&address)
    }
}

/// # Safety
/// `executor` must be live.
unsafe fn import_at(executor: *mut NlExecutor, address: u32) -> Option<NlImport> {
    let mut import = NlImport {
        module: NlText::from(""),
        symbol: NlText::from(""),
        handled: false,
    };
    // SAFETY: the caller vouches for the executor.
    let found = unsafe { ((*(*executor).state).host.import)(executor, address, &mut import) };
    found.then_some(import)
}

/// An import stays with its handler.
///
/// # Safety
/// `executor` must be live.
pub unsafe fn register_native(executor: *mut NlExecutor, address: u32, count: u64, thunk: NlThunk) {
    // SAFETY: the caller vouches for the executor.
    unsafe {
        if count != 0 && import_at(executor, address).is_none() {
            (*(*executor).state).natives.register(address, count, thunk);
        }
    }
}

/// Takes the block at the program counter if there is one with time to run.
///
/// # Safety
/// The pointers must be live.
#[inline]
unsafe fn take_block(
    state: *mut ExecutorState,
    context: *mut Context,
    endpoint: u64,
) -> Option<NlThunk> {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let count = (*context).cpu.instruction_count;
        let (thunk, length) = (*state).natives.find((*context).cpu.pc)?;
        if !(*context).running || count >= endpoint || length > endpoint - count {
            return None;
        }
        (*state).dispatch.dispatched += 1;
        (*context).current_instruction.present = false;
        (*context).cpu.native_instruction_endpoint = endpoint;
        Some(thunk)
    }
}

/// The block at the program counter, or none where `run_slice` has to decide.
///
/// # Safety
/// The pointers must be live.
#[inline]
unsafe fn next_block(state: *mut ExecutorState, context: *mut Context) -> Option<NlThunk> {
    // SAFETY: the caller vouches for the pointers; the tables cover every
    // address of their page.
    unsafe {
        let cpu = &mut (*context).cpu;
        let dispatch = &mut (*state).dispatch;
        let left = cpu
            .native_instruction_endpoint
            .saturating_sub(cpu.instruction_count);
        if !(*context).running
            || left == 0
            || !cpu.pc.is_multiple_of(4)
            || (cpu.pc == dispatch.last_entry && (*state).is_patched(cpu.pc))
        {
            return None;
        }
        let page = *dispatch.pages.add((cpu.pc >> 16) as usize);
        if page.is_null() {
            return None;
        }
        let slot = &*page.add(((cpu.pc & 0xFFFF) >> 2) as usize);
        if slot.count == 0 || slot.count > left {
            return None;
        }
        dispatch.dispatched += 1;
        dispatch.last_entry = cpu.pc;
        (*context).current_instruction.present = false;
        slot.thunk
    }
}

/// Runs `first` and the blocks that follow it. Returns the address where the
/// last one began.
///
/// # Safety
/// The pointers must be the runtime's executor, processor state and memory.
pub unsafe fn run_blocks(
    executor: *mut NlExecutor,
    first: NlThunk,
    context: *mut Context,
    memory: *mut c_void,
) -> u32 {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let state = (*executor).state;
        // A refused access leaves calls open.
        (*state).dispatch.depth = 0;
        (*state).dispatch.last_entry = (*context).cpu.pc;
        first(context.cast(), memory);
        while let Some(thunk) = next_block(state, context) {
            thunk(context.cast(), memory);
        }
        (*state).dispatch.last_entry
    }
}

/// Runs the function at the program counter for recompiled code. Returns
/// whether it came back to `after`; if not, the caller has to return too.
///
/// # Safety
/// As for `run_blocks`, which must be running.
pub unsafe fn call(
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut c_void,
    after: u32,
) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let state = (*executor).state;
        if (*state).dispatch.depth == DEEPEST_CALL {
            return false;
        }
        (*state).dispatch.depth += 1;
        // A hook that this function calls again is not one that only looked.
        (*state).dispatch.last_entry = NO_ENTRY;
        let returned = loop {
            if (*context).cpu.pc == after {
                break true;
            }
            if let Some(thunk) = next_block(state, context) {
                thunk(context.cast(), memory);
            } else if !calls_import(executor, context) {
                break false;
            }
        };
        (*state).dispatch.depth -= 1;
        if returned {
            (*state).dispatch.last_entry = NO_ENTRY;
        }
        returned
    }
}

/// Has the import at the program counter answered for recompiled code. Returns
/// whether that can go on; if not, `run_slice` has to decide.
///
/// # Safety
/// As for `call`.
unsafe fn calls_import(executor: *mut NlExecutor, context: *mut Context) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let state = (*executor).state;
        let cpu = &(*context).cpu;
        if !(*context).running || cpu.instruction_count >= cpu.native_instruction_endpoint {
            return false;
        }
        let Some(import) = import_at(executor, cpu.pc).filter(|import| import.handled) else {
            return false;
        };
        // The handler may run blocks of its own.
        let depth = (*state).dispatch.depth;
        let thread = (*state).thread;
        let end = answer(executor, context, import, thread);
        (*state).dispatch.depth = depth;
        (*state).dispatch.last_entry = NO_ENTRY;
        if end.is_some() {
            (*state).ended = end;
            // No block has time to run on the way back to `run_slice`.
            (*context).cpu.native_instruction_endpoint = 0;
        }
        end.is_none()
    }
}

/// Calls the handler of `import` and goes back to the caller. Returns how the
/// slice ends if the handler ends it.
///
/// # Safety
/// As for `step`.
unsafe fn answer(
    executor: *mut NlExecutor,
    context: *mut Context,
    import: NlImport,
    thread: u32,
) -> Option<NlSliceEnd> {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let state = (*executor).state;
        (*context).current_instruction.present = false;
        let slot = (*state).trace.enter(NlHleCall {
            address: (*context).cpu.pc,
            thread_id: thread,
            module: import.module,
            symbol: import.symbol,
            returned: false,
        });
        match ((*state).host.call_hle)(executor, context.cast()) {
            NlHleResult::Threw => return Some(NlSliceEnd::Threw),
            result if !(*context).running || result == NlHleResult::Exit => {
                (*context).running = false;
                return Some(NlSliceEnd::Exit);
            }
            NlHleResult::Reschedule => return Some(NlSliceEnd::Reschedule),
            NlHleResult::Return | NlHleResult::Exit => {}
        }
        if let Some(slot) = slot {
            (*state).trace.returned(slot);
        }
        (*context).cpu.pc = (*context).cpu.lr;
        None
    }
}

/// Whether the block at `entry` was a hook that only looked, so the code it
/// sits on still has to run.
///
/// # Safety
/// The pointers must be live.
#[inline]
unsafe fn only_looked(state: *mut ExecutorState, context: *mut Context, entry: u32) -> bool {
    // SAFETY: the caller vouches for the pointers.
    unsafe { (*context).running && (*context).cpu.pc == entry && (*state).is_patched(entry) }
}

/// Interprets the instruction at the program counter. A refused memory access
/// or instruction of nl-ppc unwinds.
///
/// # Safety
/// The pointers must be the runtime's executor, processor state and memory.
pub unsafe fn step(
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut NlMemory,
) -> Result<(), NlFault> {
    // SAFETY: the caller vouches for the pointers. `Memory` is the first field
    // of the runtime's memory.
    unsafe {
        (*context).current_instruction.present = false;
        let pc = (*context).cpu.pc;
        let word = state(memory).fetch32(pc)?;
        (*context).trace(word);
        let moved = || {
            let mut target = 0;
            let host = (*(*executor).state).host;
            (host.branch_override)(executor, pc, &mut target).then_some(target)
        };
        let guest = &mut *memory.cast::<Memory>();
        let cpu = &mut (*context).cpu;
        interpreter::execute(cpu, guest, state(memory), word, moved)
    }
}

struct Step {
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut NlMemory,
    result: Result<(), NlFault>,
}

unsafe extern "C-unwind" fn run_step(argument: *mut c_void) {
    // SAFETY: `guarded_step` passes its `Step`.
    unsafe {
        let work = &mut *argument.cast::<Step>();
        work.result = step(work.executor, work.context, work.memory);
    }
}

/// # Safety
/// As for `step`.
unsafe fn guarded_step(
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut NlMemory,
    fault: *mut NlFault,
) -> Result<(), NlSliceEnd> {
    let mut work = Step {
        executor,
        context,
        memory,
        result: Ok(()),
    };
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let host = (*(*executor).state).host;
        if !(host.guard)(executor, run_step, (&raw mut work).cast()) {
            return Err(NlSliceEnd::Threw);
        }
        work.result.map_err(|refused| {
            fault.write(refused);
            NlSliceEnd::Fault
        })
    }
}

/// Runs until the endpoint, a reschedule or a stop.
///
/// Handlers and native code may call back into the executor, so no reference
/// to its state lives across them.
///
/// # Safety
/// As for `step`, and `fault` must be writable.
pub unsafe fn run_slice(
    executor: *mut NlExecutor,
    context: *mut Context,
    memory: *mut NlMemory,
    endpoint: u64,
    thread: u32,
    fault: *mut NlFault,
) -> NlSliceEnd {
    // SAFETY: the caller vouches for the pointers.
    unsafe {
        let state = (*executor).state;
        let host = (*state).host;
        (*state).thread = thread;
        let _mode = FloatMode::of((*context).cpu.fpscr);
        loop {
            if !(*context).running {
                return NlSliceEnd::Exit;
            }
            if (*context).cpu.instruction_count >= endpoint {
                return NlSliceEnd::Quantum;
            }
            if let Some(thunk) = take_block(state, context, endpoint) {
                let mut entry = 0;
                let (cpu, guest) = (context.cast(), memory.cast());
                if !(host.call_blocks)(executor, thunk, cpu, guest, &mut entry) {
                    return NlSliceEnd::Threw;
                }
                if let Some(end) = (*state).ended.take() {
                    return end;
                }
                if only_looked(state, context, entry)
                    && let Err(end) = guarded_step(executor, context, memory, fault)
                {
                    return end;
                }
                continue;
            }
            let entry = (*context).cpu.pc;
            if (*state).natives.find(entry).is_some() {
                (*state).fallbacks += 1;
            }
            let Some(import) = import_at(executor, entry) else {
                if let Err(end) = guarded_step(executor, context, memory, fault) {
                    return end;
                }
                continue;
            };
            if !import.handled {
                return NlSliceEnd::MissingImport;
            }
            if let Some(end) = answer(executor, context, import, thread) {
                return end;
            }
        }
    }
}

#[cfg(test)]
mod trace_tests {
    use super::*;

    fn call(address: u32, symbol: &'static str) -> NlHleCall {
        NlHleCall {
            address,
            thread_id: 0x1000_1000,
            module: NlText::from("coreinit"),
            symbol: NlText::from(symbol),
            returned: false,
        }
    }

    #[test]
    fn disabled_trace_records_nothing() {
        let mut trace = Trace::default();
        assert_eq!(trace.enter(call(0xC000_A000, "OSGetCurrentThread")), None);
        let (items, truncated) = trace.ordered();
        assert_eq!(items.count(), 0);
        assert!(!truncated);
    }

    #[test]
    fn bounded_trace_keeps_oldest_first_after_truncation() {
        let mut trace = Trace {
            enabled: true,
            ..Default::default()
        };
        for i in 0..TRACE_CAPACITY + 1 {
            let slot = trace
                .enter(call(0xC000_A000 + i as u32 * 4, "TraceCall"))
                .unwrap();
            if i < TRACE_CAPACITY {
                trace.returned(slot);
            }
        }
        let (items, truncated) = trace.ordered();
        let items: Vec<_> = items.collect();
        assert!(truncated);
        assert_eq!(items.len(), TRACE_CAPACITY);
        assert_eq!(items[0].address, 0xC000_A004);
        assert!(items[0].returned);
        assert!(!items[TRACE_CAPACITY - 1].returned);
    }
}
