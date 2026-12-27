mod common;

use common::*;
use nl_analyzer::{Error, SHF_RPL_ZLIB, Target, load_rpx};

/// The fixture with its file info stretched by a byte.
fn image() -> (Vec<u8>, nl_analyzer::RpxImage) {
    let mut bytes = build_rpx();
    bytes.push(0);
    put32(&mut bytes, header(8) + 20, 65);
    let image = load(&bytes);
    (bytes, image)
}

#[test]
fn a_file_is_loaded_with_its_identity() {
    let temp = TempDir::new();
    let (bytes, _) = image();
    let path = temp.path().join("fixture.rpx");
    std::fs::write(&path, &bytes).unwrap();
    let image = load_rpx(&path, target_for(&bytes, ENTRY)).unwrap();
    assert_eq!(image.sections.len(), SECTION_COUNT);
    assert_eq!(image.input_size, bytes.len() as u64);
    assert_eq!(image.sha256.as_bytes(), image.target.sha256);
    assert_eq!(image.entry_point, ENTRY);
}

#[test]
fn a_missing_file_is_reported() {
    let temp = TempDir::new();
    let path = temp.path().join("missing.rpx");
    let error = load_rpx(&path, Target::default()).unwrap_err();
    assert_eq!(error, Error::CannotOpenInput(path));
}

#[test]
fn file_info_is_read() {
    let info = image().1.file_info.unwrap();
    assert_eq!(info.magic_version, 0xCAFE_0402);
    assert_eq!(info.sda_base, 0x104E_22E0);
    assert_eq!(info.sda2_base, 0x1008_0000);
    assert_eq!(info.core_stack_size, 0x0010_1000);
    assert_eq!(info.flags, 2);
    assert_eq!(info.system_heap_size, 0x0008_0000);
}

#[test]
fn compressed_sections_are_unpacked() {
    let (_, image) = image();
    let text = &image.sections[1];
    assert_eq!(text.name, b".text");
    assert_eq!(text.data, words(&TEXT_WORDS));
    assert_ne!(text.flags & SHF_RPL_ZLIB, 0);
}

#[test]
fn a_section_holds_its_addresses_up_to_its_end() {
    let (_, image) = image();
    let text = &image.sections[1];
    assert_eq!(image.section_containing(ENTRY), Some(text));
    assert_eq!(image.section_containing(ENTRY + 0x18), None);
}

#[test]
fn a_reserved_section_takes_no_file_bytes() {
    let (_, image) = image();
    let bss = &image.sections[9];
    assert_eq!(bss.name, b".bss");
    assert_eq!(bss.stored_size, 0);
    assert!(bss.data.is_empty());
    assert_eq!(image.section_containing(0x0300_0000), Some(bss));
    assert_eq!(image.section_containing(0x0300_001F), Some(bss));
    assert_eq!(image.section_containing(0x0300_0020), None);
}

#[test]
fn imports_name_their_library_and_symbol() {
    let (_, image) = image();
    assert_eq!(image.symbols.len(), 3);
    assert_eq!(image.imports.len(), 1);
    assert_eq!(image.imports[0].name, b"coreinit");
    assert_eq!(image.imports[0].function_symbols.len(), 1);
    let symbol = image.symbol(image.imports[0].function_symbols[0]).unwrap();
    assert_eq!(symbol.name, b"OSReport");
}

#[test]
fn relocations_resolve_their_targets() {
    let (_, image) = image();
    let targets: Vec<_> = image.relocations.iter().map(|r| r.target_address).collect();
    assert_eq!(targets, [Some(ENTRY + 0x10), Some(0xC000_1000)]);
}

#[test]
fn short_file_info_is_refused() {
    let mut bytes = build_rpx();
    put32(&mut bytes, header(8) + 20, 60);
    assert_eq!(refused(&bytes, ENTRY), Error::Validation);
}

#[test]
fn a_second_file_info_is_refused() {
    let mut bytes = build_rpx();
    put32(&mut bytes, header(7) + 4, nl_analyzer::SHT_RPL_FILE_INFO);
    put32(&mut bytes, header(7) + 20, 64);
    assert_eq!(refused(&bytes, ENTRY), Error::Validation);
}

#[test]
fn an_unaligned_entry_point_is_refused() {
    let mut bytes = build_rpx();
    put32(&mut bytes, 24, ENTRY + 2);
    assert_eq!(refused(&bytes, ENTRY + 2), Error::Validation);
}

#[test]
fn an_entry_point_at_the_code_end_is_refused() {
    let mut bytes = build_rpx();
    put32(&mut bytes, 24, ENTRY + 0x18);
    assert_eq!(refused(&bytes, ENTRY + 0x18), Error::Validation);
}

#[test]
fn an_entry_point_on_half_an_instruction_is_refused() {
    let mut bytes = build_rpx();
    put32(&mut bytes, 24, ENTRY + 0x18);
    put32(&mut bytes, header(1) + 8, 6);
    put32(&mut bytes, header(1) + 20, 26);
    let crcs = payload(&bytes, 7);
    put32(&mut bytes, crcs + 4, 0);
    assert_eq!(refused(&bytes, ENTRY + 0x18), Error::Validation);
}

#[test]
fn a_payload_outside_the_file_is_refused() {
    let mut bytes = build_rpx();
    let end = bytes.len() as u32;
    put32(&mut bytes, header(1) + 16, end);
    assert_eq!(refused(&bytes, ENTRY), Error::Bounds);
}

#[test]
fn a_wrong_unpacked_length_is_refused() {
    let mut bytes = build_rpx();
    let text = payload(&bytes, 1);
    put32(&mut bytes, text, 25);
    assert_eq!(refused(&bytes, ENTRY), Error::Decompression);
}

#[test]
fn a_wrong_checksum_is_refused() {
    let mut bytes = build_rpx();
    let crcs = payload(&bytes, 7);
    bytes[crcs + 4] ^= 1;
    assert_eq!(refused(&bytes, ENTRY), Error::Crc);
}

#[test]
fn an_unknown_relocation_is_refused() {
    let mut bytes = build_rpx();
    let relocations = payload(&bytes, 2);
    bytes[relocations + 7] = 255;
    let message = refused(&bytes, ENTRY).message();
    assert_eq!(message, b"unsupported PowerPC relocation: 255");
}

#[test]
fn a_relocation_before_its_section_is_refused() {
    let mut bytes = build_rpx();
    let relocations = payload(&bytes, 2);
    put32(&mut bytes, relocations, ENTRY - 4);
    assert_eq!(refused(&bytes, ENTRY), Error::Validation);
}

#[test]
fn a_relocation_across_its_section_end_is_refused() {
    let mut bytes = build_rpx();
    let relocations = payload(&bytes, 2);
    put32(&mut bytes, relocations, ENTRY + 0x16);
    assert_eq!(refused(&bytes, ENTRY), Error::Validation);
}

#[test]
fn a_stream_longer_than_an_empty_section_is_refused() {
    let mut bytes = build_rpx();
    let text = payload(&bytes, 1);
    put32(&mut bytes, text, 0);
    assert_eq!(refused(&bytes, ENTRY), Error::Decompression);
}
