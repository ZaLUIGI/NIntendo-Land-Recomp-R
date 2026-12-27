//! SHA-256 as the profiles and manifests write it.

use std::fmt::Write;
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

const READ_SIZE: usize = 64 * 1024;

fn hex(digest: Sha256) -> String {
    let mut text = String::with_capacity(64);
    for byte in digest.finalize() {
        // Writing to a string cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(Sha256::new_with_prefix(bytes))
}

fn feed(digest: &mut Sha256, input: &mut impl Read) -> io::Result<()> {
    let mut buffer = vec![0; READ_SIZE];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(count) => digest.update(buffer.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

pub fn sha256_file(path: impl AsRef<Path>) -> Result<String> {
    let path = path.as_ref();
    let mut input = File::open(path).map_err(|_| Error::CannotOpenInput(path.into()))?;
    let mut digest = Sha256::new();
    feed(&mut digest, &mut input).map_err(|_| Error::CannotReadInput(path.into()))?;
    Ok(hex(digest))
}
