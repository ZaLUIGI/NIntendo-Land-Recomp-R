use super::*;
use nl_mii::random_mii;

fn mii(seed: u64) -> StoreData {
    random_mii(seed, "Tester").unwrap()
}

fn player(seat: u8, seed: u64) -> Player {
    Player {
        seat,
        name: format!("player {seat}"),
        mii: mii(seed),
    }
}

fn every_message() -> Vec<Message> {
    vec![
        Message::Hello {
            version: PROTOCOL_VERSION,
            name: "Anna Ünal".to_string(),
            mii: mii(1),
        },
        Message::Welcome { seat: 3 },
        Message::Refused {
            reason: Refusal::WrongVersion,
        },
        Message::Refused {
            reason: Refusal::Full,
        },
        Message::Refused {
            reason: Refusal::AlreadyPlaying,
        },
        Message::Roster {
            players: vec![player(0, 1), player(2, 2), player(4, 3)],
        },
        Message::Roster { players: vec![] },
        Message::TakeSeat { seat: 4 },
        Message::Start { input_delay: 2 },
        Message::Input {
            frame: 70_000,
            sample: vec![1, 2, 3, 4],
        },
        Message::Input {
            frame: 0,
            sample: vec![0xAB; MAX_INPUT_BYTES],
        },
        Message::Frame {
            frame: u32::MAX,
            samples: vec![
                SeatSample {
                    seat: 0,
                    sample: vec![9; 17],
                },
                SeatSample {
                    seat: 4,
                    sample: vec![],
                },
            ],
        },
        Message::Ping { nonce: 0xDEAD_BEEF },
        Message::Pong { nonce: 7 },
        Message::Leave,
    ]
}

fn body(frame: &[u8]) -> &[u8] {
    assert_eq!(
        usize::from(u16::from_be_bytes([frame[0], frame[1]])),
        frame.len() - 2
    );
    &frame[2..]
}

fn hello_bytes(name: &[u8], mii_bytes: &[u8]) -> Vec<u8> {
    let mut bytes = vec![TAG_HELLO, 0, 1];
    bytes.extend_from_slice(&(name.len() as u16).to_be_bytes());
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(mii_bytes);
    bytes
}

#[test]
fn every_message_survives_a_round_trip() {
    for message in every_message() {
        let frame = encode(&message).unwrap();
        assert_eq!(decode(body(&frame)).unwrap(), message);
    }
}

#[test]
fn integers_are_big_endian() {
    let frame = encode(&Message::Ping { nonce: 0x0102_0304 }).unwrap();
    assert_eq!(frame, [0, 5, TAG_PING, 1, 2, 3, 4]);
}

#[test]
fn unknown_tag() {
    assert_eq!(decode(&[0xEE]), Err(DecodeError::UnknownTag(0xEE)));
    assert_eq!(decode(&[0]), Err(DecodeError::UnknownTag(0)));
}

#[test]
fn unknown_refusal() {
    assert_eq!(
        decode(&[TAG_REFUSED, 9]),
        Err(DecodeError::UnknownRefusal(9))
    );
}

#[test]
fn truncated() {
    assert_eq!(decode(&[]), Err(DecodeError::Truncated));
    assert_eq!(decode(&[TAG_PING, 0, 0]), Err(DecodeError::Truncated));
    assert_eq!(
        decode(&[TAG_INPUT, 0, 0, 0, 1, 0, 5, 1, 2]),
        Err(DecodeError::Truncated)
    );
}

#[test]
fn trailing_bytes() {
    assert_eq!(decode(&[TAG_LEAVE, 0]), Err(DecodeError::TrailingBytes));
    assert_eq!(
        decode(&[TAG_WELCOME, 1, 1]),
        Err(DecodeError::TrailingBytes)
    );
}

#[test]
fn name_too_long() {
    let name = vec![b'a'; MAX_NAME_BYTES + 1];
    let bytes = hello_bytes(&name, mii(1).as_bytes());
    assert_eq!(decode(&bytes), Err(DecodeError::NameTooLong));
}

#[test]
fn name_at_the_limit_is_fine() {
    let name = vec![b'a'; MAX_NAME_BYTES];
    let bytes = hello_bytes(&name, mii(1).as_bytes());
    assert!(decode(&bytes).is_ok());
}

#[test]
fn name_not_utf8() {
    let bytes = hello_bytes(&[0xFF, 0xFE], mii(1).as_bytes());
    assert_eq!(decode(&bytes), Err(DecodeError::NameNotUtf8));
}

#[test]
fn sample_too_long() {
    let mut bytes = vec![TAG_INPUT, 0, 0, 0, 0];
    bytes.extend_from_slice(&((MAX_INPUT_BYTES + 1) as u16).to_be_bytes());
    bytes.extend_from_slice(&vec![0; MAX_INPUT_BYTES + 1]);
    assert_eq!(decode(&bytes), Err(DecodeError::SampleTooLong));
}

#[test]
fn a_huge_declared_length_is_rejected_before_it_is_read() {
    assert_eq!(
        decode(&[TAG_INPUT, 0, 0, 0, 0, 0xFF, 0xFF]),
        Err(DecodeError::SampleTooLong)
    );
}

#[test]
fn seat_out_of_range() {
    assert_eq!(
        decode(&[TAG_WELCOME, SEAT_COUNT as u8]),
        Err(DecodeError::SeatOutOfRange)
    );
    assert_eq!(
        decode(&[TAG_TAKE_SEAT, 200]),
        Err(DecodeError::SeatOutOfRange)
    );
}

#[test]
fn bad_mii() {
    let mut damaged = *mii(1).as_bytes();
    damaged[0x20] ^= 0xFF;
    let bytes = hello_bytes(b"x", &damaged);
    assert!(matches!(decode(&bytes), Err(DecodeError::BadMii(_))));
}

#[test]
fn too_many_items() {
    assert_eq!(
        decode(&[TAG_ROSTER, SEAT_COUNT as u8 + 1]),
        Err(DecodeError::TooManyItems)
    );
    assert_eq!(
        decode(&[TAG_FRAME, 0, 0, 0, 0, 200]),
        Err(DecodeError::TooManyItems)
    );
}

#[test]
fn encoding_refuses_what_breaks_a_limit() {
    let long_name = "n".repeat(MAX_NAME_BYTES + 1);
    let hello = Message::Hello {
        version: 1,
        name: long_name,
        mii: mii(1),
    };
    assert_eq!(encode(&hello), Err(EncodeError::NameTooLong));
    let input = Message::Input {
        frame: 0,
        sample: vec![0; MAX_INPUT_BYTES + 1],
    };
    assert_eq!(encode(&input), Err(EncodeError::SampleTooLong));
    assert_eq!(
        encode(&Message::Welcome { seat: 5 }),
        Err(EncodeError::SeatOutOfRange)
    );
    let roster = Message::Roster {
        players: (0..6).map(|_| player(0, 1)).collect(),
    };
    assert_eq!(encode(&roster), Err(EncodeError::TooManyItems));
}

#[test]
fn every_prefix_of_a_valid_message_decodes_without_panicking() {
    for message in every_message() {
        let frame = encode(&message).unwrap();
        let full = body(&frame);
        for end in 0..full.len() {
            assert!(decode(&full[..end]).is_err(), "prefix of {end} bytes");
        }
    }
}

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn random_bytes_decode_without_panicking() {
    let mut random = XorShift(0x9E37_79B9_7F4A_7C15);
    for _ in 0..5000 {
        let length = (random.next() % 300) as usize;
        let mut bytes: Vec<u8> = (0..length).map(|_| random.next() as u8).collect();
        // Most random tags are unknown; steer half of them into real messages.
        if let Some(tag) = bytes.first_mut() {
            *tag = (*tag % 12).max(1);
        }
        let _ = decode(&bytes);
    }
}

#[test]
fn damaged_valid_messages_decode_without_panicking() {
    let mut random = XorShift(12345);
    for message in every_message() {
        let frame = encode(&message).unwrap();
        for _ in 0..200 {
            let mut bytes = body(&frame).to_vec();
            let index = (random.next() % bytes.len() as u64) as usize;
            bytes[index] = random.next() as u8;
            let _ = decode(&bytes);
        }
    }
}
