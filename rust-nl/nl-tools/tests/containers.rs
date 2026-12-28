#[path = "../../nl-analyzer/tests/common/mod.rs"]
mod common;
#[path = "common/shaders.rs"]
mod shaders;

use common::{put16, put32};
use nl_tools::bytes::{be32, le32};
use nl_tools::containers::{parse_gfd, parse_sharcfb, sarc_entries, yaz0_decompress};
use nl_tools::shader::{RawShader, Stage, VERTEX_DESCRIPTOR_SIZE, VERTEX_REGS_SIZE};
use shaders::{CALL_FS, put_le32};

fn yaz0(expected: u32, body: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 0x10];
    data[..4].copy_from_slice(b"Yaz0");
    put32(&mut data, 4, expected);
    data.extend_from_slice(body);
    data
}

#[test]
fn a_read_that_straddles_the_end_gives_nothing() {
    let four = [1, 2, 3, 4];
    assert_eq!(be32(&four, 0), Some(0x0102_0304));
    assert_eq!(le32(&four, 0), Some(0x0403_0201));
    assert_eq!(be32(&four, 1), None);
}

#[test]
fn yaz0_refuses_another_tag() {
    assert_eq!(yaz0_decompress(b"SARC\0\0\0\0"), None);
}

#[test]
fn yaz0_decodes_a_run_of_literals() {
    let data = yaz0(8, b"\xFFabcdefgh");
    assert_eq!(yaz0_decompress(&data).unwrap(), b"abcdefgh");
}

#[test]
fn yaz0_copies_over_what_it_writes() {
    let data = yaz0(4, &[0x80, b'x', 0x10, 0x00]);
    assert_eq!(yaz0_decompress(&data).unwrap(), b"xxxx");
}

#[test]
fn yaz0_refuses_a_stream_that_ends_early() {
    assert_eq!(yaz0_decompress(&yaz0(64, &[0xFF])), None);
}

const FILE_TABLE: usize = 0x14;

/// A big-endian SARC with the files `a.bin` and `b.bin`.
fn build_sarc() -> Vec<u8> {
    let (a, b) = (b"hello".as_slice(), b"world!!".as_slice());
    let names = b"a.bin\0\0\0b.bin\0\0\0";
    let name_table = FILE_TABLE + 0x0C + 2 * 16;
    let pool = name_table + 8;
    let data_start = pool + names.len();
    let mut data = vec![0; data_start];
    data.extend_from_slice(a);
    data.extend_from_slice(b);

    let size = data.len() as u32;
    data[..4].copy_from_slice(b"SARC");
    put16(&mut data, 4, 0x14);
    put16(&mut data, 6, 0xFEFF);
    put32(&mut data, 8, size);
    put32(&mut data, 12, data_start as u32);
    data[FILE_TABLE..FILE_TABLE + 4].copy_from_slice(b"SFAT");
    put16(&mut data, FILE_TABLE + 4, 0x0C);
    put16(&mut data, FILE_TABLE + 6, 2);
    let first = FILE_TABLE + 0x0C;
    let ends = [a.len() as u32, (a.len() + b.len()) as u32];
    for (node, (name, start, end)) in [(0, 0, ends[0]), (2, ends[0], ends[1])].iter().enumerate() {
        let at = first + node * 16;
        put32(&mut data, at + 4, 0x0100_0000 | name);
        put32(&mut data, at + 8, *start);
        put32(&mut data, at + 12, *end);
    }
    data[name_table..name_table + 4].copy_from_slice(b"SFNT");
    put16(&mut data, name_table + 4, 8);
    data[pool..data_start].copy_from_slice(names);
    data
}

#[test]
fn sarc_refuses_another_tag() {
    assert_eq!(sarc_entries(b"Yaz0\0\0\0\0"), None);
}

#[test]
fn sarc_gives_the_names_and_the_bytes_of_its_files() {
    let archive = build_sarc();
    let entries = sarc_entries(&archive).unwrap();
    let names: Vec<_> = entries.iter().map(|entry| entry.name.as_slice()).collect();
    assert_eq!(names, [b"a.bin", b"b.bin"]);
    assert_eq!(&archive[entries[0].range.clone()], b"hello");
    assert_eq!(entries[1].range.len(), 7);
}

#[test]
fn sarc_drops_a_node_that_leaves_the_archive() {
    let mut archive = build_sarc();
    put32(&mut archive, FILE_TABLE + 0x0C + 12, 0x00FF_FFFF);
    assert_eq!(sarc_entries(&archive).unwrap().len(), 1);
}

fn put_block(data: &mut [u8], at: usize, kind: u32, size: usize) {
    data[at..at + 4].copy_from_slice(b"BLK{");
    put32(data, at + 4, 0x20);
    put32(data, at + 8, 1);
    put32(data, at + 16, kind);
    put32(data, at + 20, size as u32);
}

/// A vertex shader descriptor block followed by its program block.
fn build_gfd(declared_size: u32, actual_size: usize) -> Vec<u8> {
    let block = 0x20;
    let descriptor = block + 0x20;
    let program_block = descriptor + VERTEX_DESCRIPTOR_SIZE;
    let program = program_block + 0x20;
    let mut data = vec![0; program + actual_size];
    data[..4].copy_from_slice(b"Gfx2");
    for (offset, value) in [(4, 0x20), (8, 7), (12, 1), (16, 2)] {
        put32(&mut data, offset, value);
    }
    put_block(&mut data, block, 3, VERTEX_DESCRIPTOR_SIZE);
    put32(&mut data, descriptor, 0x104);
    put32(&mut data, descriptor + 0x0C, 1);
    put32(&mut data, descriptor + 0x40, 2);
    put32(&mut data, descriptor + 0xD0, declared_size);
    put_block(&mut data, program_block, 5, actual_size);
    put_le32(&mut data, program + 4, CALL_FS);
    data
}

#[test]
fn gfd_refuses_other_data() {
    assert_eq!(parse_gfd(&[1, 2, 3], b"x"), None);
}

#[test]
fn gfd_gives_the_vertex_shader_with_its_registers_as_they_are() {
    let found = parse_gfd(&build_gfd(0x40, 0x40), b"good.gsh").unwrap();
    let [shader] = found.as_slice() else {
        panic!("one shader, not {}", found.len());
    };
    assert_eq!(shader.stage, Stage::Vertex);
    assert_eq!(shader.regs.len(), VERTEX_REGS_SIZE);
    assert_eq!(shader.regs[3], 0x04);
    assert_eq!(shader.program.len(), 0x40);
    assert_eq!(shader.origin, b"good.gsh#64");
}

#[test]
fn gfd_refuses_a_descriptor_that_names_another_program_size() {
    let found = parse_gfd(&build_gfd(0x80, 0x40), b"bad.gsh").unwrap();
    assert!(found.is_empty());
}

/// One vertex shader with its program on a 256-byte boundary, one attribute
/// and one uniform variable.
fn build_sharcfb(valid_names: bool) -> Vec<u8> {
    let descriptor = 0x18 + 5 + 0x18;
    let attribs = descriptor + 0x140;
    let vars = attribs + 16;
    let names = vars + 20;
    let program = 0x300;
    let program_size = 0x20;
    let mut data = vec![0; program + program_size];
    data[..4].copy_from_slice(b"BAHS");
    let size = data.len() as u32;
    for (offset, value) in [(0x04, 9), (0x08, size), (0x0C, 1), (0x14, 5)] {
        put_le32(&mut data, offset, value);
    }
    data[0x18..0x1C].copy_from_slice(b"test");

    let relative = |target: usize| (target - descriptor) as u32;
    let attrib_name = if valid_names {
        relative(names)
    } else {
        0x7FFF_FFFF
    };
    for (offset, value) in [
        (descriptor, 0x103),
        (descriptor + 0xD0, program_size as u32),
        (descriptor + 0xD4, relative(program)),
        (descriptor + 0xE4, 1),
        (descriptor + 0xE8, relative(vars)),
        (descriptor + 0x104, 1),
        (descriptor + 0x108, relative(attribs)),
        (attribs, attrib_name),
        (attribs + 4, 10),
        (vars, relative(names + 10)),
        (vars + 4, 11),
        (vars + 8, 1),
        (vars + 12, 92),
        (vars + 16, 2),
        (program + 4, CALL_FS),
    ] {
        put_le32(&mut data, offset, value);
    }
    data[names..names + 9].copy_from_slice(b"aPosition");
    data[names + 10..names + 19].copy_from_slice(b"cAmbColor");
    data
}

#[test]
fn sharcfb_refuses_other_data() {
    assert_eq!(parse_sharcfb(b"SARC", b"x"), None);
}

#[test]
fn sharcfb_gives_the_shader_with_its_reflection() {
    let found = parse_sharcfb(&build_sharcfb(true), b"t.sharcfb").unwrap();
    let [shader] = found.as_slice() else {
        panic!("one shader, not {}", found.len());
    };
    assert_eq!(shader.stage, Stage::Vertex);
    assert_eq!(shader.program.len(), 0x20);
    assert_eq!(shader.reflection.attribs.len(), 1);
    assert_eq!(shader.reflection.attribs[0].name, b"aPosition");
    let [var] = shader.reflection.vars.as_slice() else {
        panic!("one variable");
    };
    assert_eq!(var.name, b"cAmbColor");
    assert_eq!((var.location, var.block), (92, 2));
}

#[test]
fn sharcfb_turns_the_registers_big_endian() {
    let found = parse_sharcfb(&build_sharcfb(true), b"t").unwrap();
    assert_eq!(found[0].regs.len(), VERTEX_REGS_SIZE);
    assert_eq!(found[0].regs[..4], [0, 0, 1, 3]);
}

#[test]
fn sharcfb_refuses_a_descriptor_whose_name_does_not_resolve() {
    assert!(
        parse_sharcfb(&build_sharcfb(false), b"b")
            .unwrap()
            .is_empty()
    );
}

fn id_of(stage: Stage, regs: &[u8], program: &[u8]) -> [u8; 16] {
    RawShader {
        stage,
        regs: regs.to_vec(),
        program: program.to_vec(),
        ..RawShader::default()
    }
    .id()
}

const REGS: [u8; 4] = [0, 0, 1, 4];
const PROGRAM: [u8; 8] = [0, 0, 0, 0, 0, 0, 0x80, 9];

#[test]
fn a_program_id_depends_on_stage_registers_and_program() {
    let id = id_of(Stage::Vertex, &REGS, &PROGRAM);
    assert_eq!(id, id_of(Stage::Vertex, &REGS, &PROGRAM));
    assert_ne!(id, id_of(Stage::Pixel, &REGS, &PROGRAM));
    let mut altered = PROGRAM;
    altered[0] = 1;
    assert_ne!(id, id_of(Stage::Vertex, &REGS, &altered));
}

#[test]
fn a_byte_moved_from_registers_to_program_changes_the_id() {
    let shifted = id_of(Stage::Vertex, &REGS[..3], &[&REGS[3..], &PROGRAM].concat());
    assert_ne!(shifted, id_of(Stage::Vertex, &REGS, &PROGRAM));
}

#[test]
fn the_hex_form_of_an_id_is_its_bytes() {
    let shader = shaders::make_shader(Stage::Vertex, PROGRAM.to_vec(), 0);
    let hex = shader.id_hex();
    assert_eq!(hex.len(), 32);
    assert_eq!(hex[..2], format!("{:02x}", shader.id()[0]));
}
