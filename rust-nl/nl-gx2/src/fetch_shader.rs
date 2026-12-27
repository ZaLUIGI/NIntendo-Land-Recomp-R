//! GX2 fetch-shader sizing and Latte vertex-fetch program emission.

use crate::memory::{read_be32, refuse, set_field, write_be32, write_le32};
use nl_guest::{Fault, Memory, NlAccess};

const ATTRIB_INTEGER: u32 = 0x100;
const ATTRIB_SIGNED: u32 = 0x200;
const ATTRIB_SCALED: u32 = 0x800;
const ATTRIB_ENTRY_BYTES: u32 = 0x20;
const FETCH_SHADER_BYTES: u32 = 0x20;

pub const fn calc_fetch_shader_size(attribs: u32) -> u32 {
    let cf_insts = attribs.div_ceil(16) + 1;
    let aligned = (8 * cf_insts + 15) & !15;
    16 * attribs + aligned
}

fn attrib_format_bits(format: u32, memory: &mut dyn Memory) -> Result<u32, Fault> {
    match format & 0x1F {
        0x00 | 0x01 => Ok(8),
        0x02..=0x04 => Ok(16),
        0x05..=0x0B => Ok(32),
        0x0C..=0x0F => Ok(64),
        0x10 | 0x11 => Ok(96),
        0x12 | 0x13 => Ok(128),
        _ => Err(refuse(
            memory,
            "invalid GX2 attribute format",
            format,
            NlAccess::Read,
        )),
    }
}

fn attrib_data_format(format: u32, memory: &mut dyn Memory) -> Result<u32, Fault> {
    let data = match format & 0x1F {
        0x00 => 1,
        0x01 => 2,
        0x02 => 5,
        0x03 => 6,
        0x04 => 7,
        0x05 => 13,
        0x06 => 14,
        0x07 => 15,
        0x08 => 16,
        0x09 => 22,
        0x0A => 26,
        0x0B => 25,
        0x0C => 29,
        0x0D => 30,
        0x0E => 31,
        0x0F => 32,
        0x10 => 47,
        0x11 => 48,
        0x12 => 34,
        0x13 => 35,
        _ => {
            return Err(refuse(
                memory,
                "invalid GX2 attribute format",
                format,
                NlAccess::Read,
            ));
        }
    };
    Ok(data)
}

fn attrib_format_endian(format: u32, memory: &mut dyn Memory) -> Result<u32, Fault> {
    match format & 0x1F {
        0x00 | 0x01 | 0x04 | 0x0A => Ok(0),
        0x02 | 0x03 | 0x07 | 0x08 | 0x0E | 0x0F => Ok(1),
        0x05 | 0x06 | 0x09 | 0x0B | 0x0C | 0x0D | 0x10..=0x13 => Ok(2),
        _ => Err(refuse(
            memory,
            "invalid GX2 attribute format",
            format,
            NlAccess::Read,
        )),
    }
}

/// Emits a non-tessellated Latte fetch shader and fills the GX2FetchShader struct.
pub fn init_fetch_shader(
    memory: &mut dyn Memory,
    fetch_shader: u32,
    buffer: u32,
    attrib_count: u32,
    attribs: u32,
    shader_type: u32,
    tess_mode: u32,
) -> Result<(), Fault> {
    if shader_type != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 tessellated fetch-shader type",
            shader_type,
            NlAccess::Read,
        ));
    }
    if tess_mode != 0 {
        return Err(refuse(
            memory,
            "unsupported GX2 fetch-shader tessellation mode",
            tess_mode,
            NlAccess::Read,
        ));
    }

    let size = calc_fetch_shader_size(attrib_count);
    let cf_count = attrib_count.div_ceil(16) + 1;
    let fetch_offset = (cf_count * 8 + 15) & !15;

    memory.check(fetch_shader, FETCH_SHADER_BYTES, NlAccess::Write)?;
    memory.check(buffer, size, NlAccess::Write)?;
    if attrib_count != 0 {
        let total = attrib_count
            .checked_mul(ATTRIB_ENTRY_BYTES)
            .ok_or_else(|| {
                refuse(
                    memory,
                    "invalid GX2 attribute format",
                    attribs,
                    NlAccess::Read,
                )
            })?;
        memory.check(attribs, total, NlAccess::Read)?;
    }

    let mut words = vec![0u32; (size / 4) as usize];
    let mut num_divisors = 0usize;
    let mut divisors = [0u32; 2];

    let mut fetch_word = (fetch_offset / 4) as usize;
    for i in 0..attrib_count {
        let entry = attribs.wrapping_add(i * ATTRIB_ENTRY_BYTES);
        let location = read_be32(memory, entry)?;
        let attr_buffer = read_be32(memory, entry.wrapping_add(0x04))?;
        let offset = read_be32(memory, entry.wrapping_add(0x08))?;
        let format = read_be32(memory, entry.wrapping_add(0x0C))?;
        let attr_type = read_be32(memory, entry.wrapping_add(0x10))?;
        let alu_divisor = read_be32(memory, entry.wrapping_add(0x14))?;
        let mask = read_be32(memory, entry.wrapping_add(0x18))?;
        let endian_swap = read_be32(memory, entry.wrapping_add(0x1C))?;

        // Buffer 16 is a tessellation control channel with no emitted fetch.
        if attr_buffer == 16 {
            continue;
        }

        let mut word0 = 0;
        word0 = set_field(word0, 1, 0, 5);
        word0 = set_field(
            word0,
            0x140u32.wrapping_add(attr_buffer).wrapping_sub(0xA0),
            8,
            8,
        );
        if attr_type != 0 {
            let sel_x = if alu_divisor == 1 {
                3
            } else if num_divisors >= 1 && alu_divisor == divisors[0] {
                1
            } else if num_divisors >= 2 && alu_divisor == divisors[1] {
                2
            } else if num_divisors < divisors.len() {
                divisors[num_divisors] = alu_divisor;
                let lane = if num_divisors == 0 { 1 } else { 2 };
                num_divisors += 1;
                lane
            } else {
                0
            };
            word0 = set_field(word0, 1, 5, 2);
            word0 = set_field(word0, sel_x, 24, 2);
        } else {
            word0 = set_field(word0, 0, 16, 7);
            word0 = set_field(word0, 0, 24, 2);
        }
        word0 = set_field(word0, attrib_format_bits(format, memory)? / 8 - 1, 26, 6);

        let mut word1 = 0;
        word1 = set_field(word1, location, 0, 7);
        word1 = set_field(word1, (mask >> 24) & 0x7, 9, 3);
        word1 = set_field(word1, (mask >> 16) & 0x7, 12, 3);
        word1 = set_field(word1, (mask >> 8) & 0x7, 15, 3);
        word1 = set_field(word1, mask & 0x7, 18, 3);
        word1 = set_field(word1, attrib_data_format(format, memory)?, 22, 6);
        let num_format = if format & ATTRIB_SCALED != 0 {
            2
        } else if format & ATTRIB_INTEGER != 0 {
            1
        } else {
            0
        };
        let format_comp = u32::from(format & ATTRIB_SIGNED != 0);
        word1 = set_field(word1, num_format, 28, 2);
        word1 = set_field(word1, format_comp, 30, 1);

        let mut word2 = 0;
        word2 = set_field(word2, offset, 0, 16);
        let endian = if endian_swap == 3 {
            attrib_format_endian(format, memory)?
        } else {
            endian_swap & 0x3
        };
        word2 = set_field(word2, endian, 16, 2);
        word2 = set_field(word2, 1, 19, 1);

        words[fetch_word] = word0;
        words[fetch_word + 1] = word1;
        words[fetch_word + 2] = word2;
        words[fetch_word + 3] = 0;
        fetch_word += 4;
    }

    let mut cf_word = 0usize;
    if attrib_count != 0 {
        for i in 0..cf_count.saturating_sub(1) {
            let fetches = if attrib_count < (i + 1) * 16 {
                attrib_count % 16
            } else {
                16
            };
            let word0 = (fetch_offset + 16 * i * 16) / 8;
            let mut word1 = 0;
            word1 = set_field(word1, (fetches - 1) & 0x7, 10, 3);
            word1 = set_field(word1, ((fetches - 1) >> 3) & 0x1, 19, 1);
            word1 = set_field(word1, 3, 23, 7);
            words[cf_word] = word0;
            words[cf_word + 1] = word1;
            cf_word += 2;
        }
    }

    let mut return_word1 = 0;
    return_word1 = set_field(return_word1, 0x14, 23, 7);
    return_word1 = set_field(return_word1, 1, 31, 1);
    words[cf_word] = 0;
    words[cf_word + 1] = return_word1;

    for (i, &word) in words.iter().enumerate() {
        write_le32(memory, buffer.wrapping_add(i as u32 * 4), word)?;
    }

    let regs = read_be32(memory, fetch_shader.wrapping_add(0x04))?;
    write_be32(memory, fetch_shader, shader_type)?;
    write_be32(memory, fetch_shader.wrapping_add(0x04), regs & !0xFF)?;
    write_be32(memory, fetch_shader.wrapping_add(0x08), size)?;
    write_be32(memory, fetch_shader.wrapping_add(0x0C), buffer)?;
    write_be32(memory, fetch_shader.wrapping_add(0x10), attrib_count)?;
    write_be32(memory, fetch_shader.wrapping_add(0x14), num_divisors as u32)?;
    write_be32(memory, fetch_shader.wrapping_add(0x18), divisors[0])?;
    write_be32(memory, fetch_shader.wrapping_add(0x1C), divisors[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn size_matches_clause_alignment() {
        assert_eq!(calc_fetch_shader_size(0), 16);
        assert_eq!(calc_fetch_shader_size(1), 32);
        assert_eq!(calc_fetch_shader_size(16), 272);
        assert_eq!(calc_fetch_shader_size(17), 304);
    }

    #[test]
    fn emits_program_and_struct_fields() {
        let mut ram = Ram(vec![0; 0x400]);
        let fs = BASE;
        let buf = BASE + 0x100;
        let attrs = BASE + 0x200;
        write_be32(&mut ram, fs + 0x04, 0xABCD_0055).unwrap();
        let entry = [1, 0, 12, 0x0000_0811, 0, 0, 0x0001_0203, 3];
        for (i, word) in entry.into_iter().enumerate() {
            write_be32(&mut ram, attrs + i as u32 * 4, word).unwrap();
        }
        init_fetch_shader(&mut ram, fs, buf, 1, attrs, 0, 0).unwrap();
        assert_eq!(read_be32(&ram, fs + 0x04).unwrap(), 0xABCD_0000);
        assert_eq!(read_be32(&ram, fs + 0x08).unwrap(), 32);
        assert_eq!(read_be32(&ram, fs + 0x0C).unwrap(), buf);
        assert_eq!(read_be32(&ram, fs + 0x10).unwrap(), 1);
    }

    #[test]
    fn invalid_format_faults_before_writing() {
        let mut ram = Ram(vec![0; 0x400]);
        let fs = BASE;
        let buf = BASE + 0x100;
        let attrs = BASE + 0x200;
        write_be32(&mut ram, fs + 0x04, 0x1234_5678).unwrap();
        write_be32(&mut ram, attrs + 0x0C, 0x1F).unwrap();
        assert!(init_fetch_shader(&mut ram, fs, buf, 1, attrs, 0, 0).is_err());
        assert_eq!(read_be32(&ram, fs + 0x04).unwrap(), 0x1234_5678);
    }
}
