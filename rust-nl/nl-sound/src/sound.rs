//! The mixer and the frames it has ready.

use std::collections::VecDeque;

use nl_guest::{Console, Fault, Memory};

use crate::NL_SOUND_FRAME_SAMPLES;
use crate::voice::{Reader, Voice, clamp_sample};

const VOICES: usize = 96;
/// Where the title finds the first voice object, and the size of each.
pub(crate) const VOICE_OBJECTS: u32 = 0x0101_2000;
pub(crate) const VOICE_OBJECT_SIZE: u32 = 0x58;
pub(crate) const VOICE_IS_PLAYING: u32 = 0x04;
pub(crate) const VOICE_CURRENT_OFFSET: u32 = 0x40;

/// What a voice plays in one frame, at 32 kHz.
pub(crate) const VOICE_SAMPLES: usize = 96;
/// What a device plays in one frame, at 48 kHz.
pub(crate) const SAMPLES: usize = NL_SOUND_FRAME_SAMPLES / 2;
const SAMPLE_SIZE: usize = 4;
const CHANNEL_SIZE: usize = SAMPLES * SAMPLE_SIZE;
const CHANNEL_TABLE: u32 = 0x10;
const CHANNEL_DATA: u32 = 0x100;

/// Room for every callback that can finish before the host takes the frames.
const MOST_READY_FRAMES: usize = 64;

/// Something that plays sound, and what its final mix callback gets.
struct Device {
    data: u32,
    channels: u16,
    count: u16,
}

const TV: usize = 0;
static DEVICES: [Device; 2] = [
    Device {
        data: 0x0101_D000,
        channels: 6,
        count: 1,
    },
    Device {
        data: 0x0101_E000,
        channels: 4,
        count: 2,
    },
];

impl Device {
    fn channel_slots(&self) -> usize {
        usize::from(self.channels * self.count)
    }

    fn silence(&self, memory: &mut dyn Memory) -> Result<(), Fault> {
        let silence = vec![0; self.channel_slots() * CHANNEL_SIZE];
        memory.write(self.data + CHANNEL_DATA, &silence)
    }

    /// Writes the object that the final mix callback gets.
    fn describe(&self, memory: &mut dyn Memory) -> Result<(), Fault> {
        memory.write(self.data, &(self.data + CHANNEL_TABLE).to_be_bytes())?;
        let sizes = [self.channels, SAMPLES as u16, self.count, self.channels];
        memory.write(self.data + 4, &sizes.map(u16::to_be_bytes).concat())?;
        for slot in 0..self.channel_slots() as u32 {
            let samples = self.data + CHANNEL_DATA + slot * CHANNEL_SIZE as u32;
            let entry = self.data + CHANNEL_TABLE + slot * 4;
            memory.write(entry, &samples.to_be_bytes())?;
        }
        self.silence(memory)
    }
}

/// Brings the voices to the rate of the devices, with straight lines between
/// the samples.
#[derive(Default)]
struct Upsampler {
    /// The end of the frame before.
    last: [i64; 2],
}

impl Upsampler {
    fn convert(&mut self, voices: &[[i64; 2]; VOICE_SAMPLES]) -> [[i64; 2]; SAMPLES] {
        let last = self.last;
        self.last = voices[VOICE_SAMPLES - 1];
        let sample = |index: usize| index.checked_sub(1).map_or(last, |index| voices[index]);
        std::array::from_fn(|index| {
            let place = index * VOICE_SAMPLES;
            let part = (place % SAMPLES) as i64;
            let (from, to) = (sample(place / SAMPLES), sample(place / SAMPLES + 1));
            std::array::from_fn(|side| from[side] + (to[side] - from[side]) * part / SAMPLES as i64)
        })
    }
}

pub struct Sound {
    /// The sound frames that are due, in ninths.
    frame_phase: u32,
    pub voices: [Voice; VOICES],
    upsampler: Upsampler,
    pub frame_callback: u32,
    final_mix_callbacks: [u32; DEVICES.len()],
    /// How many times the title has asked not to be interrupted.
    pub protection: i32,
    ready: VecDeque<[i16; NL_SOUND_FRAME_SAMPLES]>,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            voices: [Voice::default(); VOICES],
            upsampler: Upsampler::default(),
            frame_callback: 0,
            final_mix_callbacks: [0; DEVICES.len()],
            protection: 0,
            frame_phase: 0,
            ready: VecDeque::with_capacity(MOST_READY_FRAMES),
        }
    }
}

impl Sound {
    /// A video frame lasts 50/9 sound frames.
    pub fn video_frame(&mut self) {
        self.frame_phase += 50;
    }

    pub fn take_due_frame(&mut self) -> bool {
        let due = self.frame_phase >= 9;
        if due {
            self.frame_phase -= 9;
        }
        due
    }

    pub fn final_mix_callback(&self, device: u32) -> Option<u32> {
        self.final_mix_callbacks.get(device as usize).copied()
    }

    /// Returns the address of the object the callback gets. `device` must
    /// have a final mix callback.
    pub fn set_final_mix_callback(
        &mut self,
        memory: &mut dyn Memory,
        device: u32,
        callback: u32,
    ) -> Result<u32, Fault> {
        let described = &DEVICES[device as usize];
        described.describe(memory)?;
        self.final_mix_callbacks[device as usize] = callback;
        Ok(described.data)
    }

    pub fn start_frame<C: Memory + Console>(&mut self, console: &mut C) -> Result<(), Fault> {
        console.queue_callback(self.frame_callback, 0, false)?;
        // The TV is mixed ahead of its final mix callback; with none set, here.
        if self.final_mix_callbacks[TV] == 0 {
            self.before_callback(console, DEVICES[TV].data)?;
            self.after_callback(console, DEVICES[TV].data)?;
        }
        for (callback, device) in self.final_mix_callbacks.iter().zip(&DEVICES) {
            console.queue_callback(*callback, device.data, false)?;
        }
        Ok(())
    }

    pub fn before_callback(&mut self, memory: &mut dyn Memory, data: u32) -> Result<(), Fault> {
        if data != DEVICES[TV].data {
            return Ok(());
        }
        let mixed = self.mix(memory)?;
        let mixed = self.upsampler.convert(&mixed);
        let mut channels = vec![0; DEVICES[TV].channel_slots() * CHANNEL_SIZE];
        for (side, channel) in channels.as_chunks_mut::<CHANNEL_SIZE>().0[..2]
            .iter_mut()
            .enumerate()
        {
            for (bytes, sample) in channel
                .as_chunks_mut::<SAMPLE_SIZE>()
                .0
                .iter_mut()
                .zip(&mixed)
            {
                let sample = i32::from(clamp_sample(sample[side]));
                *bytes = sample.to_be_bytes();
            }
        }
        memory.write(data + CHANNEL_DATA, &channels)
    }

    pub(crate) fn mix(
        &mut self,
        memory: &mut dyn Memory,
    ) -> Result<[[i64; 2]; VOICE_SAMPLES], Fault> {
        let mut mixed = [[0; 2]; VOICE_SAMPLES];
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if !voice.acquired || !voice.playing {
                continue;
            }
            voice.play(&mut Reader::new(memory), &mut mixed)?;
            let object = VOICE_OBJECTS + index as u32 * VOICE_OBJECT_SIZE;
            let playing = u32::from(voice.playing);
            memory.write(object + VOICE_IS_PLAYING, &playing.to_be_bytes())?;
            let offset = voice.current_offset.to_be_bytes();
            memory.write(object + VOICE_CURRENT_OFFSET, &offset)?;
        }
        Ok(mixed)
    }

    pub fn after_callback(&mut self, memory: &mut dyn Memory, data: u32) -> Result<(), Fault> {
        let Some(index) = DEVICES.iter().position(|device| device.data == data) else {
            return Ok(());
        };
        if index == TV {
            let mut sides = [0; 2 * CHANNEL_SIZE];
            memory.read(data + CHANNEL_DATA, &mut sides)?;
            self.keep_frame(&sides);
        }
        DEVICES[index].silence(memory)
    }

    /// `sides` holds all left samples and then all right ones.
    fn keep_frame(&mut self, sides: &[u8; 2 * CHANNEL_SIZE]) {
        let mut frame = [0; NL_SOUND_FRAME_SAMPLES];
        for (index, bytes) in sides.as_chunks::<SAMPLE_SIZE>().0.iter().enumerate() {
            let sample = i64::from(i32::from_be_bytes(*bytes));
            frame[index % SAMPLES * 2 + index / SAMPLES] = clamp_sample(sample);
        }
        if self.ready.len() == MOST_READY_FRAMES {
            self.ready.pop_front();
        }
        self.ready.push_back(frame);
    }

    pub fn take_frame(&mut self) -> Option<[i16; NL_SOUND_FRAME_SAMPLES]> {
        self.ready.pop_front()
    }
}
