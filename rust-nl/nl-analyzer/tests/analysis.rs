mod common;

use std::collections::BTreeSet;

use common::*;
use nl_analyzer::{
    Analysis, DiscoveryReason, Function, Relocation, RelocationKind, RpxImage, SHF_ALLOC, SHF_EXEC,
    SHT_PROGBITS, Section, TransferKind, UnresolvedCategory, analyze,
};

const BLR: u32 = 0x4E80_0020;
const NOP: u32 = 0x6000_0000;
const DATA: u32 = 0x02FF_FFF0;

fn set(addresses: &[u32]) -> BTreeSet<u32> {
    addresses.iter().copied().collect()
}

fn section(flags: u32, address: u32, data: Vec<u8>) -> Section {
    Section {
        kind: SHT_PROGBITS,
        flags,
        address,
        data,
        ..Section::default()
    }
}

/// A program of the given code at the entry point.
fn program(code: &[u32]) -> RpxImage {
    RpxImage {
        entry_point: ENTRY,
        sections: vec![section(SHF_ALLOC | SHF_EXEC, ENTRY, words(code))],
        ..RpxImage::default()
    }
}

fn add_target(image: &mut RpxImage, target: u32) {
    image.relocations.push(Relocation {
        source_section_index: 0,
        source_address: 0,
        kind: RelocationKind::Addr32,
        symbol_index: 0,
        addend: 0,
        target_address: Some(target),
    });
}

/// A `bctr` through a table in data.
fn table_program(branches: [u32; 2], table: &[u32]) -> RpxImage {
    let mut image = program(&[
        0x3D80_0300, // lis r12, 0x0300
        0x398C_FFF0, // addi r12, r12, -0x10
        0x7D8C_182E, // lwzx r12, r12, r3
        0x7D89_03A6, // mtctr r12
        branches[0],
        branches[1],
        NOP,
        NOP,
        BLR,
        BLR,
    ]);
    image.sections.push(section(SHF_ALLOC, DATA, words(table)));
    image
}

fn plain_table() -> RpxImage {
    table_program([0x4E80_0420, NOP], &[ENTRY + 0x20, ENTRY + 0x24, 0])
}

fn ranges(function: &Function) -> Vec<(u32, u32, u32)> {
    function
        .basic_blocks
        .iter()
        .map(|block| (block.start, block.end, block.instruction_count))
        .collect()
}

fn transfers(function: &Function) -> Vec<(u32, TransferKind)> {
    function
        .dynamic_transfers
        .iter()
        .map(|transfer| (transfer.address, transfer.kind))
        .collect()
}

fn assert_unresolved(analysis: &Analysis, category: UnresolvedCategory, reason: &str, at: u32) {
    assert_eq!(analysis.unresolved.len(), 1);
    let record = &analysis.unresolved[0];
    assert_eq!(
        (record.address, record.category, record.reason),
        (at, category, reason)
    );
}

#[test]
fn a_call_splits_the_program_into_caller_and_callee() {
    let analysis = analyze(&load(&build_rpx()));
    assert_eq!(analysis.functions.len(), 2);
    let entry = &analysis.functions[&ENTRY];
    assert_eq!((entry.start, entry.end), (ENTRY, ENTRY + 0x10));
    assert_eq!(entry.instruction_count, 4);
    assert!(entry.callers.is_empty());
    assert_eq!(entry.callees, set(&[ENTRY + 0x10, 0xC000_1000]));
    let reasons = BTreeSet::from([DiscoveryReason::EntryPoint]);
    assert_eq!(entry.discovery_reasons, reasons);
    assert_eq!(transfers(entry), [(ENTRY + 0xC, TransferKind::Return)]);
    let blocks: Vec<_> = (0..4)
        .map(|i| (ENTRY + i * 4, ENTRY + i * 4 + 4, 1))
        .collect();
    assert_eq!(ranges(entry), blocks);

    let callee = &analysis.functions[&(ENTRY + 0x10)];
    assert_eq!((callee.start, callee.end), (ENTRY + 0x10, ENTRY + 0x18));
    assert_eq!(callee.instruction_count, 2);
    assert_eq!(callee.callers, set(&[ENTRY]));
    assert!(callee.callees.is_empty());
    let reasons = BTreeSet::from([DiscoveryReason::DirectCall, DiscoveryReason::Relocation]);
    assert_eq!(callee.discovery_reasons, reasons);
    assert_eq!(
        transfers(callee),
        [
            (ENTRY + 0x10, TransferKind::IndirectCall),
            (ENTRY + 0x14, TransferKind::Return)
        ]
    );
    assert_eq!(
        ranges(callee),
        [
            (ENTRY + 0x10, ENTRY + 0x14, 1),
            (ENTRY + 0x14, ENTRY + 0x18, 1)
        ]
    );
    assert!(entry.jump_table_targets.is_empty() && callee.jump_table_targets.is_empty());
    assert!(analysis.unresolved.is_empty());
    assert!(!analysis.functions.contains_key(&0xC000_1000));
}

#[test]
fn a_jump_table_in_data_is_followed() {
    let analysis = analyze(&plain_table());
    let function = &analysis.functions[&ENTRY];
    assert_eq!(
        function.jump_table_targets,
        set(&[ENTRY + 0x20, ENTRY + 0x24])
    );
    assert_eq!(function.instruction_count, 7);
    assert_eq!(function.dynamic_transfers.len(), 3);
    assert_eq!(
        transfers(function)[0],
        (ENTRY + 0x10, TransferKind::JumpTable)
    );
    assert!(analysis.unresolved.is_empty());
    assert_eq!(
        ranges(function),
        [
            (ENTRY, ENTRY + 0x14, 5),
            (ENTRY + 0x20, ENTRY + 0x24, 1),
            (ENTRY + 0x24, ENTRY + 0x28, 1)
        ]
    );
}

#[test]
fn a_conditional_bctr_also_falls_through() {
    let table = [ENTRY + 0x20, ENTRY + 0x24, 0];
    let analysis = analyze(&table_program([0x4C82_0420, 0x4180_0008], &table));
    let function = &analysis.functions[&ENTRY];
    assert_eq!(
        function.jump_table_targets,
        set(&[ENTRY + 0x20, ENTRY + 0x24])
    );
    assert_eq!(function.instruction_count, 10);
    assert!(analysis.unresolved.is_empty());
    let starts = [0x14, 0x18, 0x1C, 0x20, 0x24];
    let mut expected = vec![(ENTRY, ENTRY + 0x14, 5)];
    expected.extend(starts.map(|at| (ENTRY + at, ENTRY + at + 4, 1)));
    assert_eq!(ranges(function), expected);
}

#[test]
fn a_bctr_without_a_table_is_unresolved() {
    let analysis = analyze(&program(&[0x4E80_0420]));
    let reason = "jump table base not recovered";
    assert_unresolved(&analysis, UnresolvedCategory::IndirectBranch, reason, ENTRY);
}

#[test]
fn conditional_returns_fall_through() {
    let analysis = analyze(&program(&[0x4C82_0020, 0x4D82_0020, BLR]));
    let function = &analysis.functions[&ENTRY];
    assert_eq!(function.instruction_count, 3);
    assert_eq!(function.dynamic_transfers.len(), 3);
    assert!(analysis.unresolved.is_empty());
}

fn boundary_program(table: &[u32]) -> RpxImage {
    let mut image = plain_table();
    image.sections[0].data.extend(words(&[BLR]));
    image.sections[1].data = words(table);
    add_target(&mut image, ENTRY + 0x24);
    image
}

#[test]
fn a_jump_table_stops_at_the_next_function() {
    let table = [ENTRY + 0x20, ENTRY + 0x28, ENTRY + 0x1C, 0];
    let analysis = analyze(&boundary_program(&table));
    let source = &analysis.functions[&ENTRY];
    let neighbor = &analysis.functions[&(ENTRY + 0x24)];
    assert_eq!(source.jump_table_targets, set(&[ENTRY + 0x20]));
    assert_eq!(source.instruction_count, 6);
    assert!(source.end <= neighbor.start);
    let reason = "jump table target outside root-owned interval";
    let category = UnresolvedCategory::FunctionBoundary;
    assert_unresolved(&analysis, category, reason, ENTRY + 0x10);
}

#[test]
fn a_table_that_starts_outside_the_function_is_not_followed() {
    let analysis = analyze(&boundary_program(&[ENTRY + 0x28, ENTRY + 0x1C, 0]));
    let source = &analysis.functions[&ENTRY];
    assert!(source.jump_table_targets.is_empty());
    assert!(source.dynamic_transfers.is_empty());
    assert_eq!(source.instruction_count, 5);
    let reason = "jump table target outside root-owned interval";
    let category = UnresolvedCategory::FunctionBoundary;
    assert_unresolved(&analysis, category, reason, ENTRY + 0x10);
}

#[test]
fn a_function_found_late_shortens_the_one_before() {
    let mut image = program(&[NOP, NOP, BLR, BLR, 0x4BFF_FFF5, BLR]);
    add_target(&mut image, ENTRY + 0x10);
    let analysis = analyze(&image);
    assert_eq!(analysis.functions.len(), 3);
    let early = &analysis.functions[&ENTRY];
    let split = &analysis.functions[&(ENTRY + 4)];
    let late = &analysis.functions[&(ENTRY + 0x10)];
    assert_eq!((early.instruction_count, early.end), (1, split.start));
    assert_eq!(split.instruction_count, 2);
    let reasons = BTreeSet::from([DiscoveryReason::DirectCall]);
    assert_eq!(split.discovery_reasons, reasons);
    assert_eq!(late.callees, set(&[split.start]));
    assert_eq!(split.callers, set(&[late.start]));
    assert!(split.end <= late.start);
}

#[test]
fn an_inline_branch_table_is_discovered() {
    let analysis = analyze(&program(&[
        0x7C09_03A6, // mtctr r0
        0x4E80_0420, // bctr
        0x4800_000C,
        0x4800_0008,
        0x4800_0004,
        BLR,
    ]));
    for entry in [ENTRY + 8, ENTRY + 0xC, ENTRY + 0x10] {
        let reasons = &analysis.functions[&entry].discovery_reasons;
        assert!(reasons.contains(&DiscoveryReason::BranchTable));
    }
    assert!(analysis.unresolved.is_empty());
}

#[test]
fn a_branch_out_of_a_function_starts_another() {
    let mut image = program(&[0x4800_0008, 0x4800_0008, NOP, BLR]);
    add_target(&mut image, ENTRY + 4);
    add_target(&mut image, ENTRY + 8);
    let analysis = analyze(&image);
    assert_eq!(analysis.functions.len(), 4);
    let [first, neighbor, last, found] =
        [0, 4, 8, 0xC].map(|at| &analysis.functions[&(ENTRY + at)]);
    assert_eq!((first.instruction_count, first.end), (1, neighbor.start));
    assert_eq!((neighbor.instruction_count, neighbor.end), (1, last.start));
    assert_eq!((last.instruction_count, last.end), (1, ENTRY + 0xC));
    let reasons = BTreeSet::from([DiscoveryReason::DirectBranch]);
    assert_eq!(found.discovery_reasons, reasons);
    assert_eq!((found.instruction_count, found.end), (1, ENTRY + 0x10));
    assert_eq!(first.callees, set(&[last.start]));
    assert_eq!(last.callers, set(&[first.start]));
    assert!(analysis.unresolved.is_empty());
}
