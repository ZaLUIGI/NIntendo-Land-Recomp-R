//! Slices: budgets, stops, imports, blocks and patches.

use std::cell::Cell;
use std::ffi::c_void;

use nl_ppc::Access;

use super::harness::{CODE, IMPORT, Machine, READ_WRITE, reason};
use crate::context::Context;
use crate::executor::{self, NlHleResult, NlSliceEnd};
use crate::executor_ffi::nl_executor_is_patched;

const ADDI_R3_ONE: u32 = 0x3863_0001;
const LWZ_R4_AT_R1: u32 = 0x8081_0000;
const BRANCH_TO_SELF: u32 = 0x4800_0000;
const NATIVE: u32 = 0x1234_0000;

thread_local! {
    static PATCH_HITS: Cell<u32> = const { Cell::new(0) };
    static EXECUTOR: Cell<usize> = const { Cell::new(0) };
}

/// A block of one instruction that ends the program.
unsafe extern "C-unwind" fn native_exit(cpu: *mut c_void, _: *mut c_void) {
    // SAFETY: the executor passes its context.
    let context = unsafe { &mut *cpu.cast::<Context>() };
    context.trace(0x6000_0000);
    context.cpu.gpr[4] = 0xDEAD_BEEF;
    context.running = false;
}

unsafe extern "C-unwind" fn patched_exit(cpu: *mut c_void, _: *mut c_void) {
    PATCH_HITS.set(PATCH_HITS.get() + 1);
    // SAFETY: the executor passes its context.
    let context = unsafe { &mut *cpu.cast::<Context>() };
    context.trace(0x6000_0000);
    context.cpu.gpr[4] = 0xBEEF;
    context.running = false;
}

unsafe extern "C-unwind" fn only_counts(_: *mut c_void, _: *mut c_void) {
    PATCH_HITS.set(PATCH_HITS.get() + 1);
}

/// A block of two that hands over to whatever is patched into it.
unsafe extern "C-unwind" fn chained(cpu: *mut c_void, _: *mut c_void) {
    // SAFETY: the executor passes its context.
    let context = unsafe { &mut *cpu.cast::<Context>() };
    context.trace(0x4800_0004);
    context.cpu.pc = CODE + 4;
    let executor = EXECUTOR.get() as *const _;
    // SAFETY: the test keeps the executor that runs this block.
    if unsafe { nl_executor_is_patched(executor, context.cpu.pc) } {
        return;
    }
    context.cpu.gpr[5] = 0xDEAD_BEEF;
    context.running = false;
}

/// Counts, and goes back to its caller.
unsafe extern "C-unwind" fn counts_and_returns(cpu: *mut c_void, _: *mut c_void) {
    PATCH_HITS.set(PATCH_HITS.get() + 1);
    // SAFETY: the executor passes its context.
    let context = unsafe { &mut *cpu.cast::<Context>() };
    context.trace(0x4E80_0020);
    context.cpu.pc = context.cpu.lr;
}

/// Calls the function at `NATIVE` twice and ends the program.
unsafe extern "C-unwind" fn calls_twice(cpu: *mut c_void, memory: *mut c_void) {
    let context = cpu.cast::<Context>();
    let executor = EXECUTOR.get() as *mut _;
    for after in [CODE + 4, CODE + 8] {
        // SAFETY: the executor passes its context, and the test keeps the
        // executor that runs this block.
        unsafe {
            (*context).trace(0x4800_0001);
            (*context).cpu.lr = after;
            (*context).cpu.pc = NATIVE;
            if !executor::call(executor, context, memory, after) {
                return;
            }
        }
    }
    // SAFETY: as above.
    unsafe { (*context).running = false };
}

/// Calls itself without end.
unsafe extern "C-unwind" fn recurses(cpu: *mut c_void, memory: *mut c_void) {
    let context = cpu.cast::<Context>();
    // SAFETY: as for `calls_twice`.
    unsafe {
        (*context).trace(0x4BFF_FFFD);
        executor::call(EXECUTOR.get() as *mut _, context, memory, CODE + 4);
    }
}

fn answer(context: &mut Context) -> NlHleResult {
    context.cpu.gpr[3] = 0x1234_5678;
    NlHleResult::Return
}

fn leave(context: &mut Context) -> NlHleResult {
    context.cpu.gpr[3] = 0x55;
    NlHleResult::Exit
}

fn stop_running(context: &mut Context) -> NlHleResult {
    context.running = false;
    NlHleResult::Return
}

#[test]
fn the_budget_ends_a_slice_and_the_history_keeps_the_newest() {
    let mut machine = Machine::new(&[ADDI_R3_ONE; 40]);
    let stop = machine.run(40);
    assert_eq!(stop.end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.instruction_count, cpu.gpr[3]), (40, 40));
    let newest: Vec<u32> = (8..40).map(|index| CODE + index * 4).collect();
    assert_eq!(machine.history(), newest);
}

#[test]
fn a_refused_instruction_is_counted_and_traced_once() {
    let words = [
        0x0000_0000,
        // An unknown opcode-19 form, an unknown special register, a count
        // register branch that decrements.
        0x4C00_0000,
        0x7CCA_02A6,
        0x4C00_0420,
    ];
    for word in words {
        let mut machine = Machine::new(&[word]);
        machine.context.cpu.ctr = 7;
        let stop = machine.run(10);
        assert_eq!(stop.end, NlSliceEnd::Fault, "{word:#010x}");
        let fault = stop.fault.unwrap();
        assert_eq!(
            (fault.pc, fault.address, fault.width, fault.access),
            (CODE, CODE, 4, Access::Execute as u32),
            "{word:#010x}: {}",
            reason(&fault)
        );
        let context = &machine.context;
        assert_eq!(context.current_instruction.word, word);
        assert_eq!((context.cpu.instruction_count, context.cpu.ctr), (1, 7));
        assert_eq!(machine.history(), [CODE]);
    }
}

#[test]
fn a_stwu_without_a_base_changes_nothing() {
    let mut machine = Machine::new(&[0x9400_0000]);
    machine.map(0, 4, READ_WRITE);
    machine.set_word(0, 0x1122_3344);
    machine.context.cpu.gpr[0] = 0xAABB_CCDD;
    assert!(machine.run(10).fault.is_some());
    assert_eq!(machine.context.cpu.gpr[0], 0xAABB_CCDD);
    assert_eq!(machine.word(0), 0x1122_3344);
    assert_eq!(machine.context.cpu.instruction_count, 1);
    assert_eq!(machine.history(), [CODE]);
}

#[test]
fn a_fetch_from_data_is_neither_counted_nor_traced() {
    let mut machine = Machine::new(&[]);
    machine.context.cpu.pc = 0x1000_0000;
    let stop = machine.run(10);
    assert_eq!(stop.end, NlSliceEnd::Fault);
    let fault = stop.fault.unwrap();
    assert_eq!(
        (fault.address, fault.width, fault.access),
        (0x1000_0000, 4, Access::Execute as u32)
    );
    assert!(!machine.context.current_instruction.present);
    assert_eq!(machine.context.cpu.instruction_count, 0);
    assert!(machine.history().is_empty());
}

#[test]
fn a_refused_load_keeps_the_instruction_that_asked() {
    let mut machine = Machine::new(&[LWZ_R4_AT_R1]);
    machine.context.cpu.gpr[1] = 0x2000_0000;
    let stop = machine.run(10);
    let fault = stop.fault.expect("the load is refused");
    assert_eq!(
        (fault.address, fault.width, fault.access),
        (0x2000_0000, 4, Access::Read as u32)
    );
    assert_eq!(machine.context.current_instruction.word, LWZ_R4_AT_R1);
    assert_eq!(machine.context.cpu.instruction_count, 1);
    assert_eq!(machine.history(), [CODE]);
}

#[test]
fn a_branch_moved_to_an_odd_address_is_refused_where_it_stands() {
    let mut machine = Machine::new(&[0x4800_0001]);
    machine.move_branch(CODE, CODE + 2);
    machine.context.cpu.lr = 0xCAFE_BABE;
    let stop = machine.run(10);
    let fault = stop.fault.expect("the target is refused");
    assert_eq!(
        (fault.address, fault.width, fault.access),
        (CODE + 2, 4, Access::Execute as u32)
    );
    let cpu = &machine.context.cpu;
    assert_eq!(
        (cpu.pc, cpu.lr, cpu.instruction_count),
        (CODE, 0xCAFE_BABE, 1)
    );
    assert_eq!(machine.history(), [CODE]);
}

#[test]
fn an_import_without_a_handler_stops_with_its_arguments() {
    let mut machine = Machine::new(&[0, 0x4800_0001]);
    machine.move_branch(CODE + 4, IMPORT);
    machine.import(IMPORT, None);
    machine.context.cpu.pc = CODE + 4;
    let arguments: [u32; 8] = std::array::from_fn(|index| 0x10 + index as u32);
    machine.context.cpu.gpr[3..11].copy_from_slice(&arguments);
    assert_eq!(machine.run(10).end, NlSliceEnd::MissingImport);
    let cpu = &machine.context.cpu;
    assert_eq!(
        (cpu.pc, cpu.lr, cpu.instruction_count),
        (IMPORT, CODE + 8, 1)
    );
    assert_eq!(cpu.gpr[3..11], arguments);
}

#[test]
fn a_handled_import_returns_through_the_link_register_untraced() {
    let mut machine = Machine::new(&[BRANCH_TO_SELF]);
    machine.import(IMPORT, Some(answer));
    machine.context.cpu.pc = IMPORT;
    machine.context.cpu.lr = CODE;
    assert_eq!(machine.run(1).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.gpr[3], cpu.pc), (0x1234_5678, CODE));
    assert_eq!(machine.history(), [CODE]);
}

#[test]
fn a_handler_that_ends_the_program_stays_on_its_import() {
    for handler in [leave, stop_running] {
        let mut machine = Machine::new(&[]);
        machine.import(IMPORT, Some(handler));
        machine.context.cpu.pc = IMPORT;
        machine.context.cpu.lr = CODE;
        assert_eq!(machine.run(10).end, NlSliceEnd::Exit);
        let cpu = &machine.context.cpu;
        assert_eq!((cpu.pc, cpu.instruction_count), (IMPORT, 0));
        assert!(!machine.context.running);
    }
}

#[test]
fn a_handler_that_waits_stays_on_its_import() {
    let mut machine = Machine::new(&[]);
    machine.import(IMPORT, Some(|_| NlHleResult::Reschedule));
    machine.context.cpu.pc = IMPORT;
    machine.context.cpu.lr = CODE;
    assert_eq!(machine.run(1).end, NlSliceEnd::Reschedule);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.pc, cpu.lr, cpu.instruction_count), (IMPORT, CODE, 0));
}

#[test]
fn an_import_comes_before_a_block() {
    let mut machine = Machine::new(&[]);
    machine.import(IMPORT, None);
    machine.register_native(IMPORT, 1, native_exit);
    machine.context.cpu.pc = IMPORT;
    assert_eq!(machine.run(10).end, NlSliceEnd::MissingImport);
    assert_eq!(machine.context.cpu.gpr[4], 0);
    assert_eq!(machine.context.cpu.instruction_count, 0);
}

#[test]
fn a_block_runs_without_a_fetch_and_is_counted() {
    let mut machine = Machine::new(&[]);
    machine.register_native(NATIVE, 1, native_exit);
    assert_eq!(machine.counts(), (0, 0));
    for runs in 1..=2 {
        machine.context.cpu.pc = NATIVE;
        machine.context.running = true;
        assert_eq!(machine.run(10).end, NlSliceEnd::Exit);
        assert_eq!(machine.counts(), (runs, 0));
    }
    assert_eq!(machine.context.cpu.gpr[4], 0xDEAD_BEEF);
    assert_eq!(machine.history(), [NATIVE, NATIVE]);
}

#[test]
fn a_block_longer_than_the_budget_is_interpreted() {
    let mut machine = Machine::new(&[ADDI_R3_ONE]);
    machine.register_native(CODE, 2, native_exit);
    assert_eq!(machine.run(1).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.gpr[3], cpu.gpr[4], cpu.instruction_count), (1, 0, 1));
    assert_eq!(machine.counts(), (0, 1));
}

#[test]
fn a_block_yields_to_a_patch_inside_it() {
    let mut machine = Machine::new(&[0x4800_0004, 0x6000_0000]);
    EXECUTOR.set(machine.executor() as usize);
    PATCH_HITS.set(0);
    machine.register_native(CODE, 1, chained);
    machine.register_patch(CODE + 4, patched_exit);
    assert_eq!(machine.run(10).end, NlSliceEnd::Exit);
    let cpu = &machine.context.cpu;
    assert_eq!(PATCH_HITS.get(), 1);
    assert_eq!((cpu.gpr[4], cpu.gpr[5]), (0xBEEF, 0));
    assert_eq!(cpu.instruction_count, 2);
}

#[test]
fn a_call_comes_back_to_its_caller() {
    let mut machine = Machine::new(&[]);
    EXECUTOR.set(machine.executor() as usize);
    PATCH_HITS.set(0);
    machine.register_native(CODE, 1, calls_twice);
    machine.register_native(NATIVE, 1, counts_and_returns);
    assert_eq!(machine.run(10).end, NlSliceEnd::Exit);
    let cpu = &machine.context.cpu;
    assert_eq!((PATCH_HITS.get(), cpu.pc), (2, CODE + 8));
    assert_eq!(cpu.instruction_count, 4);
}

/// As `calls_twice`, with an import.
unsafe extern "C-unwind" fn calls_import(cpu: *mut c_void, memory: *mut c_void) {
    PATCH_HITS.set(PATCH_HITS.get() + 1);
    let context = cpu.cast::<Context>();
    // SAFETY: as for `calls_twice`.
    unsafe {
        (*context).trace(0x4800_0001);
        (*context).cpu.lr = CODE + 4;
        (*context).cpu.pc = IMPORT;
        if executor::call(EXECUTOR.get() as *mut _, context, memory, CODE + 4) {
            (*context).cpu.gpr[4] = 0xBEEF;
        }
    }
}

fn machine_calling(handler: super::harness::Handler) -> Machine {
    let mut machine = Machine::new(&[0, BRANCH_TO_SELF]);
    EXECUTOR.set(machine.executor() as usize);
    PATCH_HITS.set(0);
    machine.register_native(CODE, 1, calls_import);
    machine.import(IMPORT, Some(handler));
    machine
}

#[test]
fn an_import_comes_back_to_the_block_that_called_it() {
    let mut machine = machine_calling(answer);
    assert_eq!(machine.run(2).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.gpr[3], cpu.gpr[4]), (0x1234_5678, 0xBEEF));
    assert_eq!((cpu.pc, cpu.instruction_count), (CODE + 4, 2));
    assert_eq!(PATCH_HITS.get(), 1);
}

#[test]
fn an_import_waits_for_the_next_slice_when_the_time_is_up() {
    let mut machine = machine_calling(answer);
    assert_eq!(machine.run(1).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.pc, cpu.gpr[3], cpu.gpr[4]), (IMPORT, 0, 0));
}

#[test]
fn a_handler_ends_the_slice_from_inside_a_block() {
    let ends: [(super::harness::Handler, _); 3] = [
        (|_| NlHleResult::Reschedule, NlSliceEnd::Reschedule),
        (|_| NlHleResult::Threw, NlSliceEnd::Threw),
        (leave, NlSliceEnd::Exit),
    ];
    for (handler, end) in ends {
        let mut machine = machine_calling(handler);
        assert_eq!(machine.run(10).end, end);
        let cpu = &machine.context.cpu;
        assert_eq!((cpu.pc, cpu.gpr[4], cpu.instruction_count), (IMPORT, 0, 1));
    }
}

/// A waiting handler may already have sent the thread back to its caller.
#[test]
fn a_block_does_not_go_on_for_a_thread_that_waits() {
    let mut machine = machine_calling(|context| {
        context.cpu.pc = context.cpu.lr;
        NlHleResult::Reschedule
    });
    assert_eq!(machine.run(10).end, NlSliceEnd::Reschedule);
    let cpu = &machine.context.cpu;
    assert_eq!((cpu.pc, cpu.gpr[4]), (CODE + 4, 0));
}

#[test]
fn a_patched_function_runs_at_every_call() {
    let mut machine = Machine::new(&[]);
    EXECUTOR.set(machine.executor() as usize);
    PATCH_HITS.set(0);
    machine.register_native(CODE, 1, calls_twice);
    machine.register_patch(NATIVE, counts_and_returns);
    assert_eq!(machine.run(10).end, NlSliceEnd::Exit);
    assert_eq!(PATCH_HITS.get(), 2);
}

#[test]
fn a_call_ends_with_the_time_slice() {
    let mut machine = Machine::new(&[]);
    EXECUTOR.set(machine.executor() as usize);
    PATCH_HITS.set(0);
    machine.register_native(CODE, 1, calls_twice);
    machine.register_native(NATIVE, 1, counts_and_returns);
    assert_eq!(machine.run(1).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((PATCH_HITS.get(), cpu.pc), (0, NATIVE));
}

#[test]
fn endless_recursion_ends_with_the_time_slice() {
    let mut machine = Machine::new(&[]);
    EXECUTOR.set(machine.executor() as usize);
    machine.register_native(CODE, 1, recurses);
    assert_eq!(machine.run(1_000_000).end, NlSliceEnd::Quantum);
    assert_eq!(machine.context.cpu.instruction_count, 1_000_000);
}

#[test]
fn a_patch_that_only_looks_runs_before_its_instruction() {
    let mut machine = Machine::new(&[ADDI_R3_ONE]);
    PATCH_HITS.set(0);
    machine.register_patch(CODE, only_counts);
    assert_eq!(machine.run(1).end, NlSliceEnd::Quantum);
    let cpu = &machine.context.cpu;
    assert_eq!((PATCH_HITS.get(), cpu.gpr[3], cpu.pc), (1, 1, CODE + 4));
}
