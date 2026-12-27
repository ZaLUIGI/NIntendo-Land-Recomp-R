mod common;

use common::TempDir;
use nl_analyzer::{Error, sha256, sha256_file};

const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn an_empty_file_has_the_empty_digest() {
    let temp = TempDir::new();
    let path = temp.path().join("empty.bin");
    std::fs::write(&path, b"").unwrap();
    assert_eq!(sha256_file(&path).unwrap(), EMPTY);
}

#[test]
fn a_file_and_its_bytes_have_one_digest() {
    let temp = TempDir::new();
    let path = temp.path().join("abc.bin");
    std::fs::write(&path, b"abc").unwrap();
    assert_eq!(sha256_file(&path).unwrap(), ABC);
    assert_eq!(sha256(b"abc"), ABC);
}

#[test]
fn a_missing_file_is_reported() {
    let temp = TempDir::new();
    let path = temp.path().join("missing");
    assert_eq!(sha256_file(&path), Err(Error::CannotOpenInput(path)));
}
