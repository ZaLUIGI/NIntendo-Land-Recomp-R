//! The console's zlib, for unpacking only.

use std::collections::HashMap;

use nl_guest::{Call, Fault, Guest, Module, NlAccess};
use zlib_rs::{Inflate, InflateError, InflateFlush, Status, adler32::adler32, crc32::crc32};

const STREAM_SIZE: u32 = 0x38;
const MAJOR_VERSION: u8 = b'1';
const GZIP_FIRST_BYTE: u8 = 0x1F;

const NEXT_IN: u32 = 0x00;
const NEXT_OUT: u32 = 0x0C;
const MESSAGE: u32 = 0x18;
const STATE: u32 = 0x1C;
const CHECKSUM: u32 = 0x30;
/// Where a buffer's other counters are, seen from its position.
const AVAILABLE: u32 = 4;
const TOTAL: u32 = 8;

const OK: i32 = 0;
const STREAM_END: i32 = 1;
const NEED_DICTIONARY: i32 = 2;
const STREAM_ERROR: i32 = -2;
const DATA_ERROR: i32 = -3;
const MEMORY_ERROR: i32 = -4;
const BUFFER_ERROR: i32 = -5;
const VERSION_ERROR: i32 = -6;

/// The open streams by the address of the title's stream object.
pub type Streams = HashMap<u32, Stream>;

pub fn library() -> Module<Streams> {
    Module::new("zlib125", CALLS)
}

static CALLS: &[Call<Streams>] = &[
    Call {
        symbol: "inflateInit_",
        run: |streams, guest| {
            let result = open_stream(streams, guest, guest.gpr[3], 15, guest.gpr[4], guest.gpr[5])?;
            guest.answer(result as u32)
        },
    },
    Call {
        symbol: "inflateInit2_",
        run: |streams, guest| {
            let result = open_stream(
                streams,
                guest,
                guest.gpr[3],
                guest.gpr[4] as i32,
                guest.gpr[5],
                guest.gpr[6],
            )?;
            guest.answer(result as u32)
        },
    },
    Call {
        symbol: "inflate",
        run: |streams, guest| {
            let result = unpack(streams, guest)?;
            guest.answer(result as u32)
        },
    },
    Call {
        symbol: "inflateEnd",
        run: |streams, guest| {
            let closed = streams.remove(&guest.gpr[3]);
            guest.answer(closed.map_or(STREAM_ERROR, |_| OK) as u32)
        },
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wrapper {
    None,
    Zlib,
    Gzip,
    /// The first byte tells zlib from gzip.
    Either,
}

pub struct Stream {
    inflate: Inflate,
    wrapper: Wrapper,
    checksum: u32,
}

impl Stream {
    /// `window_bits` holds the size of the window and, by its range, the
    /// wrapper around the data.
    fn new(window_bits: i32) -> Option<Self> {
        let wrapper = match window_bits {
            -15..=-8 => Wrapper::None,
            0 | 8..=15 => Wrapper::Zlib,
            16 | 24..=31 => Wrapper::Gzip,
            32 | 40..=47 => Wrapper::Either,
            _ => return None,
        };
        let bits = window_bits.unsigned_abs() as u8;
        Some(Self {
            inflate: Inflate::new(wrapper != Wrapper::None, bits),
            wrapper,
            checksum: u32::from(matches!(wrapper, Wrapper::Zlib | Wrapper::Either)),
        })
    }

    /// Returns zlib's result and how much of each buffer was used.
    fn step(&mut self, input: &[u8], output: &mut [u8], flush: InflateFlush) -> (i32, u32, u32) {
        if let (Wrapper::Either, Some(&first)) = (self.wrapper, input.first()) {
            let is_gzip = first == GZIP_FIRST_BYTE;
            self.wrapper = if is_gzip {
                Wrapper::Gzip
            } else {
                Wrapper::Zlib
            };
            self.checksum = u32::from(!is_gzip);
        }
        let (read, written) = (self.inflate.total_in(), self.inflate.total_out());
        let result = self.inflate.decompress(input, output, flush);
        let consumed = (self.inflate.total_in() - read) as u32;
        let produced = (self.inflate.total_out() - written) as u32;
        let unpacked = &output[..produced as usize];
        match self.wrapper {
            Wrapper::Zlib => self.checksum = adler32(self.checksum, unpacked),
            Wrapper::Gzip => self.checksum = crc32(self.checksum, unpacked),
            Wrapper::None | Wrapper::Either => {}
        }
        let code = match result {
            Ok(Status::Ok) => OK,
            Ok(Status::StreamEnd) => STREAM_END,
            Ok(Status::BufError) => BUFFER_ERROR,
            Err(InflateError::NeedDict { dict_id }) => {
                self.checksum = dict_id;
                NEED_DICTIONARY
            }
            Err(InflateError::StreamError) => STREAM_ERROR,
            Err(InflateError::DataError) => DATA_ERROR,
            Err(InflateError::MemError) => MEMORY_ERROR,
        };
        (code, consumed, produced)
    }
}

fn open_stream(
    streams: &mut Streams,
    guest: &mut Guest,
    address: u32,
    window_bits: i32,
    version: u32,
    size: u32,
) -> Result<i32, Fault> {
    if version == 0 || size != STREAM_SIZE {
        return Ok(VERSION_ERROR);
    }
    let mut major = [0];
    guest.memory.read(version, &mut major)?;
    if major[0] != MAJOR_VERSION {
        return Ok(VERSION_ERROR);
    }
    if address == 0 {
        return Ok(STREAM_ERROR);
    }
    guest.memory.check(address, STREAM_SIZE, NlAccess::Write)?;
    streams.remove(&address);
    let Some(stream) = Stream::new(window_bits) else {
        return Ok(STREAM_ERROR);
    };
    for offset in [NEXT_IN + TOTAL, NEXT_OUT + TOTAL, MESSAGE, STATE] {
        guest.write_word(address + offset, 0)?;
    }
    guest.write_word(address + CHECKSUM, stream.checksum)?;
    streams.insert(address, stream);
    Ok(OK)
}

fn unpack(streams: &mut Streams, guest: &mut Guest) -> Result<i32, Fault> {
    let address = guest.gpr[3];
    let flush = InflateFlush::try_from(guest.gpr[4] as i32).unwrap_or_default();
    let Some(stream) = streams.get_mut(&address) else {
        return Ok(STREAM_ERROR);
    };
    let input = guest.read_word(address + NEXT_IN)?;
    let input_size = guest.read_word(address + NEXT_IN + AVAILABLE)?;
    let output = guest.read_word(address + NEXT_OUT)?;
    let output_size = guest.read_word(address + NEXT_OUT + AVAILABLE)?;
    if output == 0 || (input == 0 && input_size != 0) {
        return Ok(STREAM_ERROR);
    }
    guest.memory.check(input, input_size, NlAccess::Read)?;
    guest.memory.check(output, output_size, NlAccess::Write)?;

    let mut packed = vec![0; input_size as usize];
    guest.memory.read(input, &mut packed)?;
    let mut unpacked = vec![0; output_size as usize];
    let (code, consumed, produced) = stream.step(&packed, &mut unpacked, flush);
    guest.memory.write(output, &unpacked[..produced as usize])?;
    advance(guest, address + NEXT_IN, consumed)?;
    advance(guest, address + NEXT_OUT, produced)?;
    guest.write_word(address + CHECKSUM, stream.checksum)?;
    Ok(code)
}

/// Moves a buffer's position and counters on by what was used of it.
fn advance(guest: &mut Guest, buffer: u32, used: u32) -> Result<(), Fault> {
    let position = guest.read_word(buffer)?;
    let available = guest.read_word(buffer + AVAILABLE)?;
    let total = guest.read_word(buffer + TOTAL)?;
    guest.write_word(buffer, position.wrapping_add(used))?;
    guest.write_word(buffer + AVAILABLE, available - used)?;
    guest.write_word(buffer + TOTAL, total.wrapping_add(used))
}
