//! Shaders and containers built in code.

#![allow(dead_code)]

use nl_tools::shader::{PIXEL_REGS_SIZE, RawShader, Stage, VERTEX_REGS_SIZE};

pub const CALL_FS: u32 = 19 << 23;

pub fn put_le32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn put_be_word(regs: &mut [u8], index: usize, value: u32) {
    regs[index * 4..index * 4 + 4].copy_from_slice(&value.to_be_bytes());
}

fn export_words(kind: u32, base: u32, cf_opcode: u32) -> [u32; 2] {
    let second = (cf_opcode << 23) | (1 << 28) | (1 << 21) | 0x8000_0000;
    [base | (kind << 13), second | (1 << 3) | (2 << 6) | (3 << 9)]
}

fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// One export of register 0, then end of program.
pub fn export_program(kind: u32, base: u32) -> Vec<u8> {
    bytes_of(&export_words(kind, base, 0x28))
}

/// A program whose one instruction has an opcode that is not translated.
pub fn unsupported_program() -> Vec<u8> {
    bytes_of(&export_words(0, 0, 0x20))
}

/// An ALU clause with one instruction of the given two-operand opcode, then a
/// position export.
pub fn alu_program(op2: u32) -> Vec<u8> {
    let [export, end] = export_words(1, 60, 0x28);
    let clause = (8 << 26) | 0x8000_0000;
    bytes_of(&[2, clause, export, end, 0x8000_0000, (op2 << 7) | (1 << 4)])
}

pub fn make_shader(stage: Stage, program: Vec<u8>, first_semantic: u32) -> RawShader {
    let vertex = stage == Stage::Vertex;
    let size = if vertex {
        VERTEX_REGS_SIZE
    } else {
        PIXEL_REGS_SIZE
    };
    let mut regs = vec![0; size];
    put_be_word(&mut regs, if vertex { 3 } else { 2 }, 1);
    put_be_word(&mut regs, if vertex { 4 } else { 5 }, first_semantic);
    RawShader {
        stage,
        regs,
        program,
        origin: b"synthetic".to_vec(),
        ..RawShader::default()
    }
}
