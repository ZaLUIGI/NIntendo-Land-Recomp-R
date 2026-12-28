#[path = "../../nl-analyzer/tests/common/mod.rs"]
mod common;

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use common::{ENTRY, TempDir, load, words};
use nl_analyzer::{
    Analysis, BasicBlock, DEFAULT_PROFILE, Function, GameConfig, Relocation, RelocationKind,
    RpxImage, SHF_ALLOC, SHF_EXEC, SHT_PROGBITS, Section, Target, parse_game_config,
};
use nl_tools::generator::{NATIVE_HOOKS, ProjectSummary, generate_native_project};

fn profile() -> GameConfig {
    let mut config = parse_game_config(DEFAULT_PROFILE, "").unwrap();
    config.hle_hooks.clear();
    config
}

fn image_of(code: &[u32]) -> RpxImage {
    let mut image = load(&common::build_rpx());
    let data = words(code);
    let text = Section {
        index: 0,
        name: b".text".to_vec(),
        kind: SHT_PROGBITS,
        flags: SHF_ALLOC | SHF_EXEC,
        address: ENTRY,
        stored_size: data.len() as u32,
        decompressed_size: data.len() as u32,
        data,
        ..image.sections[1].clone()
    };
    image.sections = vec![text];
    image.symbols.clear();
    image.relocations.clear();
    image.imports.clear();
    image.exports.clear();
    image
}

fn relocation(address: u32, kind: RelocationKind, target: u32) -> Relocation {
    Relocation {
        source_section_index: 0,
        source_address: address,
        kind,
        symbol_index: 0,
        addend: 0,
        target_address: Some(target),
    }
}

/// One function for each block, given as address and instruction count.
fn analysis_of(blocks: &[(u32, u32)]) -> Analysis {
    let mut analysis = Analysis::default();
    for &(start, instruction_count) in blocks {
        let end = start + instruction_count * 4;
        let function = Function {
            start,
            end,
            instruction_count,
            basic_blocks: vec![BasicBlock {
                start,
                end,
                instruction_count,
            }],
            ..Function::default()
        };
        analysis.functions.insert(start, function);
    }
    analysis
}

fn generate(
    image: &RpxImage,
    analysis: &Analysis,
    directory: &Path,
    config: &GameConfig,
) -> Result<ProjectSummary, String> {
    generate_native_project(image, analysis, directory.as_os_str(), config)
        .map_err(|message| String::from_utf8_lossy(&message).into_owned())
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn assert_has(text: &str, expected: &str) {
    assert!(text.contains(expected), "missing: {expected}");
}

const FILES: [&str; 6] = [
    "block_0000.rs",
    "registry.cpp",
    "main.rs",
    "registry.rs",
    "module.cpp",
    "program.cmake",
];

fn relocated_project(directory: &Path) -> ProjectSummary {
    let mut image = image_of(&[
        0x6000_0000,
        0x4E80_0020,
        0x4800_0000,
        0x3D80_0290,
        0x818C_F408,
    ]);
    image.relocations = vec![
        relocation(ENTRY + 8, RelocationKind::Rel24, 0x0300_0000),
        relocation(ENTRY + 14, RelocationKind::Addr16Ha, 0xC000_A908),
        relocation(ENTRY + 18, RelocationKind::Addr16Lo, 0xC000_A908),
    ];
    let analysis = analysis_of(&[(ENTRY, 1), (ENTRY + 4, 1), (ENTRY + 12, 2)]);
    generate(&image, &analysis, directory, &profile()).unwrap()
}

#[test]
fn the_same_program_gives_the_same_files() {
    let root = TempDir::new();
    let (first, second) = (root.path().join("first"), root.path().join("second"));
    let summary = relocated_project(&first);
    assert_eq!(summary.block_count, 3);
    assert_eq!(summary.instruction_count, 4);
    assert_eq!(summary.shard_count, 1);
    assert_eq!(summary.files, FILES);
    assert_eq!(relocated_project(&second).files, FILES);
    for file in FILES {
        assert_eq!(read(&first.join(file)), read(&second.join(file)));
    }
}

#[test]
fn blocks_carry_the_relocated_words_and_check_them() {
    let root = TempDir::new();
    let directory = root.path().join("project");
    relocated_project(&directory);
    let shard = read(&directory.join("block_0000.rs"));
    for expected in [
        "fn block_02000000(",
        "0x02000000: 0x60000000",
        "fn block_02000004(",
        "0x02000004: 0x4E800020",
        "0x0200000C: 0x3D80C001",
        "0x02000010: 0x818CA908",
        "0x02000000 if cpu.may_run(memory, 0x02000000, 1, &[(0x02000000, 0x60000000)])",
        "0x0200000C if cpu.may_run(memory, 0x0200000C, 2, \
         &[(0x0200000C, 0x3D80C001), (0x02000010, 0x818CA908)])",
        "(0x02000000, 1),",
        "(0x02000004, 1),",
    ] {
        assert_has(&shard, expected);
    }
}

#[test]
fn the_project_has_a_program_a_module_and_cmake_targets() {
    let root = TempDir::new();
    let directory = root.path().join("project");
    relocated_project(&directory);
    let registry = read(&directory.join("registry.cpp"));
    for expected in [
        "register_recompiled_blocks_0000(executor);",
        "void register_recompiled_blocks(",
        "find_recompiled_block",
    ] {
        assert_has(&registry, expected);
    }
    let program = read(&directory.join("main.rs"));
    for expected in [
        "mod registry;",
        "pub extern \"C\" fn main() -> i32 {",
        "nl_title::run(&PROFILE, registry::SHARDS)",
        "pub extern \"C-unwind\" fn nl_recompiled_hook(",
        "    whole_code: &[],\n",
    ] {
        assert_has(&program, expected);
    }
    let shards = read(&directory.join("registry.rs"));
    for expected in [
        "    fn register_recompiled_blocks_0000(executor: *mut c_void);\n",
        "pub const SHARDS: &[RegisterShard] = &[\n    register_recompiled_blocks_0000,\n];",
    ] {
        assert_has(&shards, expected);
    }
    let module = read(&directory.join("module.cpp"));
    for expected in [
        "0x0005000010143600ULL,\n    0u,\n    0u,\n",
        "} catch (const std::exception&) {\n        from_runtime(runtime_cpu, *cpu);\n        \
         return NWIIU_STATIC_RESULT_FAULT;\n",
        "std::copy(source.gpr.begin(), source.gpr.end(), result.gpr);",
        "result.pc = source.pc;\n    result.fpscr = source.fpscr;\n    \
         result.reservation_address = source.reservation_address;\n    \
         result.reservation_value = source.reservation_value;\n    \
         result.reservation_valid = source.reservation_valid;\n    \
         result.instruction_count = source.instruction_count;",
    ] {
        assert_has(&module, expected);
    }
    // The fault handler reads the processor state made before the try block.
    let state = module.find("    auto runtime_cpu = to_runtime(*cpu, instruction_limit);");
    assert!(state.unwrap() < module.find("    try {").unwrap());
    let cmake = read(&directory.join("program.cmake"));
    for expected in [
        "nwiiu_add_title_program(wwhd-native wwhd-code\n",
        "nwiiu_add_recompiled_code(wwhd-code\n",
        "${CMAKE_CURRENT_LIST_DIR}/block_0000.rs",
        "${CMAKE_CURRENT_LIST_DIR}/registry.cpp",
        "${CMAKE_CURRENT_LIST_DIR}/main.rs",
        "${CMAKE_CURRENT_LIST_DIR}/registry.rs",
        "add_library(wwhd-module SHARED",
        "OUTPUT_NAME wwhd-module",
        "${CMAKE_CURRENT_LIST_DIR}/module.cpp",
    ] {
        assert_has(&cmake, expected);
    }
}

#[test]
fn a_profile_names_the_targets_and_gates_the_program() {
    let mut config = GameConfig {
        project_name: b"Splatoon 2".to_vec(),
        target: Target {
            product_code: b"WUP-P-AAAA".to_vec(),
            title_id: b"00050000101C0000".to_vec(),
            title_version: 0,
            sha256: b"0011223344556677889900aabbccddeeff00112233445566778899aabb".to_vec(),
            entry_point: ENTRY,
            name: b"Some \"Other\" G\xC3\xA9me".to_vec(),
        },
        ..GameConfig::default()
    };
    config.hle_hooks.insert(ENTRY, b"Yaz0Decode".to_vec());
    config.whole_code.insert(ENTRY + 0x10, ENTRY + 0x20);

    let root = TempDir::new();
    let directory = root.path().join("project");
    let analysis = analysis_of(&[(ENTRY, 1)]);
    generate(&image_of(&[0x6000_0000]), &analysis, &directory, &config).unwrap();

    let cmake = read(&directory.join("program.cmake"));
    assert_has(&cmake, "nwiiu_add_title_program(splatoon-2-native");
    assert_has(&cmake, "add_library(splatoon-2-module SHARED");
    assert_has(&cmake, "add_library(splatoon-2-recompiled OBJECT");
    assert!(!cmake.contains("wwhd"));
    assert_has(
        &read(&directory.join("module.cpp")),
        "0x00050000101C0000ULL",
    );

    let program = read(&directory.join("main.rs"));
    assert_has(&program, "product_code: b\"WUP-P-AAAA\",");
    assert_has(&program, "name: b\"Some \\\"Other\\\" G\\xc3\\xa9me\",");
    assert_has(&program, "entry_point: 0x02000000,");
    assert_has(&program, "(0x02000000, b\"Yaz0Decode\"),");
    assert_has(&program, "(0x02000010, 0x02000020),");

    assert_has(
        &read(&directory.join("registry.cpp")),
        "{0x02000000, \"Yaz0Decode\"},",
    );
    let shard = read(&directory.join("block_0000.rs"));
    assert_has(&shard, "Hook::new(0x02000000, || Hook::find(0x02000000));");
    assert_has(&shard, "if !HOOK_02000000.run(cpu, memory) {");
    assert_has(
        &read(&directory.join("module.cpp")),
        "return recompiled_hooks_resolved() ? &kModule : nullptr;",
    );
}

fn hooked(address: u32, name: &str) -> GameConfig {
    let mut config = profile();
    config.hle_hooks.insert(address, name.into());
    config
}

#[test]
fn a_hook_must_name_a_routine_and_start_a_block() {
    let image = image_of(&[0x6000_0000, 0x6000_0000]);
    let analysis = analysis_of(&[(ENTRY, 2)]);
    let root = TempDir::new();
    let directory = root.path().join("project");

    let unknown = hooked(ENTRY, "NoSuchRoutine");
    let error = generate(&image, &analysis, &directory, &unknown).unwrap_err();
    assert_eq!(error, "unknown HLE hook 'NoSuchRoutine'");
    let inside = hooked(ENTRY + 4, "Yaz0Decode");
    let error = generate(&image, &analysis, &directory, &inside).unwrap_err();
    assert_has(&error, "is inside the block");

    let outside = hooked(ENTRY + 0x1000, "Yaz0Decode");
    generate(&image, &analysis, &directory, &outside).unwrap();
    assert!(!read(&directory.join("block_0000.rs")).contains("HOOK_"));
}

#[test]
fn a_moved_branch_reaches_its_own_block_only() {
    let mut image = image_of(&[0x4800_0000, 0x6000_0000]);
    image.relocations = vec![relocation(ENTRY, RelocationKind::Rel24, 0x0300_0000)];
    let analysis = analysis_of(&[(ENTRY, 1), (ENTRY + 4, 1)]);
    let root = TempDir::new();
    let directory = root.path().join("project");
    generate(&image, &analysis, &directory, &profile()).unwrap();

    let shard = read(&directory.join("block_0000.rs"));
    assert_has(
        &shard,
        "relocated_target(memory, 0x02000000, 0x48000000, 0x03000000)",
    );
    assert_has(&shard, "may_run(memory, 0x02000000, 1, &[])");
    assert_has(&shard, "0x02000004: 0x60000000");
}

#[test]
fn every_unsupported_block_is_named_and_the_folder_stays() {
    let root = TempDir::new();
    let directory = root.path().join("project");
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("sentinel.txt"), "keep me").unwrap();

    let image = image_of(&[0x0000_0000, 0x0400_0000]);
    let analysis = analysis_of(&[(ENTRY, 1), (ENTRY + 4, 1)]);
    let error = generate(&image, &analysis, &directory, &profile()).unwrap_err();
    assert_has(
        &error,
        "instruction 0x02000000 (0x00000000): unsupported PowerPC instruction",
    );
    assert_has(
        &error,
        "instruction 0x02000004 (0x04000000): unsupported PowerPC instruction",
    );

    assert_eq!(read(&directory.join("sentinel.txt")), "keep me");
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn a_folder_or_file_in_the_way_is_replaced() {
    let root = TempDir::new();
    let analysis = analysis_of(&[(ENTRY, 1)]);
    let image = image_of(&[0x6000_0000]);
    let folder = root.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("left.txt"), "old").unwrap();
    let file = root.path().join("file");
    fs::write(&file, "old").unwrap();
    for directory in [&folder, &file] {
        generate(&image, &analysis, directory, &profile()).unwrap();
        assert!(directory.join("program.cmake").is_file());
        assert!(!directory.join("left.txt").exists());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn the_output_path_must_end_in_a_name() {
    let analysis = analysis_of(&[]);
    for directory in ["", "project/"] {
        let directory = OsStr::new(directory);
        let error = generate_native_project(&image_of(&[]), &analysis, directory, &profile());
        assert_eq!(
            error.unwrap_err(),
            b"output directory must name a directory"
        );
    }
}

#[test]
fn every_hook_name_is_one_the_runtime_has() {
    let runtime = include_str!("../../../nWiiURuntime/src/native_hooks.cpp");
    for name in NATIVE_HOOKS {
        assert_has(runtime, &format!("\"{name}\""));
    }
}
