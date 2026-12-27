//! Bulk memory operations and Yaz0 decompression used by coreinit.

use nl_guest::{Fault, Memory, NlAccess};

const CHUNK_BYTES: usize = 4096;

pub fn memmove(
    memory: &mut dyn Memory,
    destination: u32,
    source: u32,
    count: u32,
) -> Result<(), Fault> {
    memory.check(source, count, NlAccess::Read)?;
    memory.check(destination, count, NlAccess::Write)?;
    let mut buffer = [0u8; CHUNK_BYTES];
    if destination > source && destination - source < count {
        let mut remaining = count;
        while remaining != 0 {
            let amount = remaining.min(CHUNK_BYTES as u32);
            remaining -= amount;
            let chunk = &mut buffer[..amount as usize];
            memory.read(source.wrapping_add(remaining), chunk)?;
            memory.write(destination.wrapping_add(remaining), chunk)?;
        }
    } else {
        let mut copied = 0u32;
        while copied < count {
            let amount = (count - copied).min(CHUNK_BYTES as u32);
            let chunk = &mut buffer[..amount as usize];
            memory.read(source.wrapping_add(copied), chunk)?;
            memory.write(destination.wrapping_add(copied), chunk)?;
            copied += amount;
        }
    }
    Ok(())
}

pub fn memset(
    memory: &mut dyn Memory,
    destination: u32,
    value: u8,
    count: u32,
) -> Result<(), Fault> {
    memory.check(destination, count, NlAccess::Write)?;
    let chunk = [value; CHUNK_BYTES];
    let mut filled = 0u32;
    while filled < count {
        let amount = (count - filled).min(CHUNK_BYTES as u32);
        memory.write(destination.wrapping_add(filled), &chunk[..amount as usize])?;
        filled += amount;
    }
    Ok(())
}

pub fn yaz0_decompress(
    memory: &mut dyn Memory,
    destination: u32,
    source: u32,
) -> Result<(), Fault> {
    let mut header = [0u8; 8];
    memory.read(source, &mut header)?;
    if &header[..4] != b"Yaz0" {
        return Err(memory.refuse("invalid Yaz0 header", source, NlAccess::Read));
    }
    let output_size = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    memory.check(destination, output_size, NlAccess::Write)?;

    let mut input = source.wrapping_add(16);
    let mut output = vec![0u8; output_size as usize];
    let mut out_pos = 0usize;
    let mut code = 0u8;
    let mut bits = 0u8;

    let read_byte = |memory: &dyn Memory, cursor: &mut u32| -> Result<u8, Fault> {
        let mut byte = [0u8; 1];
        memory.read(*cursor, &mut byte)?;
        *cursor = cursor.wrapping_add(1);
        Ok(byte[0])
    };

    while out_pos < output.len() {
        if bits == 0 {
            code = read_byte(memory, &mut input)?;
            bits = 8;
        }
        if code & 0x80 != 0 {
            output[out_pos] = read_byte(memory, &mut input)?;
            out_pos += 1;
        } else {
            let first = read_byte(memory, &mut input)?;
            let second = read_byte(memory, &mut input)?;
            let count = if first >> 4 == 0 {
                usize::from(read_byte(memory, &mut input)?) + 0x12
            } else {
                usize::from(first >> 4) + 2
            };
            let distance = ((usize::from(first) & 0xF) << 8) | usize::from(second);
            if distance >= out_pos {
                return Err(memory.refuse("invalid Yaz0 back-reference", input, NlAccess::Read));
            }
            for _ in 0..count {
                if out_pos >= output.len() {
                    break;
                }
                output[out_pos] = output[out_pos - distance - 1];
                out_pos += 1;
            }
        }
        code <<= 1;
        bits -= 1;
    }
    memory.write(destination, &output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn memmove_handles_overlap_and_memset_fills() {
        let mut ram = Ram(vec![0; 0x100]);
        ram.write(BASE, b"abcdef").unwrap();
        memmove(&mut ram, BASE + 2, BASE, 6).unwrap();
        let mut out = [0u8; 8];
        ram.read(BASE, &mut out).unwrap();
        assert_eq!(&out, b"ababcdef");
        memset(&mut ram, BASE, 0x5A, 4).unwrap();
        ram.read(BASE, &mut out[..4]).unwrap();
        assert_eq!(&out[..4], &[0x5A; 4]);
    }

    #[test]
    fn yaz0_decodes_literals_and_back_reference() {
        let mut ram = Ram(vec![0; 0x100]);
        let src = BASE;
        let dst = BASE + 0x40;
        let mut encoded = b"Yaz0".to_vec();
        encoded.extend(8u32.to_be_bytes());
        encoded.extend([0u8; 8]);
        // 4 literals ('a','b','c','d'), then back-ref count=4 dist=3 -> "abcdabcd"
        encoded.push(0b1111_0000);
        encoded.extend(b"abcd");
        encoded.extend([0x20, 0x03]);
        ram.write(src, &encoded).unwrap();
        yaz0_decompress(&mut ram, dst, src).unwrap();
        let mut out = [0u8; 8];
        ram.read(dst, &mut out).unwrap();
        assert_eq!(&out, b"abcdabcd");
    }
}
