//! A small program file built in code.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use nl_analyzer::{Error, RpxImage, Target, parse_rpx, sha256};
use zlib_rs::{DeflateConfig, compress_slice, crc32::crc32};

pub const HEADERS: usize = 0x40;
pub const HEADER_SIZE: usize = 40;
pub const SECTION_COUNT: usize = 10;
pub const ENTRY: u32 = 0x0200_0000;
pub const TEXT_WORDS: [u32; 6] = [
    0x4800_0011,
    0x49FF_FFFD,
    0x4180_0008,
    0x4E80_0020,
    0x4E80_0421,
    0x4E80_0020,
];

/// A directory that goes away with the value.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "nl-analyzer-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

pub fn put16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}

pub fn put32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

pub fn get32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// Where a section's header starts.
pub fn header(index: usize) -> usize {
    HEADERS + index * HEADER_SIZE
}

/// Where a section's payload starts.
pub fn payload(bytes: &[u8], index: usize) -> usize {
    get32(bytes, header(index) + 16) as usize
}

fn compressed(data: &[u8]) -> Vec<u8> {
    let mut buffer = vec![0; data.len() + 64];
    let (packed, _) = compress_slice(&mut buffer, data, DeflateConfig::best_compression());
    [&(data.len() as u32).to_be_bytes()[..], packed].concat()
}

pub fn build_rpx() -> Vec<u8> {
    let text = words(&TEXT_WORDS);
    let relocations = words(&[ENTRY, 1 << 8 | 10, 0x10, ENTRY + 4, 2 << 8 | 10, 0]);
    let mut symbols = vec![0; 48];
    put32(&mut symbols, 16 + 4, ENTRY);
    put32(&mut symbols, 16 + 8, text.len() as u32);
    symbols[16 + 12] = 3;
    put16(&mut symbols, 16 + 14, 1);
    put32(&mut symbols, 32, 1);
    put32(&mut symbols, 32 + 4, 0xC000_1000);
    symbols[32 + 12] = 0x12;
    put16(&mut symbols, 32 + 14, 3);
    let mut crcs = vec![0; SECTION_COUNT * 4];
    put32(&mut crcs, 4, crc32(0, &text));
    let mut file_info = vec![0; 64];
    put32(&mut file_info, 0, 0xCAFE_0402);
    put32(&mut file_info, 36, 0x104E_22E0);
    put32(&mut file_info, 40, 0x1008_0000);
    put32(&mut file_info, 44, 0x0010_1000);
    put32(&mut file_info, 52, 2);
    put32(&mut file_info, 56, 0x0008_0000);

    let mut bytes = vec![0; HEADERS + SECTION_COUNT * HEADER_SIZE];
    let payloads: [&[u8]; 8] = [
        &compressed(&text),
        &relocations,
        &[0; 8],
        &symbols,
        b"\0OSReport\0",
        b"\0.text\0.rela.text\0.fimport_coreinit\0.symtab\0.strtab\0.shstrtab\0.bss\0",
        &crcs,
        &file_info,
    ];
    let places: Vec<(u32, u32)> = payloads
        .iter()
        .map(|data| {
            let place = (bytes.len() as u32, data.len() as u32);
            bytes.extend_from_slice(data);
            place
        })
        .collect();

    bytes[..9].copy_from_slice(&[0x7F, b'E', b'L', b'F', 1, 2, 1, 0xCA, 0xFE]);
    put16(&mut bytes, 16, 0xFE01);
    put16(&mut bytes, 18, 0x14);
    put32(&mut bytes, 20, 1);
    put32(&mut bytes, 24, ENTRY);
    put32(&mut bytes, 32, HEADERS as u32);
    put16(&mut bytes, 40, 52);
    put16(&mut bytes, 46, HEADER_SIZE as u16);
    put16(&mut bytes, 48, SECTION_COUNT as u16);
    put16(&mut bytes, 50, 6);

    // Name, type, flags, address, alignment and entry size of each section
    // that has a payload, in the payloads' order.
    let sections = [
        [1, 1, 0x0800_0006, ENTRY, 4, 0],
        [7, 4, 0, 0, 4, 12],
        [18, 0x8000_0002, 6, 0xC000_1000, 4, 4],
        [36, 2, 2, 0xC000_0000, 4, 16],
        [44, 3, 2, 0xC000_0100, 1, 0],
        [52, 3, 2, 0xC000_0200, 1, 0],
        [0, 0x8000_0003, 0, 0, 4, 4],
        [0, 0x8000_0004, 0, 0, 4, 0],
    ];
    for (index, (fields, (offset, size))) in sections.iter().zip(places).enumerate() {
        let at = header(index + 1);
        let [name, kind, flags, address, alignment, entry_size] = *fields;
        for (field, value) in [
            (0, name),
            (4, kind),
            (8, flags),
            (12, address),
            (16, offset),
            (20, size),
            (32, alignment),
            (36, entry_size),
        ] {
            put32(&mut bytes, at + field, value);
        }
    }
    put32(&mut bytes, header(2) + 24, 4);
    put32(&mut bytes, header(2) + 28, 1);
    put32(&mut bytes, header(4) + 24, 5);
    let bss = header(9);
    for (field, value) in [(0, 62), (4, 8), (8, 3), (12, 0x0300_0000), (20, 0x20)] {
        put32(&mut bytes, bss + field, value);
    }
    put32(&mut bytes, bss + 32, 4);
    bytes
}

pub fn target_for(bytes: &[u8], entry_point: u32) -> Target {
    Target {
        product_code: b"fixture".to_vec(),
        title_id: b"fixture".to_vec(),
        sha256: sha256(bytes).into_bytes(),
        entry_point,
        ..Target::default()
    }
}

pub fn load(bytes: &[u8]) -> RpxImage {
    parse_rpx(bytes, target_for(bytes, ENTRY)).unwrap()
}

pub fn refused(bytes: &[u8], entry_point: u32) -> Error {
    parse_rpx(bytes, target_for(bytes, entry_point)).unwrap_err()
}
