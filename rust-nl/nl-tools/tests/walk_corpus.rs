#[path = "../../nl-analyzer/tests/common/mod.rs"]
mod common;

use std::fs;

use common::{TempDir, put32};
use nl_tools::corpus::{load_corpus, store_corpus};
use nl_tools::shader::{PIXEL_REGS_SIZE, RawShader, ShaderVar, Stage, VERTEX_DESCRIPTOR_SIZE};
use nl_tools::walk::walk_content;

fn minimal_gfd() -> Vec<u8> {
    let descriptor = 0x40;
    let program_block = descriptor + VERTEX_DESCRIPTOR_SIZE;
    let program_size = 0x20;
    let mut data = vec![0; program_block + 0x20 + program_size as usize];
    data[..4].copy_from_slice(b"Gfx2");
    put32(&mut data, 4, 0x20);
    data[0x20..0x24].copy_from_slice(b"BLK{");
    put32(&mut data, 0x24, 0x20);
    put32(&mut data, 0x30, 3);
    put32(&mut data, 0x34, VERTEX_DESCRIPTOR_SIZE as u32);
    put32(&mut data, descriptor + 0xD0, program_size);
    data[program_block..program_block + 4].copy_from_slice(b"BLK{");
    put32(&mut data, program_block + 4, 0x20);
    put32(&mut data, program_block + 16, 5);
    put32(&mut data, program_block + 20, program_size);
    data
}

#[test]
fn every_file_is_read_by_its_tag_whatever_its_name() {
    let root = TempDir::new();
    fs::create_dir(root.path().join("nested")).unwrap();
    fs::write(root.path().join("a.gsh"), minimal_gfd()).unwrap();
    fs::write(root.path().join("nested/mislabelled.bin"), minimal_gfd()).unwrap();
    fs::write(root.path().join("junk.dat"), [1, 2, 3, 4, 5]).unwrap();

    let (stats, found) = walk_content(root.path());
    assert_eq!((stats.files, stats.containers), (3, 2));
    assert_eq!((stats.skipped, stats.errors), (1, 0));
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|shader| !shader.origin.is_empty()));
}

#[test]
fn containers_inside_model_and_particle_files_are_found() {
    for tag in [b"FRES", b"SPBD"] {
        let root = TempDir::new();
        let mut data = vec![0; 0x2C];
        data[..4].copy_from_slice(tag);
        data.extend(minimal_gfd());
        data.extend([0xFF; 0x13]);
        data.extend(minimal_gfd());
        fs::write(root.path().join("holder"), data).unwrap();

        let (stats, found) = walk_content(root.path());
        assert_eq!((stats.containers, found.len()), (2, 2));
        assert_ne!(found[0].origin, found[1].origin);
    }
}

#[test]
fn a_folder_that_is_not_there_is_an_error() {
    let root = TempDir::new();
    let (stats, found) = walk_content(&root.path().join("none"));
    assert_eq!((stats.files, stats.errors, found.len()), (0, 1, 0));
}

fn sample() -> RawShader {
    let mut shader = RawShader {
        stage: Stage::Pixel,
        regs: vec![0xAB; PIXEL_REGS_SIZE],
        program: vec![1, 2, 3, 4, 5, 6, 7, 8],
        origin: b"a.sharcfb#256".to_vec(),
        ..RawShader::default()
    };
    shader.reflection.samplers.push(ShaderVar {
        name: b"tex_map0".to_vec(),
        kind: 2,
        location: 5,
        ..ShaderVar::default()
    });
    shader
}

#[test]
fn a_corpus_reads_back_as_it_was_written() {
    let dir = TempDir::new();
    let path = dir.path().join("corpus.raw");
    store_corpus(&path, &[sample()]).unwrap();
    assert_eq!(load_corpus(&path), Some(vec![sample()]));
}

#[test]
fn a_cut_or_missing_corpus_is_refused() {
    let dir = TempDir::new();
    let path = dir.path().join("corpus.raw");
    store_corpus(&path, &[sample()]).unwrap();
    let all = fs::read(&path).unwrap();
    fs::write(&path, &all[..all.len() / 2]).unwrap();
    assert_eq!(load_corpus(&path), None);
    assert_eq!(load_corpus(&dir.path().join("nope.raw")), None);
}
