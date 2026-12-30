//! One voice: a sound in the title's memory and how far it has played.

use nl_guest::{Fault, Memory};

const FORMAT_ADPCM: u16 = 0x00;
const FORMAT_PCM16: u16 = 0x0A;
const FORMAT_PCM8: u16 = 0x19;

/// ADPCM comes in frames of 16 nibbles, and the first two are its header.
const FRAME_NIBBLES: u32 = 16;
const HEADER_NIBBLES: u32 = 2;

const FULL_VOLUME: u16 = 0x8000;
const ONE_SAMPLE: u32 = 0x1_0000;
const LINE: usize = 8;

/// Reads the title's memory in small pieces, as most samples share one.
pub struct Reader<'a> {
    memory: &'a dyn Memory,
    line: [u8; LINE],
    address: Option<u32>,
}

impl<'a> Reader<'a> {
    pub fn new(memory: &'a dyn Memory) -> Self {
        Self {
            memory,
            line: [0; LINE],
            address: None,
        }
    }

    fn byte(&mut self, address: u32) -> Result<u8, Fault> {
        let offset = address as usize % LINE;
        let start = address - offset as u32;
        if self.address != Some(start) {
            self.address = None;
            self.memory.read(start, &mut self.line)?;
            self.address = Some(start);
        }
        Ok(self.line[offset])
    }
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub acquired: bool,
    pub playing: bool,
    pub looping: bool,
    pub streaming: bool,
    pub format: u16,
    pub volume: u16,
    pub volume_delta: i16,
    pub data: u32,
    pub loop_offset: u32,
    pub end_offset: u32,
    pub current_offset: u32,
    pub loop_count: u32,
    /// Samples to move on for each one played, in 65536ths.
    pub ratio: u32,
    pub fraction: u32,
    pub header: u16,
    pub coefficients: [i16; 16],
    pub previous: [i16; 2],
    pub loop_header: u16,
    pub loop_previous: [i16; 2],
    pub mix: [u16; 2],
    pub mix_delta: [i16; 2],
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            acquired: false,
            playing: false,
            looping: false,
            streaming: false,
            format: FORMAT_ADPCM,
            volume: FULL_VOLUME,
            volume_delta: 0,
            data: 0,
            loop_offset: 0,
            end_offset: 0,
            current_offset: 0,
            loop_count: 0,
            ratio: ONE_SAMPLE,
            fraction: 0,
            header: 0,
            coefficients: [0; 16],
            previous: [0; 2],
            loop_header: 0,
            loop_previous: [0; 2],
            mix: [0; 2],
            mix_delta: [0; 2],
        }
    }
}

impl Voice {
    /// Adds the voice to the left and right samples of one frame.
    pub fn play(&mut self, reader: &mut Reader, mixed: &mut [[i64; 2]]) -> Result<(), Fault> {
        for sides in mixed {
            if !self.playing {
                break;
            }
            let sample = scale(i64::from(self.resampled(reader)?), self.volume);
            for (side, volume) in sides.iter_mut().zip(self.mix) {
                *side += scale(sample, volume);
            }
            self.volume = ramp(self.volume, self.volume_delta);
            for (volume, delta) in self.mix.iter_mut().zip(self.mix_delta) {
                *volume = ramp(*volume, delta);
            }
            self.fraction = self.fraction.wrapping_add(self.ratio);
            while self.fraction >= ONE_SAMPLE && self.playing {
                self.fraction -= ONE_SAMPLE;
                self.advance(reader)?;
            }
        }
        Ok(())
    }

    /// Decodes the sample at the current offset and steps past it, without
    /// touching the data behind it.
    pub fn next_sample(&mut self, reader: &mut Reader) -> Result<i16, Fault> {
        let sample = self.sample(reader)?;
        self.previous = [sample, self.previous[0]];
        self.current_offset = self.current_offset.wrapping_add(1);
        Ok(sample)
    }

    fn resampled(&mut self, reader: &mut Reader) -> Result<i16, Fault> {
        let current = self.sample(reader)?;
        if self.fraction == 0 {
            return Ok(current);
        }
        // Looking ahead on a copy follows loops and frame headers.
        let mut ahead = *self;
        if !ahead.advance(reader)? {
            return Ok(current);
        }
        let step = i64::from(ahead.sample(reader)?) - i64::from(current);
        let part = step * i64::from(self.fraction) / i64::from(ONE_SAMPLE);
        Ok((i64::from(current) + part) as i16)
    }

    fn sample(&mut self, reader: &mut Reader) -> Result<i16, Fault> {
        if self.data == 0 {
            return Ok(0);
        }
        match self.format {
            FORMAT_PCM16 => {
                let address = self.data.wrapping_add(self.current_offset.wrapping_mul(2));
                let bytes = [reader.byte(address)?, reader.byte(address.wrapping_add(1))?];
                Ok(i16::from_be_bytes(bytes))
            }
            FORMAT_PCM8 => {
                let byte = reader.byte(self.data.wrapping_add(self.current_offset))?;
                Ok(i16::from_be_bytes([byte, 0]))
            }
            FORMAT_ADPCM => self.adpcm_sample(reader),
            _ => Ok(0),
        }
    }

    fn adpcm_sample(&mut self, reader: &mut Reader) -> Result<i16, Fault> {
        self.skip_header(reader)?;
        let packed = self.packed(reader)?;
        let nibble = if self.current_offset.is_multiple_of(2) {
            packed >> 4
        } else {
            packed & 0xF
        };
        // The nibble is a signed number.
        let nibble = i32::from((nibble << 4) as i8 >> 4);
        let predictor = usize::from(self.header >> 4 & 7) * 2;
        let part = |index: usize| {
            i32::from(self.coefficients[predictor + index]) * i32::from(self.previous[index])
        };
        let predicted = part(0).wrapping_add(part(1)).wrapping_add(0x400) >> 11;
        let decoded = (nibble << (self.header & 0xF)) + predicted;
        Ok(clamp_sample(i64::from(decoded)))
    }

    fn packed(&self, reader: &mut Reader) -> Result<u8, Fault> {
        reader.byte(self.data.wrapping_add(self.current_offset / 2))
    }

    fn skip_header(&mut self, reader: &mut Reader) -> Result<(), Fault> {
        if self.current_offset % FRAME_NIBBLES < HEADER_NIBBLES {
            self.header = u16::from(self.packed(reader)?);
            self.current_offset = self.current_offset.wrapping_add(HEADER_NIBBLES);
        }
        Ok(())
    }

    /// Moves on by one sample. Returns false if the voice has ended.
    fn advance(&mut self, reader: &mut Reader) -> Result<bool, Fault> {
        let sample = self.sample(reader)?;
        self.previous = [sample, self.previous[0]];
        if self.current_offset != self.end_offset {
            self.current_offset = self.current_offset.wrapping_add(1);
            if self.format == FORMAT_ADPCM {
                self.skip_header(reader)?;
            }
            return Ok(true);
        }
        self.loop_count = self.loop_count.wrapping_add(1);
        if !self.looping {
            self.playing = false;
            return Ok(false);
        }
        self.current_offset = self.loop_offset;
        self.header = self.loop_header;
        if !self.streaming {
            self.previous = self.loop_previous;
        }
        Ok(true)
    }
}

pub fn clamp_sample(sample: i64) -> i16 {
    sample.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

fn scale(sample: i64, volume: u16) -> i64 {
    sample * i64::from(volume) / i64::from(FULL_VOLUME)
}

fn ramp(volume: u16, delta: i16) -> u16 {
    volume.saturating_add_signed(delta)
}
