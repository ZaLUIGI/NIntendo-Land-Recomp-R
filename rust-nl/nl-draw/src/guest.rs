//! Reads from the game's memory that name what was not readable.

use std::borrow::Cow;

use nl_guest::Memory;

pub fn slice_or_read<'a>(
    memory: &'a dyn Memory,
    address: u32,
    length: usize,
    what: &str,
) -> Result<Cow<'a, [u8]>, String> {
    if length == 0 {
        return Ok(Cow::Borrowed(&[]));
    }
    let fits = u64::from(address) + length as u64 <= 1 << 32;
    if !fits {
        return Err(format!("{what} is not readable"));
    }
    if let Some(slice) = memory.slice(address, length) {
        return Ok(Cow::Borrowed(slice));
    }
    read_bytes(memory, address, length, what).map(Cow::Owned)
}

pub fn read_bytes(
    memory: &dyn Memory,
    address: u32,
    length: usize,
    what: &str,
) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; length];
    let fits = u64::from(address) + length as u64 <= 1 << 32;
    if fits && (length == 0 || memory.read(address, &mut bytes).is_ok()) {
        Ok(bytes)
    } else {
        Err(format!("{what} is not readable"))
    }
}

pub fn read_words<const N: usize>(
    memory: &dyn Memory,
    address: u32,
    what: &str,
) -> Result<[u32; N], String> {
    let length = N * 4;
    let fits = u64::from(address) + length as u64 <= 1 << 32;
    if !fits {
        return Err(format!("{what} is not readable"));
    }
    let mut stack = [0u8; 64];
    let bytes: &[u8] = if let Some(slice) = memory.slice(address, length) {
        slice
    } else if length <= stack.len() {
        if length != 0 && memory.read(address, &mut stack[..length]).is_err() {
            return Err(format!("{what} is not readable"));
        }
        &stack[..length]
    } else {
        return read_bytes(memory, address, length, what).map(|bytes| {
            let mut words = [0; N];
            for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *word = u32::from_be_bytes(*bytes);
            }
            words
        });
    };
    let mut words = [0; N];
    for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    Ok(words)
}
