use std::ffi::{CStr, c_void};

use nl_guest::NlText;
use nl_ppc::{Access, Memory};

use crate::context::{Context, HISTORY};
use crate::executor::{NATIVE_PAGE_SPAN, Natives, NlHleCall, TRACE_CAPACITY, Trace};
use crate::fault::NlFault;
use crate::interpreter;
use crate::memory::{MemoryState, NlPermissions};
use crate::memory_ffi::NlMemory;

const CODE: u32 = 0x0200_0000;
const DATA: u32 = 0x1000_0000;
const READ_WRITE: NlPermissions = NlPermissions {
    readable: true,
    writable: true,
    executable: false,
};

fn mapped(ranges: &[(u32, u32)]) -> MemoryState {
    let mut memory = MemoryState::default();
    for &(address, size) in ranges {
        memory.map(address, size, READ_WRITE, &[]).unwrap();
    }
    memory
}

fn reason(fault: NlFault) -> &'static str {
    // SAFETY: the reasons are literals.
    unsafe { CStr::from_ptr(fault.reason) }.to_str().unwrap()
}

/// Runs one instruction on registers that are zero but for those given.
fn interpret(word: u32, memory: &mut MemoryState, registers: &[(usize, u32)]) -> Outcome {
    // SAFETY: zero is a value of every field of the processor state.
    let mut context: Box<Context> = Box::new(unsafe { std::mem::zeroed() });
    context.cpu.pc = CODE;
    for &(register, value) in registers {
        context.cpu.gpr[register] = value;
    }
    let mut handle = NlMemory {
        flat_base: std::ptr::null(),
        state: memory,
    };
    // SAFETY: `Memory` is the first field of the handle.
    let guest = unsafe { &mut *(&raw mut handle).cast::<Memory>() };
    let result = interpreter::execute(&mut context.cpu, guest, memory, word, || None);
    (context, result)
}

type Outcome = (Box<Context>, Result<(), NlFault>);

unsafe extern "C-unwind" fn thunk(_cpu: *mut c_void, _memory: *mut c_void) {}

#[test]
fn an_access_may_straddle_two_pages() {
    let memory = mapped(&[(DATA, 0x2000)]);
    memory.write32(DATA + 0xFFE, 0x1122_3344, 0).unwrap();
    assert_eq!(memory.read32(DATA + 0xFFE, 0).unwrap(), 0x1122_3344);
    assert_eq!(memory.read16(DATA + 0x1000, 0).unwrap(), 0x3344);
    assert_eq!(memory.resident_bytes(), 0x2000);
}

#[test]
fn memory_that_was_never_written_reads_as_zero() {
    let memory = mapped(&[(DATA, 0x1000)]);
    assert_eq!(memory.read64(DATA + 8, 0).unwrap(), 0);
    assert_eq!(memory.resident_bytes(), 0);
}

#[test]
fn an_access_past_a_mapping_reports_where_it_was() {
    let memory = mapped(&[(DATA, 0x100)]);
    let fault = memory.read32(DATA + 0xFE, 0x44).unwrap_err();
    assert_eq!(reason(fault), "out-of-bounds guest memory access");
    assert_eq!(
        (fault.address, fault.width, fault.pc),
        (DATA + 0xFE, 4, 0x44)
    );
    let fault = memory.read8(DATA - 1, 0).unwrap_err();
    assert_eq!(reason(fault), "unmapped guest memory access");
}

#[test]
fn a_range_may_run_over_mappings_that_touch() {
    let memory = mapped(&[(DATA, 0x100), (DATA + 0x100, 0x100)]);
    memory
        .validate_range(DATA, 0x200, 0, Access::Write)
        .unwrap();
    assert!(memory.check(DATA, 0x200, 0, Access::Write, true).is_err());
}

#[test]
fn a_patch_writes_where_the_game_may_not() {
    let mut memory = MemoryState::default();
    let code = NlPermissions {
        executable: true,
        ..NlPermissions::default()
    };
    memory.map(CODE, 0x100, code, &[]).unwrap();
    let fault = memory.write32(CODE, 1, 0).unwrap_err();
    assert_eq!(reason(fault), "guest memory permission fault");
    memory.patch32(CODE, 0x4E80_0020).unwrap();
    assert_eq!(memory.fetch32(CODE).unwrap(), 0x4E80_0020);
}

#[test]
fn overlapping_mappings_are_refused() {
    let mut memory = mapped(&[(DATA, 0x100)]);
    let error = memory.map(DATA + 0xFF, 1, READ_WRITE, &[]).unwrap_err();
    assert_eq!(error.message, c"overlapping memory map");
}

#[test]
fn flat_memory_keeps_what_was_written_before() {
    let mut memory = mapped(&[(DATA, 0x1000)]);
    memory.write32(DATA + 4, 0xCAFE_F00D, 0).unwrap();
    memory.use_flat_space().unwrap();
    // SAFETY: the flat range covers the mapping.
    let byte = unsafe { *memory.flat_base().add(DATA as usize + 4) };
    assert_eq!(byte, 0xCA);
    assert_eq!(memory.read32(DATA + 4, 0).unwrap(), 0xCAFE_F00D);
    assert_eq!(memory.resident_bytes(), 0);
}

#[test]
fn a_fill_repeats_its_pattern_across_pages() {
    let memory = mapped(&[(DATA, 0x2000)]);
    memory.fill(DATA + 0xFFF, 4, &[1, 2, 3], 0).unwrap();
    assert_eq!(memory.read32(DATA + 0xFFF, 0).unwrap(), 0x0102_0301);
}

#[test]
fn a_patch_stays_when_a_block_is_registered_over_it() {
    let mut natives = Natives::default();
    natives.patch(CODE, thunk).unwrap();
    natives.register(CODE, 7, thunk);
    assert_eq!(natives.find(CODE).map(|found| found.1), Some(1));
    assert!(natives.patch(CODE, thunk).is_err());
}

#[test]
fn a_block_may_sit_at_any_address() {
    let mut natives = Natives::default();
    natives.register(CODE + 2, 3, thunk);
    natives.register(CODE + NATIVE_PAGE_SPAN, 4, thunk);
    assert_eq!(natives.find(CODE + 2).map(|found| found.1), Some(3));
    assert_eq!(
        natives.find(CODE + NATIVE_PAGE_SPAN).map(|found| found.1),
        Some(4)
    );
    assert!(natives.find(CODE).is_none());
}

#[test]
fn the_trace_keeps_the_last_calls() {
    let mut trace = Trace::default();
    trace.enabled = true;
    for address in 0..TRACE_CAPACITY as u32 + 2 {
        trace.enter(NlHleCall {
            address,
            thread_id: 0,
            module: NlText::from(""),
            symbol: NlText::from(""),
            returned: false,
        });
    }
    let (mut calls, truncated) = trace.ordered();
    assert_eq!(calls.next().map(|call| call.address), Some(2));
    assert_eq!(calls.count(), TRACE_CAPACITY - 1);
    assert!(truncated);
}

#[test]
fn the_history_keeps_the_last_instructions() {
    // SAFETY: zero is a value of every field of the processor state.
    let mut context: Box<Context> = Box::new(unsafe { std::mem::zeroed() });
    for index in 0..HISTORY as u32 + 1 {
        context.cpu.pc = index * 4;
        context.trace(index);
    }
    assert_eq!(context.history_size, HISTORY);
    assert_eq!(context.pc_history[0], HISTORY as u32 * 4);
    assert_eq!(context.cpu.instruction_count, HISTORY as u64 + 1);
}

#[test]
fn an_instruction_is_carried_out() {
    // addi r3, r4, -1
    let (context, result) = interpret(0x3864_FFFF, &mut MemoryState::default(), &[(4, 8)]);
    result.unwrap();
    assert_eq!((context.cpu.gpr[3], context.cpu.pc), (7, CODE + 4));
}

#[test]
fn a_reserved_form_is_refused_before_it_acts() {
    // lwzx with the record bit
    let (context, result) = interpret(0x7C64_282F, &mut MemoryState::default(), &[]);
    let fault = result.unwrap_err();
    assert_eq!(reason(fault), "reserved opcode-31 bit");
    assert_eq!((fault.pc, context.cpu.pc), (CODE, CODE));
}

#[test]
fn a_string_instruction_stays_inside_one_mapping() {
    let mut memory = mapped(&[(DATA, 0x100), (DATA + 0x100, 0x100)]);
    // stswi r3, r4, 8
    let (_, result) = interpret(0x7C64_45AA, &mut memory, &[(4, DATA + 0xFC)]);
    assert_eq!(
        reason(result.unwrap_err()),
        "out-of-bounds guest memory access"
    );
}
