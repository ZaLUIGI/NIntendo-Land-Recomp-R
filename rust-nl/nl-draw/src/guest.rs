//! Reads from the game's memory that name what was not readable.

use nl_guest::Memory;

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
    let bytes = read_bytes(memory, address, N * 4, what)?;
    let mut words = [0; N];
    for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    Ok(words)
}
