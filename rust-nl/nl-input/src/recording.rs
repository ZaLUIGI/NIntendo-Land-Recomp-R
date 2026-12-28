//! GamePad samples on disk, one line per change:
//!
//! ```text
//! # read, then the sample in hex
//! 0 00000000...
//! 412 00008000...
//! ```
//!
//! The number counts the game's reads of the GamePad from zero. A sample
//! stays in force until the next line, so a held pose costs one line.

use crate::gamepad::{GamepadSample, SAMPLE_SIZE};
use std::fmt;
use std::io::{self, Write};

pub struct Recorder<W: Write> {
    out: W,
    last: Option<GamepadSample>,
}

impl<W: Write> Recorder<W> {
    pub fn new(mut out: W) -> io::Result<Self> {
        writeln!(out, "# read, then the sample in hex")?;
        Ok(Self { out, last: None })
    }

    /// Writes the sample unless it repeats the one before it.
    pub fn record(&mut self, read: u64, sample: &GamepadSample) -> io::Result<()> {
        if self.last.as_ref() == Some(sample) {
            return Ok(());
        }
        self.last = Some(*sample);
        write!(self.out, "{read} ")?;
        for byte in sample.0 {
            write!(self.out, "{byte:02x}")?;
        }
        writeln!(self.out)?;
        // A session usually ends with the game being closed, not this file.
        self.out.flush()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub reason: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}

impl std::error::Error for ParseError {}

pub struct Playback {
    changes: Vec<(u64, GamepadSample)>,
}

impl Playback {
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut changes: Vec<(u64, GamepadSample)> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let error = |reason| ParseError {
                line: index + 1,
                reason,
            };
            let (read, hex) = line
                .split_once(' ')
                .ok_or(error("expected a read and a sample"))?;
            let read: u64 = read
                .parse()
                .map_err(|_| error("the read is not a number"))?;
            if changes
                .last()
                .is_some_and(|(previous, _)| *previous >= read)
            {
                return Err(error("reads must go up"));
            }
            let sample =
                parse_sample(hex.trim()).ok_or(error("the sample is not 172 bytes of hex"))?;
            changes.push((read, sample));
        }
        Ok(Self { changes })
    }

    /// The sample in force at a read; none before the first line.
    pub fn sample_at(&self, read: u64) -> Option<&GamepadSample> {
        let later = self.changes.partition_point(|(start, _)| *start <= read);
        later.checked_sub(1).map(|index| &self.changes[index].1)
    }
}

fn parse_sample(hex: &str) -> Option<GamepadSample> {
    if hex.len() != SAMPLE_SIZE * 2 || !hex.is_ascii() {
        return None;
    }
    let mut sample = GamepadSample::default();
    for (index, byte) in sample.0.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(sample)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(first: u8) -> GamepadSample {
        let mut sample = GamepadSample::default();
        sample.0[0] = first;
        sample.0[SAMPLE_SIZE - 1] = 0xEE;
        sample
    }

    #[test]
    fn a_recording_plays_back_as_it_was_made() {
        let mut file = Vec::new();
        let mut recorder = Recorder::new(&mut file).unwrap();
        for (read, first) in [(0, 1), (1, 1), (2, 1), (3, 7), (4, 7), (5, 1)] {
            recorder.record(read, &sample(first)).unwrap();
        }
        let text = String::from_utf8(file).unwrap();
        assert_eq!(text.lines().count(), 4, "a header and one line per change");

        let playback = Playback::parse(&text).unwrap();
        for (read, first) in [(0, 1), (2, 1), (3, 7), (4, 7), (5, 1), (900, 1)] {
            assert_eq!(
                playback.sample_at(read),
                Some(&sample(first)),
                "read {read}"
            );
        }
    }

    #[test]
    fn nothing_plays_before_the_first_line() {
        let line = format!("10 {}", "00".repeat(SAMPLE_SIZE));
        let playback = Playback::parse(&line).unwrap();
        assert!(playback.sample_at(9).is_none());
        assert!(playback.sample_at(10).is_some());
    }

    #[test]
    fn bad_lines_are_reported_with_their_number() {
        let good = format!("4 {}", "00".repeat(SAMPLE_SIZE));
        let cases = [
            (
                "# note\nnonsense".to_string(),
                2,
                "expected a read and a sample",
            ),
            ("x 00".to_string(), 1, "the read is not a number"),
            (
                "3 00ff".to_string(),
                1,
                "the sample is not 172 bytes of hex",
            ),
            (format!("{good}\n{good}"), 2, "reads must go up"),
        ];
        for (text, line, reason) in cases {
            assert_eq!(
                Playback::parse(&text).err(),
                Some(ParseError { line, reason })
            );
        }
    }
}
