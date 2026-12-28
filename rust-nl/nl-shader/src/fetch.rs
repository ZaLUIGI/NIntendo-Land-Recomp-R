//! Reads a fetch shader, the small program that says where each vertex
//! attribute comes from.

use crate::vertices::format_layout;

const CF_VERTEX_CLAUSE: u32 = 0x03;
const CF_RETURN: u32 = 0x14;
const FETCH_VERTEX: u32 = 0x01;
const PER_VERTEX: u32 = 0;
const PER_INSTANCE: u32 = 1;
const FIRST_ATTRIBUTE_BUFFER: u32 = 0xA0;
const CF_BYTES: usize = 8;
const FETCH_BYTES: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NlVertexInput {
    pub semantic: u32,
    pub buffer: u32,
    /// Within the vertex.
    pub offset: u32,
    pub data_format: u32,
    /// Normalised, integer or scaled.
    pub num_format: u32,
    pub is_signed: bool,
    /// Component for each channel; 4 is zero, 5 is one.
    pub select: [u32; 4],
    /// Bytes swapped together: none, pairs or fours.
    pub endian: u32,
    pub per_instance: bool,
    /// Instances that share one element.
    pub step_rate: u32,
}

fn word(program: &[u8], offset: usize) -> Result<u32, String> {
    program
        .get(offset..)
        .and_then(|rest| rest.first_chunk())
        .map(|bytes| u32::from_le_bytes(*bytes))
        .ok_or_else(|| "truncated program".into())
}

/// `divisors` are the two step rates that an instance attribute may select.
pub fn parse_fetch_shader(
    program: &[u8],
    divisors: [u32; 2],
) -> Result<Vec<NlVertexInput>, String> {
    if program.len() < FETCH_BYTES {
        return Err("truncated fetch shader".into());
    }
    let mut inputs = Vec::new();
    for offset in (0..).step_by(CF_BYTES) {
        let start = word(program, offset)? as usize * 8;
        let control = word(program, offset + 4)?;
        let opcode = (control >> 23) & 0x7F;
        if opcode == CF_RETURN && !inputs.is_empty() {
            break;
        }
        if opcode != CF_VERTEX_CLAUSE {
            return Err(format!("unsupported fetch CF opcode {opcode:#x}"));
        }
        let count = ((control >> 10) & 7) + (((control >> 19) & 1) << 3) + 1;
        for number in 0..count as usize {
            inputs.push(attribute(program, start + number * FETCH_BYTES, divisors)?);
        }
    }
    Ok(inputs)
}

fn attribute(program: &[u8], offset: usize, divisors: [u32; 2]) -> Result<NlVertexInput, String> {
    let w0 = word(program, offset)?;
    let w1 = word(program, offset + 4)?;
    let w2 = word(program, offset + 8)?;
    let instruction = w0 & 0x1F;
    if instruction != FETCH_VERTEX {
        return Err(format!("unsupported fetch instruction {instruction:#x}"));
    }
    let buffer = ((w0 >> 8) & 0xFF)
        .checked_sub(FIRST_ATTRIBUTE_BUFFER)
        .ok_or("invalid attribute resource")?;
    let fetch_type = (w0 >> 5) & 3;
    if fetch_type != PER_VERTEX && fetch_type != PER_INSTANCE {
        return Err(format!("unsupported fetch type {fetch_type:#x}"));
    }
    let data_format = (w1 >> 22) & 0x3F;
    format_layout(data_format)?;
    let per_instance = fetch_type == PER_INSTANCE;
    let step_rate = match (w0 >> 24) & 3 {
        1 if per_instance => divisors[0].max(1),
        2 if per_instance => divisors[1].max(1),
        _ => 1,
    };
    Ok(NlVertexInput {
        semantic: w1 & 0xFF,
        buffer,
        offset: w2 & 0xFFFF,
        data_format,
        num_format: (w1 >> 28) & 3,
        is_signed: (w1 >> 30) & 1 != 0,
        select: [9, 12, 15, 18].map(|shift| (w1 >> shift) & 7),
        endian: (w2 >> 16) & 3,
        per_instance,
        step_rate,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const FLOAT_32X4: u32 = 0x23;
    const CLAUSE: usize = 16;

    pub fn input() -> NlVertexInput {
        NlVertexInput {
            data_format: FLOAT_32X4,
            num_format: 2,
            select: [0, 1, 2, 3],
            step_rate: 1,
            ..Default::default()
        }
    }

    fn put(program: &mut [u8], offset: usize, word: u32) {
        program[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }

    fn put_clause(program: &mut [u8], at: usize, start: usize, count: u32) {
        put(program, at, start as u32 / 8);
        let count = count - 1;
        let control = CF_VERTEX_CLAUSE << 23 | (count & 7) << 10 | (count >> 3) << 19;
        put(program, at + 4, control);
    }

    fn put_attribute(program: &mut [u8], at: usize, input: &NlVertexInput, step_select: u32) {
        let fetch_type = u32::from(input.per_instance);
        let resource = FIRST_ATTRIBUTE_BUFFER + input.buffer;
        put(
            program,
            at,
            1 | fetch_type << 5 | resource << 8 | step_select << 24,
        );
        let selects = [9, 12, 15, 18].iter().zip(input.select);
        let selects = selects.fold(0, |word, (shift, select)| word | select << shift);
        let numbers = input.num_format << 28 | u32::from(input.is_signed) << 30;
        put(
            program,
            at + 4,
            input.semantic | selects | input.data_format << 22 | numbers,
        );
        put(program, at + 8, input.offset | input.endian << 16);
    }

    /// One clause with these attributes.
    pub fn program(inputs: &[NlVertexInput]) -> Vec<u8> {
        let mut program = vec![0; CLAUSE + inputs.len() * FETCH_BYTES];
        put_clause(&mut program, 0, CLAUSE, inputs.len() as u32);
        put(&mut program, 12, CF_RETURN << 23);
        for (number, input) in inputs.iter().enumerate() {
            put_attribute(&mut program, CLAUSE + number * FETCH_BYTES, input, 0);
        }
        program
    }

    #[test]
    fn every_field_of_an_attribute_is_read() {
        let first = NlVertexInput {
            semantic: 3,
            buffer: 2,
            offset: 12,
            data_format: 0x0F,
            num_format: 0,
            is_signed: true,
            select: [1, 0, 4, 5],
            endian: 1,
            ..input()
        };
        let second = NlVertexInput {
            semantic: 9,
            ..input()
        };
        let parsed = parse_fetch_shader(&program(&[first, second]), [0; 2]).unwrap();
        assert_eq!(parsed, [first, second]);
    }

    #[test]
    fn a_second_clause_follows_the_first() {
        let mut program = vec![0; 32 + 20 * FETCH_BYTES];
        put_clause(&mut program, 0, 32, 16);
        put_clause(&mut program, 8, 32 + 16 * FETCH_BYTES, 4);
        put(&mut program, 20, CF_RETURN << 23);
        for number in 0..20 {
            let input = NlVertexInput {
                semantic: number,
                ..input()
            };
            let at = 32 + number as usize * FETCH_BYTES;
            put_attribute(&mut program, at, &input, 0);
        }
        let parsed = parse_fetch_shader(&program, [0; 2]).unwrap();
        assert_eq!((parsed.len(), parsed[19].semantic), (20, 19));
    }

    #[test]
    fn instance_attributes_take_their_rate_from_the_divisors() {
        let instance = NlVertexInput {
            per_instance: true,
            ..input()
        };
        let mut program = program(&[input(), instance, instance]);
        put_attribute(&mut program, CLAUSE + FETCH_BYTES, &instance, 3);
        put_attribute(&mut program, CLAUSE + 2 * FETCH_BYTES, &instance, 2);
        let parsed = parse_fetch_shader(&program, [5, 7]).unwrap();
        let rates: Vec<_> = parsed
            .iter()
            .map(|i| (i.per_instance, i.step_rate))
            .collect();
        assert_eq!(rates, [(false, 1), (true, 1), (true, 7)]);
    }

    #[test]
    fn malformed_programs_fail_with_a_reason() {
        let error = |program: &[u8]| parse_fetch_shader(program, [0; 2]).unwrap_err();
        assert_eq!(error(&[0; 8]), "truncated fetch shader");
        let good = program(&[input()]);
        assert_eq!(error(&good[..good.len() - 8]), "truncated program");
        let changed = |offset, word| {
            let mut program = good.clone();
            put(&mut program, offset, word);
            error(&program)
        };
        assert_eq!(changed(CLAUSE, 2), "unsupported fetch instruction 0x2");
        assert_eq!(changed(CLAUSE, 1 | 0x80 << 8), "invalid attribute resource");
        assert_eq!(changed(4, 0x0A << 23), "unsupported fetch CF opcode 0xa");
        assert_eq!(
            changed(CLAUSE + 4, 0x3F << 22),
            "unsupported vertex format 63"
        );
    }
}
