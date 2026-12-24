//! The messages two ends exchange and their bytes. A frame on the wire is a
//! big-endian `u16` length, then one tag byte, then the fields.

use std::fmt;
use std::io;

use nl_mii::{STORE_DATA_SIZE, StoreData};

pub const PROTOCOL_VERSION: u16 = 1;
pub const SEAT_COUNT: usize = 5;
pub const GAMEPAD_SEAT: u8 = 0;
/// UTF-8 bytes.
pub const MAX_NAME_BYTES: usize = 32;
/// One controller sample.
pub const MAX_INPUT_BYTES: usize = 0x200;
/// One encoded message, length prefix not counted.
pub const MAX_FRAME_BYTES: usize = 0x4000;

const TAG_HELLO: u8 = 1;
const TAG_WELCOME: u8 = 2;
const TAG_REFUSED: u8 = 3;
const TAG_ROSTER: u8 = 4;
const TAG_TAKE_SEAT: u8 = 5;
const TAG_START: u8 = 6;
const TAG_INPUT: u8 = 7;
const TAG_FRAME: u8 = 8;
const TAG_PING: u8 = 9;
const TAG_PONG: u8 = 10;
const TAG_LEAVE: u8 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    WrongVersion,
    Full,
    AlreadyPlaying,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub seat: u8,
    pub name: String,
    pub mii: StoreData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatSample {
    pub seat: u8,
    pub sample: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Client to host, first message on a link.
    Hello {
        version: u16,
        name: String,
        mii: StoreData,
    },
    Welcome {
        seat: u8,
    },
    /// The host closes the link after sending this.
    Refused {
        reason: Refusal,
    },
    /// Sorted by seat.
    Roster {
        players: Vec<Player>,
    },
    TakeSeat {
        seat: u8,
    },
    /// Play begins at frame 0.
    Start {
        input_delay: u8,
    },
    Input {
        frame: u32,
        sample: Vec<u8>,
    },
    Frame {
        frame: u32,
        samples: Vec<SeatSample>,
    },
    Ping {
        nonce: u32,
    },
    Pong {
        nonce: u32,
    },
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    NameTooLong,
    SampleTooLong,
    SeatOutOfRange,
    TooManyItems,
    FrameTooLong,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameTooLong => write!(f, "a name holds at most {MAX_NAME_BYTES} bytes"),
            Self::SampleTooLong => write!(f, "a sample holds at most {MAX_INPUT_BYTES} bytes"),
            Self::SeatOutOfRange => write!(f, "there are {SEAT_COUNT} seats"),
            Self::TooManyItems => write!(f, "a list holds at most {SEAT_COUNT} items"),
            Self::FrameTooLong => write!(f, "a message holds at most {MAX_FRAME_BYTES} bytes"),
        }
    }
}

impl std::error::Error for EncodeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    UnknownTag(u8),
    UnknownRefusal(u8),
    Truncated,
    TrailingBytes,
    NameTooLong,
    NameNotUtf8,
    SampleTooLong,
    SeatOutOfRange,
    BadMii(nl_mii::Error),
    TooManyItems,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTag(tag) => write!(f, "unknown message tag {tag}"),
            Self::UnknownRefusal(code) => write!(f, "unknown refusal {code}"),
            Self::Truncated => write!(f, "the message ends early"),
            Self::TrailingBytes => write!(f, "the message has bytes left over"),
            Self::NameTooLong => write!(f, "a name holds at most {MAX_NAME_BYTES} bytes"),
            Self::NameNotUtf8 => write!(f, "a name is not valid UTF-8"),
            Self::SampleTooLong => write!(f, "a sample holds at most {MAX_INPUT_BYTES} bytes"),
            Self::SeatOutOfRange => write!(f, "there are {SEAT_COUNT} seats"),
            Self::BadMii(error) => write!(f, "bad Mii: {error}"),
            Self::TooManyItems => write!(f, "a list holds at most {SEAT_COUNT} items"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Fails if the message breaks a limit; the result includes the length prefix.
pub fn encode(message: &Message) -> Result<Vec<u8>, EncodeError> {
    let mut body = Vec::new();
    match message {
        Message::Hello { version, name, mii } => {
            body.push(TAG_HELLO);
            body.extend_from_slice(&version.to_be_bytes());
            put_name(&mut body, name)?;
            body.extend_from_slice(mii.as_bytes());
        }
        Message::Welcome { seat } => {
            body.push(TAG_WELCOME);
            put_seat(&mut body, *seat)?;
        }
        Message::Refused { reason } => {
            body.push(TAG_REFUSED);
            body.push(refusal_code(*reason));
        }
        Message::Roster { players } => {
            body.push(TAG_ROSTER);
            put_count(&mut body, players.len())?;
            for player in players {
                put_seat(&mut body, player.seat)?;
                put_name(&mut body, &player.name)?;
                body.extend_from_slice(player.mii.as_bytes());
            }
        }
        Message::TakeSeat { seat } => {
            body.push(TAG_TAKE_SEAT);
            put_seat(&mut body, *seat)?;
        }
        Message::Start { input_delay } => body.extend_from_slice(&[TAG_START, *input_delay]),
        Message::Input { frame, sample } => {
            body.push(TAG_INPUT);
            body.extend_from_slice(&frame.to_be_bytes());
            put_sample(&mut body, sample)?;
        }
        Message::Frame { frame, samples } => {
            body.push(TAG_FRAME);
            body.extend_from_slice(&frame.to_be_bytes());
            put_count(&mut body, samples.len())?;
            for entry in samples {
                put_seat(&mut body, entry.seat)?;
                put_sample(&mut body, &entry.sample)?;
            }
        }
        Message::Ping { nonce } => {
            body.push(TAG_PING);
            body.extend_from_slice(&nonce.to_be_bytes());
        }
        Message::Pong { nonce } => {
            body.push(TAG_PONG);
            body.extend_from_slice(&nonce.to_be_bytes());
        }
        Message::Leave => body.push(TAG_LEAVE),
    }
    if body.len() > MAX_FRAME_BYTES {
        return Err(EncodeError::FrameTooLong);
    }
    let mut frame = Vec::with_capacity(body.len() + 2);
    frame.extend_from_slice(&(body.len() as u16).to_be_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

fn put_name(out: &mut Vec<u8>, name: &str) -> Result<(), EncodeError> {
    if name.len() > MAX_NAME_BYTES {
        return Err(EncodeError::NameTooLong);
    }
    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    Ok(())
}

fn put_sample(out: &mut Vec<u8>, sample: &[u8]) -> Result<(), EncodeError> {
    if sample.len() > MAX_INPUT_BYTES {
        return Err(EncodeError::SampleTooLong);
    }
    out.extend_from_slice(&(sample.len() as u16).to_be_bytes());
    out.extend_from_slice(sample);
    Ok(())
}

fn put_seat(out: &mut Vec<u8>, seat: u8) -> Result<(), EncodeError> {
    if usize::from(seat) >= SEAT_COUNT {
        return Err(EncodeError::SeatOutOfRange);
    }
    out.push(seat);
    Ok(())
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), EncodeError> {
    if count > SEAT_COUNT {
        return Err(EncodeError::TooManyItems);
    }
    out.push(count as u8);
    Ok(())
}

fn refusal_code(reason: Refusal) -> u8 {
    match reason {
        Refusal::WrongVersion => 1,
        Refusal::Full => 2,
        Refusal::AlreadyPlaying => 3,
    }
}

/// Reads the bytes after the length prefix. Every length is checked against
/// the limits and the bytes left before anything is allocated.
pub fn decode(bytes: &[u8]) -> Result<Message, DecodeError> {
    let mut reader = Reader { rest: bytes };
    let message = match reader.u8()? {
        TAG_HELLO => Message::Hello {
            version: reader.u16()?,
            name: reader.name()?,
            mii: reader.mii()?,
        },
        TAG_WELCOME => Message::Welcome {
            seat: reader.seat()?,
        },
        TAG_REFUSED => Message::Refused {
            reason: match reader.u8()? {
                1 => Refusal::WrongVersion,
                2 => Refusal::Full,
                3 => Refusal::AlreadyPlaying,
                code => return Err(DecodeError::UnknownRefusal(code)),
            },
        },
        TAG_ROSTER => {
            let count = reader.count()?;
            let mut players = Vec::with_capacity(count);
            for _ in 0..count {
                players.push(Player {
                    seat: reader.seat()?,
                    name: reader.name()?,
                    mii: reader.mii()?,
                });
            }
            Message::Roster { players }
        }
        TAG_TAKE_SEAT => Message::TakeSeat {
            seat: reader.seat()?,
        },
        TAG_START => Message::Start {
            input_delay: reader.u8()?,
        },
        TAG_INPUT => Message::Input {
            frame: reader.u32()?,
            sample: reader.sample()?,
        },
        TAG_FRAME => {
            let frame = reader.u32()?;
            let count = reader.count()?;
            let mut samples = Vec::with_capacity(count);
            for _ in 0..count {
                samples.push(SeatSample {
                    seat: reader.seat()?,
                    sample: reader.sample()?,
                });
            }
            Message::Frame { frame, samples }
        }
        TAG_PING => Message::Ping {
            nonce: reader.u32()?,
        },
        TAG_PONG => Message::Pong {
            nonce: reader.u32()?,
        },
        TAG_LEAVE => Message::Leave,
        tag => return Err(DecodeError::UnknownTag(tag)),
    };
    if !reader.rest.is_empty() {
        return Err(DecodeError::TrailingBytes);
    }
    Ok(message)
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], DecodeError> {
        if count > self.rest.len() {
            return Err(DecodeError::Truncated);
        }
        let (taken, rest) = self.rest.split_at(count);
        self.rest = rest;
        Ok(taken)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn seat(&mut self) -> Result<u8, DecodeError> {
        let seat = self.u8()?;
        if usize::from(seat) >= SEAT_COUNT {
            return Err(DecodeError::SeatOutOfRange);
        }
        Ok(seat)
    }

    fn count(&mut self) -> Result<usize, DecodeError> {
        let count = usize::from(self.u8()?);
        if count > SEAT_COUNT {
            return Err(DecodeError::TooManyItems);
        }
        Ok(count)
    }

    fn name(&mut self) -> Result<String, DecodeError> {
        let length = usize::from(self.u16()?);
        if length > MAX_NAME_BYTES {
            return Err(DecodeError::NameTooLong);
        }
        let bytes = self.take(length)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| DecodeError::NameNotUtf8)
    }

    fn sample(&mut self) -> Result<Vec<u8>, DecodeError> {
        let length = usize::from(self.u16()?);
        if length > MAX_INPUT_BYTES {
            return Err(DecodeError::SampleTooLong);
        }
        Ok(self.take(length)?.to_vec())
    }

    fn mii(&mut self) -> Result<StoreData, DecodeError> {
        StoreData::from_bytes(self.take(STORE_DATA_SIZE)?).map_err(DecodeError::BadMii)
    }
}

pub(crate) fn check_name(name: &str) -> io::Result<()> {
    if name.len() > MAX_NAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            EncodeError::NameTooLong,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
