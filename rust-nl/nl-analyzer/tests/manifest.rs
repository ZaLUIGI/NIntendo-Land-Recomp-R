mod common;

use common::TempDir;
use nl_analyzer::{
    Analysis, DiscoveryReason, DynamicTransfer, Function, ImportModule, Relocation, RelocationKind,
    RpxImage, SHF_ALLOC, SHF_EXEC, SHF_WRITE, SHT_NOBITS, SHT_PROGBITS, Section, Symbol, Target,
    TransferKind, Unresolved, UnresolvedCategory, write_manifest, write_manifest_file,
};

const ODD: &str = "\"\\\n\t\u{1}";
const ODD_ESCAPED: &str = "\\\"\\\\\\n\\t\\u0001";

fn odd(prefix: &str) -> Vec<u8> {
    format!("{prefix}{ODD}").into_bytes()
}

fn section(index: u32, name: &[u8], flags: u32, address: u32, data: &[u8]) -> Section {
    Section {
        index,
        name: name.to_vec(),
        kind: SHT_PROGBITS,
        flags,
        address,
        stored_size: data.len() as u32,
        decompressed_size: data.len() as u32,
        alignment: 4,
        data: data.to_vec(),
        ..Section::default()
    }
}

fn symbol(index: u32, name: &[u8], value: u32, info: u8, section_index: u16) -> Symbol {
    Symbol {
        index,
        name: name.to_vec(),
        value,
        size: 4,
        info,
        other: 0,
        section_index,
    }
}

fn relocation(section: u32, source: u32, symbol: u32, addend: i32, target: u32) -> Relocation {
    Relocation {
        source_section_index: section,
        source_address: source,
        kind: RelocationKind::Rel24,
        symbol_index: symbol,
        addend,
        target_address: Some(target),
    }
}

fn module(name: &str, functions: &[u32], data: &[u32]) -> ImportModule {
    ImportModule {
        name: name.into(),
        function_symbols: functions.to_vec(),
        data_symbols: data.to_vec(),
    }
}

fn make_image() -> RpxImage {
    let sha256 = "a".repeat(64);
    let mut text = section(
        2,
        &odd(".text"),
        SHF_ALLOC | SHF_EXEC,
        0x0200_0000,
        &[0x4E, 0x80, 0, 0x20],
    );
    text.stored_size = 9;
    let bss = Section {
        index: 4,
        name: b".bss".to_vec(),
        kind: SHT_NOBITS,
        flags: SHF_ALLOC | SHF_WRITE,
        address: 0x0200_2000,
        decompressed_size: 32,
        ..Section::default()
    };
    let exported = Symbol {
        size: 8,
        ..symbol(1, b"Exported", 0x0200_0020, 0x12, 1)
    };
    let report = symbol(9, &odd("OSReport"), 0xC000_1000, 0x12, 1);
    RpxImage {
        target: Target {
            product_code: odd("product"),
            title_id: b"0005000010143600".to_vec(),
            sha256: sha256.clone().into_bytes(),
            entry_point: 0x0200_0000,
            ..Target::default()
        },
        input_size: 123,
        sha256,
        entry_point: 0x0200_0000,
        sections: vec![
            text,
            section(1, b".data", SHF_ALLOC | SHF_WRITE, 0x0200_1000, &[1, 2]),
            section(3, b".adata", SHF_ALLOC, 0x0200_1000, &[3]),
            bss,
        ],
        file_info: None,
        symbols: vec![
            report.clone(),
            exported,
            symbol(2, b"Alloc", 0xC000_2000, 0x12, 1),
            symbol(0, b"MemFree", 0xC000_3000, 0x12, 1),
            symbol(4, b"GlobalA", 0xC000_4000, 0x11, 2),
            symbol(5, b"GlobalB", 0xC000_5000, 0x11, 2),
            report.clone(),
            report,
        ],
        imports: vec![
            module("coreinit", &[3, 0], &[5, 4]),
            module("nn_ac", &[2, 1], &[4, 5]),
            module("same", &[6], &[5]),
            module("same", &[7], &[4]),
        ],
        exports: vec![5, 1],
        relocations: vec![
            relocation(0, 0x0200_0008, 3, 8, 0xC000_3008),
            relocation(8, 0x0200_0004, 0, -4, 0xC000_0FFC),
            relocation(9, 0x0200_0004, 2, 0, 0xC000_2000),
        ],
    }
}

fn function(start: u32, end: u32, transfers: [(u32, TransferKind); 2]) -> Function {
    Function {
        start,
        end,
        instruction_count: (end - start) / 4,
        dynamic_transfers: transfers
            .map(|(address, kind)| DynamicTransfer { address, kind })
            .to_vec(),
        ..Function::default()
    }
}

fn make_analysis() -> Analysis {
    let mut later = function(
        0x0200_0020,
        0x0200_0028,
        [
            (0x0200_0024, TransferKind::Return),
            (0x0200_0020, TransferKind::JumpTable),
        ],
    );
    later.callers.insert(0x0200_0000);
    later.discovery_reasons.insert(DiscoveryReason::DirectCall);
    let mut first = function(
        0x0200_0000,
        0x0200_0010,
        [
            (0x0200_000C, TransferKind::Return),
            (0x0200_0008, TransferKind::IndirectCall),
        ],
    );
    first.callees.insert(0x0200_0020);
    first.jump_table_targets.insert(0x0200_000C);
    first.discovery_reasons.insert(DiscoveryReason::EntryPoint);
    let record = |address, category, reason| Unresolved {
        address,
        category,
        reason,
    };
    Analysis {
        functions: [(later.start, later), (first.start, first)].into(),
        unresolved: vec![
            record(
                0x0200_0020,
                UnresolvedCategory::IndirectBranch,
                "unknown register",
            ),
            record(
                0x0200_0008,
                UnresolvedCategory::IndirectBranch,
                "reason\"\\\n\t\u{1}",
            ),
        ],
    }
}

fn manifest(image: &RpxImage, analysis: &Analysis) -> String {
    let mut out = Vec::new();
    write_manifest(&mut out, image, analysis).unwrap();
    String::from_utf8(out).unwrap()
}

fn sample() -> String {
    manifest(&make_image(), &make_analysis())
}

/// Where each needle first turns up after `from`, which must be in this order.
fn assert_in_order(text: &str, from: &str, needles: &[&str]) {
    let start = text.find(from).unwrap();
    let places: Vec<usize> = needles
        .iter()
        .map(|needle| start + text[start..].find(needle).expect(needle))
        .collect();
    assert!(places.is_sorted(), "{needles:?}");
}

/// The keys of the outermost object.
fn top_level_keys(json: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    let mut depth = 0;
    let mut string_start = None;
    let mut escaped = false;
    for (index, byte) in json.bytes().enumerate() {
        match (string_start, byte) {
            (Some(_), _) if escaped => escaped = false,
            (Some(_), b'\\') => escaped = true,
            (Some(start), b'"') => {
                if depth == 1 && json[index + 1..].starts_with(':') {
                    keys.push(&json[start..index]);
                }
                string_start = None;
            }
            (Some(_), _) => {}
            (None, b'"') => string_start = Some(index + 1),
            (None, b'{' | b'[') => depth += 1,
            (None, b'}' | b']') => depth -= 1,
            (None, _) => {}
        }
    }
    keys
}

#[test]
fn the_order_of_the_input_does_not_show() {
    let mut image = make_image();
    let mut analysis = make_analysis();
    image.sections.reverse();
    for module in &mut image.imports {
        module.function_symbols.reverse();
        module.data_symbols.reverse();
    }
    image.imports.reverse();
    image.exports.reverse();
    image.relocations.reverse();
    analysis.unresolved.reverse();
    let functions = std::mem::take(&mut analysis.functions);
    for (key, mut function) in functions {
        function.dynamic_transfers.reverse();
        analysis.functions.insert(u32::MAX - key, function);
    }
    assert_eq!(manifest(&image, &analysis), sample());
}

#[test]
fn the_top_level_is_in_a_fixed_order() {
    let text = sample();
    assert!(text.ends_with("}}\n"));
    let keys = [
        "target",
        "sections",
        "imports",
        "exports",
        "relocations",
        "functions",
        "unresolved",
        "summary",
    ];
    assert_eq!(top_level_keys(&text), keys);
}

#[test]
fn the_target_names_the_format() {
    let text = sample();
    assert!(text.contains("\"entry_point\":\"0x02000000\""));
    assert!(text.contains(
        "\"executable_format\":\"RPX\",\"architecture\":\"PowerPC\",\
         \"elf_class\":\"ELF32\",\"endianness\":\"big\",\"abi\":\"Cafe OS\""
    ));
    assert!(text.contains(&make_image().sha256));
}

#[test]
fn strings_are_escaped() {
    let text = sample();
    assert!(text.contains(&format!("product{ODD_ESCAPED}")));
    assert!(text.contains(&format!("OSReport{ODD_ESCAPED}")));
}

#[test]
fn sections_are_sorted_by_address_then_name() {
    let text = sample();
    let names = [
        "\"name\":\".text",
        "\"name\":\".adata\"",
        "\"name\":\".data\"",
        "\"name\":\".bss\"",
    ];
    assert_in_order(&text, "\"sections\":", &names);
    assert!(text.contains("\"stored_size\":9,\"decompressed_size\":4"));
    assert_in_order(
        &text,
        "\"name\":\".bss\"",
        &["\"stored_size\":0,\"decompressed_size\":32"],
    );
}

#[test]
fn imports_are_sorted_by_address() {
    let text = sample();
    assert!(text.contains("\"imports\":[{\"name\":\"coreinit\""));
    assert_in_order(
        &text,
        "\"imports\":",
        &["OSReport", "\"name\":\"MemFree\"", "\"exports\":"],
    );
}

#[test]
fn exports_carry_their_kind() {
    let text = sample();
    assert!(text.contains("\"name\":\"Exported\",\"kind\":\"function\""));
    assert!(text.contains("\"name\":\"GlobalB\",\"kind\":\"object\""));
}

#[test]
fn relocations_are_sorted_by_source_then_name() {
    let targets = [
        "\"target_address\":\"0xC0002000\"",
        "\"target_address\":\"0xC0000FFC\"",
        "\"target_address\":\"0xC0003008\"",
    ];
    let text = sample();
    let start = text.find("\"relocations\":").unwrap();
    assert_in_order(&text[start..], "[", &targets);
}

#[test]
fn functions_are_sorted_by_address() {
    let starts = ["\"start\":\"0x02000000\"", "\"start\":\"0x02000020\""];
    assert_in_order(&sample(), "\"functions\":", &starts);
}

#[test]
fn the_schema_matches_the_format() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../nWiiUAnalyzer/schema/analysis-manifest.schema.json"
    );
    let schema = std::fs::read_to_string(path).unwrap();
    for needle in [
        "\"executable_format\": { \"const\": \"RPX\" }",
        "\"architecture\": { \"const\": \"PowerPC\" }",
        "\"elf_class\": { \"const\": \"ELF32\" }",
        "\"endianness\": { \"const\": \"big\" }",
        "\"abi\": { \"const\": \"Cafe OS\" }",
        "\"export\": {",
        "\"kind\"",
        "\"additionalProperties\": false",
    ] {
        assert!(schema.contains(needle), "{needle}");
    }
}

#[test]
fn a_file_that_cannot_be_made_leaves_nothing() {
    let temp = TempDir::new();
    let output = temp.path().join("missing").join("manifest.json");
    let error = write_manifest_file(&output, &make_image(), &make_analysis()).unwrap_err();
    assert!(error.to_string().contains("manifest"), "{error}");
    assert!(!output.exists());
    assert!(!output.with_file_name("manifest.json.tmp").exists());
}

#[test]
fn a_failed_write_keeps_the_existing_file() {
    let temp = TempDir::new();
    let output = temp.path().join("manifest.json");
    std::fs::write(&output, "pre-existing manifest").unwrap();
    let mut image = make_image();
    image.exports.push(u32::MAX);
    assert!(write_manifest_file(&output, &image, &make_analysis()).is_err());
    let kept = std::fs::read_to_string(&output).unwrap();
    assert_eq!(kept, "pre-existing manifest");
    assert!(!temp.path().join("manifest.json.tmp").exists());
}
