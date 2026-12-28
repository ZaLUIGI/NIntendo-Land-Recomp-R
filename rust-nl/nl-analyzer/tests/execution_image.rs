mod common;

use common::words;
use nl_analyzer::{
    ExecutionImage, FileInfo, ImportModule, Relocation, RelocationKind, RpxImage, SHF_ALLOC,
    SHF_EXEC, SHF_WRITE, SHT_NOBITS, SHT_PROGBITS, SHT_RPL_IMPORTS, SHT_STRTAB, Section, Symbol,
    make_execution_image,
};
use nl_machine::Context;

const CODE: u32 = 0x0200_0000;
const DATA: u32 = 0x1000_0000;
const BSS: u32 = 0x1000_0100;
const TARGET: u32 = 0x1234_8000;
const IMPORT: u32 = 0xC000_9BC8;
const DATA_IMPORT: u32 = 0xC000_A900;
const STACK_BASE: u32 = 0x4FEF_F000;
const STACK_TOP: u32 = 0x5000_0000;

fn section(index: u32, kind: u32, flags: u32, address: u32, size: u32, data: Vec<u8>) -> Section {
    Section {
        index,
        kind,
        flags,
        address,
        decompressed_size: size,
        data,
        ..Section::default()
    }
}

fn symbol(index: u32, name: &str, value: u32, info: u8) -> Symbol {
    Symbol {
        index,
        name: name.into(),
        value,
        size: 4,
        info,
        ..Symbol::default()
    }
}

fn relocation(section: u32, source: u32, kind: RelocationKind, target: u32) -> Relocation {
    Relocation {
        source_section_index: section,
        source_address: source,
        kind,
        symbol_index: 1,
        addend: 0,
        target_address: Some(target),
    }
}

fn make_rpx() -> RpxImage {
    let data_import = [0, 0, 0x1234_5678, 0];
    let sections = vec![
        section(
            0,
            SHT_PROGBITS,
            SHF_ALLOC | SHF_EXEC,
            CODE,
            12,
            words(&[0x4800_0000, 0x4800_0000, 0x6000_0000]),
        ),
        section(
            1,
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE,
            DATA,
            12,
            vec![0; 12],
        ),
        section(2, SHT_NOBITS, SHF_ALLOC | SHF_WRITE, BSS, 32, vec![0xFF]),
        // These overlap mapped sections, so they are seen to be left out.
        section(3, SHT_PROGBITS, 0, DATA, 4, vec![0xFF; 4]),
        section(4, SHT_STRTAB, SHF_ALLOC, DATA, 4, vec![0xFF; 4]),
        section(5, SHT_PROGBITS, SHF_ALLOC, DATA, 0, vec![0xFF]),
        section(
            6,
            SHT_RPL_IMPORTS,
            SHF_ALLOC,
            DATA_IMPORT,
            16,
            words(&data_import),
        ),
    ];
    let absolute = |at, kind| relocation(1, at, kind, TARGET);
    RpxImage {
        entry_point: CODE,
        sections,
        file_info: Some(FileInfo {
            sda_base: 0x104E_22E0,
            sda2_base: 0x1008_0000,
            core_stack_size: 0x0010_1000,
            ..FileInfo::default()
        }),
        symbols: vec![
            Symbol::default(),
            symbol(1, "OSGetCurrentThread", IMPORT, 0x12),
            symbol(2, "NotAFunction", IMPORT + 4, 0x11),
            symbol(3, "MEMAllocFromDefaultHeap", DATA_IMPORT + 8, 0x11),
        ],
        imports: vec![ImportModule {
            name: b"coreinit".to_vec(),
            function_symbols: vec![0, 1, 2],
            data_symbols: vec![3],
        }],
        relocations: vec![
            absolute(DATA, RelocationKind::Addr32),
            absolute(DATA + 4, RelocationKind::Addr16Lo),
            absolute(DATA + 6, RelocationKind::Addr16Hi),
            absolute(DATA + 8, RelocationKind::Addr16Ha),
            relocation(0, CODE + 4, RelocationKind::Rel24, IMPORT),
            relocation(0, CODE, RelocationKind::Rel24, CODE - 4),
        ],
        ..RpxImage::default()
    }
}

fn build() -> ExecutionImage {
    make_execution_image(&make_rpx()).unwrap()
}

/// Lays out the sample after a change and expects the refusal to say `expected`.
fn assert_refused(change: impl FnOnce(&mut RpxImage), expected: &str) {
    let mut rpx = make_rpx();
    change(&mut rpx);
    let error = match make_execution_image(&rpx) {
        Ok(_) => panic!("laid out: {expected}"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains(expected), "{error}");
}

fn exit_slot(image: &ExecutionImage) -> u32 {
    let slot = image
        .imports
        .iter()
        .find(|(_, target)| target.symbol == b"OSExitThread");
    let (&address, target) = slot.unwrap();
    assert_eq!(target.module, b"coreinit");
    address
}

#[test]
fn absolute_relocations_are_written() {
    let memory = build().memory;
    assert_eq!(memory.read32(DATA, 0).unwrap(), TARGET);
    assert_eq!(memory.read16(DATA + 4, 0).unwrap(), 0x8000);
    assert_eq!(memory.read16(DATA + 6, 0).unwrap(), 0x1234);
    assert_eq!(memory.read16(DATA + 8, 0).unwrap(), 0x1235);
}

#[test]
fn relocated_branches_are_overridden_and_left_encoded() {
    let image = build();
    assert_eq!(image.branch_overrides[&(CODE + 4)], IMPORT);
    assert_eq!(image.branch_overrides[&CODE], CODE - 4);
    assert_eq!(image.memory.fetch32(CODE).unwrap(), 0x4800_0000);
    assert_eq!(image.memory.fetch32(CODE + 4).unwrap(), 0x4800_0000);
}

#[test]
fn only_function_symbols_become_function_imports() {
    let image = build();
    assert_eq!(image.imports.len(), 3);
    assert_eq!(image.imports[&IMPORT].module, b"coreinit");
    assert_eq!(image.imports[&IMPORT].symbol, b"OSGetCurrentThread");
}

#[test]
fn a_missing_exit_thread_import_gets_its_own_slot() {
    let image = build();
    let slot = exit_slot(&image);
    assert!(slot > DATA_IMPORT + 8);
    assert!(slot.is_multiple_of(4));
    assert!(image.memory.read32(slot, 0).is_err());
}

#[test]
fn an_imported_exit_thread_is_kept() {
    let mut rpx = make_rpx();
    rpx.symbols
        .push(symbol(4, "OSExitThread", IMPORT + 8, 0x12));
    rpx.imports[0].function_symbols.push(4);
    let image = make_execution_image(&rpx).unwrap();
    assert_eq!(image.imports.len(), 3);
    assert_eq!(exit_slot(&image), IMPORT + 8);
}

#[test]
fn a_data_import_slot_points_at_itself_and_stays_writable() {
    let image = build();
    let slot = DATA_IMPORT + 8;
    assert_eq!(image.imports[&slot].symbol, b"MEMAllocFromDefaultHeap");
    assert_eq!(image.memory.read32(slot, 0).unwrap(), slot);
    image.memory.write32(slot, 0xCAFE_BABE, 0).unwrap();
    assert_eq!(image.memory.read32(slot, 0).unwrap(), 0xCAFE_BABE);
}

#[test]
fn reserved_sections_are_zero() {
    let memory = build().memory;
    assert_eq!(memory.read64(BSS, 0).unwrap(), 0);
    assert_eq!(memory.read64(BSS + 24, 0).unwrap(), 0);
}

#[test]
fn the_stack_is_at_a_fixed_place_and_writable() {
    let image = build();
    assert_eq!(image.entry_point, CODE);
    assert_eq!((image.stack_base, image.stack_top), (STACK_BASE, STACK_TOP));
    image.memory.write32(STACK_TOP - 4, 0xCAFE_BABE, 0).unwrap();
    assert_eq!(image.memory.read32(STACK_TOP - 4, 0).unwrap(), 0xCAFE_BABE);
}

#[test]
fn code_is_read_only_and_data_is_not_executable() {
    let memory = build().memory;
    assert!(memory.write32(CODE + 8, 0, 0).is_err());
    assert!(memory.fetch32(DATA).is_err());
}

#[test]
fn a_processor_is_reset_and_given_the_abi_registers() {
    // SAFETY: all zeros is a valid processor state, with no executor.
    let mut context: Box<Context> = Box::new(unsafe { std::mem::zeroed() });
    context.cpu.gpr = [u32::MAX; 32];
    context.cpu.fpr = [[1; 2]; 32];
    context.cpu.pc = u32::MAX;
    context.cpu.reservation_valid = true;
    build().initialize_cpu(&mut context);
    let cpu = &context.cpu;
    let mut registers = [0; 32];
    registers[1] = STACK_TOP - 0x20;
    registers[2] = 0x1008_0000;
    registers[13] = 0x104E_22E0;
    assert_eq!(cpu.pc, CODE);
    assert_eq!(cpu.gpr, registers);
    assert_eq!(cpu.fpr, [[0; 2]; 32]);
    assert_eq!(cpu.reservation_address, u32::MAX);
    assert_eq!(cpu.fpscr, 4);
    assert!(!cpu.reservation_valid);
    assert!(context.running);
}

#[test]
fn loader_patches_ignore_write_permission() {
    let mut rpx = make_rpx();
    rpx.relocations[0].source_section_index = 0;
    rpx.relocations[0].source_address = CODE + 8;
    let image = make_execution_image(&rpx).unwrap();
    assert_eq!(image.memory.fetch32(CODE + 8).unwrap(), TARGET);
}

#[test]
fn file_info_is_required() {
    assert_refused(|rpx| rpx.file_info = None, "file-info");
}

#[test]
fn a_bad_stack_size_is_refused() {
    for size in [0, 0x1001, STACK_TOP + 0x1000] {
        assert_refused(
            |rpx| rpx.file_info.as_mut().unwrap().core_stack_size = size,
            "stack",
        );
    }
}

#[test]
fn a_section_over_the_stack_or_another_is_refused() {
    let flags = SHF_ALLOC | SHF_WRITE;
    for (address, size) in [(STACK_BASE, 0x1000), (DATA + 8, 8)] {
        let extra = section(6, SHT_NOBITS, flags, address, size, Vec::new());
        assert_refused(|rpx| rpx.sections.push(extra), "overlap");
    }
}

#[test]
fn a_section_that_wraps_the_address_space_is_refused() {
    let extra = section(6, SHT_NOBITS, SHF_ALLOC, 0xFFFF_FFF0, 0x20, Vec::new());
    assert_refused(|rpx| rpx.sections.push(extra), "wrap");
}

#[test]
fn initial_data_must_fill_its_section() {
    assert_refused(|rpx| rpx.sections[1].decompressed_size = 8, "initial");
    assert_refused(|rpx| rpx.sections[1].data.truncate(11), "PROGBITS");
}

#[test]
fn a_repeated_relocation_source_is_refused() {
    assert_refused(
        |rpx| rpx.relocations.push(rpx.relocations[0]),
        "duplicate relocation",
    );
}

#[test]
fn an_unaligned_branch_relocation_is_refused() {
    assert_refused(
        |rpx| rpx.relocations[4].source_address = CODE + 2,
        "aligned",
    );
    assert_refused(
        |rpx| rpx.relocations[4].target_address = Some(IMPORT + 2),
        "target",
    );
}

#[test]
fn a_branch_relocation_needs_a_branch() {
    assert_refused(|rpx| rpx.sections[0].data[4] = 0x60, "direct branch");
}

#[test]
fn a_relocation_without_a_target_is_refused() {
    assert_refused(|rpx| rpx.relocations[0].target_address = None, "target");
}

#[test]
fn a_relocation_outside_its_section_is_refused() {
    for address in [0x2000_0000, CODE + 8, STACK_BASE, DATA + 10] {
        assert_refused(
            |rpx| rpx.relocations[0].source_address = address,
            "source section",
        );
    }
}

#[test]
fn a_relocation_needs_a_mapped_source_section() {
    for index in [99, 3] {
        assert_refused(
            |rpx| rpx.relocations[0].source_section_index = index,
            "source section",
        );
    }
}

#[test]
fn a_repeated_import_address_is_refused() {
    assert_refused(
        |rpx| {
            rpx.symbols.push(symbol(4, "Duplicate", IMPORT, 0x12));
            rpx.imports.push(ImportModule {
                name: b"other".to_vec(),
                function_symbols: vec![4],
                data_symbols: Vec::new(),
            });
        },
        "duplicate import",
    );
}
