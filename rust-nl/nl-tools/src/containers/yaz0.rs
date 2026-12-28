use crate::bytes::be32;

const HEADER_SIZE: usize = 0x10;
/// A header that promises more is damaged.
const LARGEST_OUTPUT: u32 = 256 * 1024 * 1024;
const LONG_COUNT_BASE: usize = 0x12;
const SHORT_COUNT_BASE: usize = 2;

/// The plain bytes of a whole Yaz0 stream.
pub fn yaz0_decompress(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < HEADER_SIZE || !data.starts_with(b"Yaz0") {
        return None;
    }
    let expected = be32(data, 4).filter(|&size| size <= LARGEST_OUTPUT)? as usize;
    let mut out = Vec::new();
    out.try_reserve(expected).ok()?;
    let mut input = data[HEADER_SIZE..].iter().copied();
    let mut group = 0u8;
    let mut remaining_bits = 0;
    while out.len() < expected {
        if remaining_bits == 0 {
            group = input.next()?;
            remaining_bits = 8;
        }
        if group & 0x80 != 0 {
            out.push(input.next()?);
        } else {
            let (first, second) = (input.next()?, input.next()?);
            let distance = usize::from(first & 0x0F) << 8 | usize::from(second);
            let count = match first >> 4 {
                0 => usize::from(input.next()?) + LONG_COUNT_BASE,
                short => usize::from(short) + SHORT_COUNT_BASE,
            };
            let start = out.len().checked_sub(distance + 1)?;
            // One byte at a time: a run may overlap what it writes.
            for at in start..start + count {
                out.push(out[at]);
            }
        }
        group <<= 1;
        remaining_bits -= 1;
    }
    (out.len() == expected).then_some(out)
}
