//! The TV's sound, played through an SDL audio stream.

use crate::sdl;
use std::ptr::null_mut;

/// What the stream is fed, in stereo frames a second.
pub const OUTPUT_RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const FRAME_BYTES: i32 = 4;
/// Sound waiting beyond this is dropped, so it never falls far behind.
const MOST_QUEUED: i32 = OUTPUT_RATE as i32 / 5 * FRAME_BYTES;
/// Silence put ahead of a stream that ran dry, to ride out uneven frames.
const CUSHION_FRAMES: usize = OUTPUT_RATE as usize / 25;

/// Changes the sample rate by drawing straight lines between samples.
#[derive(Default)]
pub struct Resampler {
    last: [i16; CHANNELS],
    /// How far past `last` the next output lies, in output rate units.
    position: u32,
}

impl Resampler {
    pub fn convert(&mut self, input: &[i16], rate: u32, out: &mut Vec<i16>) {
        for next in input.as_chunks::<CHANNELS>().0 {
            while self.position < OUTPUT_RATE {
                for (channel, last) in self.last.iter().enumerate() {
                    let step = i64::from(next[channel]) - i64::from(*last);
                    let part = step * i64::from(self.position) / i64::from(OUTPUT_RATE);
                    out.push((i64::from(*last) + part) as i16);
                }
                self.position += rate;
            }
            self.position -= OUTPUT_RATE;
            self.last.copy_from_slice(next);
        }
    }
}

/// Scales signed 16-bit PCM samples by a 0..=100 percentage.
pub fn apply_volume(samples: &mut [i16], percent: u32) {
    let gain = percent.min(100) as i32;
    if gain == 100 {
        return;
    }
    if gain == 0 {
        samples.fill(0);
        return;
    }
    for sample in samples {
        *sample = ((i32::from(*sample) * gain) / 100) as i16;
    }
}

/// Silent when there is no device to open.
pub struct Audio {
    stream: sdl::Handle,
    resampler: Resampler,
    converted: Vec<i16>,
    volume: u32,
    muted: bool,
}

impl Audio {
    pub fn silent() -> Self {
        Self {
            stream: null_mut(),
            resampler: Resampler::default(),
            converted: Vec::new(),
            volume: 100,
            muted: false,
        }
    }

    pub fn set_volume(&mut self, percent: u32) {
        self.volume = percent.min(100);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn open() -> Self {
        Self::open_device("")
    }

    /// Opens the matching playback device name (case-insensitive exact or
    /// substring), falling back to the system default when empty or missing.
    pub fn open_device(preferred: &str) -> Self {
        let mut audio = Self::silent();
        let spec = sdl::AudioSpec {
            format: sdl::AUDIO_S16,
            channels: CHANNELS as i32,
            freq: OUTPUT_RATE as i32,
        };
        unsafe {
            if !sdl::SDL_InitSubSystem(sdl::INIT_AUDIO) {
                return audio;
            }
            let device = find_playback_device(preferred).unwrap_or(sdl::DEFAULT_PLAYBACK);
            let stream = sdl::SDL_OpenAudioDeviceStream(device, &spec, null_mut(), null_mut());
            if !stream.is_null() && sdl::SDL_ResumeAudioStreamDevice(stream) {
                audio.stream = stream;
            } else if !stream.is_null() {
                sdl::SDL_DestroyAudioStream(stream);
            }
        }
        audio
    }

    /// Queues stereo samples taken at `rate`; never waits for the device.
    pub fn play(&mut self, samples: &[i16], rate: u32) {
        if self.stream.is_null() || rate == 0 {
            return;
        }
        let queued = unsafe { sdl::SDL_GetAudioStreamQueued(self.stream) };
        self.converted.clear();
        if queued <= 0 {
            self.converted.resize(CUSHION_FRAMES * CHANNELS, 0);
        }
        self.resampler.convert(samples, rate, &mut self.converted);
        let effective_volume = if self.muted { 0 } else { self.volume };
        apply_volume(&mut self.converted, effective_volume);
        if queued < MOST_QUEUED {
            let bytes = std::mem::size_of_val(self.converted.as_slice()) as i32;
            unsafe {
                sdl::SDL_PutAudioStreamData(self.stream, self.converted.as_ptr().cast(), bytes);
            }
        }
    }

    pub fn release(&mut self) {
        if !self.stream.is_null() {
            unsafe { sdl::SDL_DestroyAudioStream(self.stream) };
            self.stream = null_mut();
        }
    }
}

/// Picks a matching playback device id from SDL's enumerated device names.
pub fn match_device_name(devices: &[(u32, String)], preferred: &str) -> Option<u32> {
    let needle = preferred.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    if let Some(&(id, _)) = devices
        .iter()
        .find(|(_, name)| name.to_ascii_lowercase() == needle)
    {
        return Some(id);
    }
    devices
        .iter()
        .find(|(_, name)| name.to_ascii_lowercase().contains(&needle))
        .map(|&(id, _)| id)
}

unsafe fn find_playback_device(preferred: &str) -> Option<u32> {
    if preferred.trim().is_empty() {
        return None;
    }
    let mut count = 0i32;
    let ids = unsafe { sdl::SDL_GetAudioPlaybackDevices(&mut count) };
    if ids.is_null() || count <= 0 {
        if !ids.is_null() {
            unsafe { sdl::SDL_free(ids.cast()) };
        }
        return None;
    }
    let mut devices = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let id = unsafe { *ids.add(i) };
        let name = unsafe { sdl::SDL_GetAudioDeviceName(id) };
        if !name.is_null() {
            let text = unsafe { std::ffi::CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned();
            devices.push((id, text));
        }
    }
    unsafe { sdl::SDL_free(ids.cast()) };
    match_device_name(&devices, preferred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_lines_between_samples_across_calls() {
        let mut resampler = Resampler::default();
        let mut out = Vec::new();
        resampler.convert(&[300, -300, 600, -600], 32_000, &mut out);
        resampler.convert(&[900, -900], 32_000, &mut out);
        let left: Vec<i16> = out.iter().copied().step_by(2).collect();
        assert_eq!(left, [0, 200, 400, 600, 800]);
        assert!(
            out.as_chunks::<2>()
                .0
                .iter()
                .all(|frame| frame[0] == -frame[1])
        );
    }

    #[test]
    fn keeps_the_rate_over_many_frames() {
        let mut resampler = Resampler::default();
        let mut out = Vec::new();
        for _ in 0..1000 {
            resampler.convert(&[0; 96 * 2], 32_000, &mut out);
        }
        assert_eq!(out.len(), 144_000 * 2);
    }

    #[test]
    fn volume_scales_and_mutes_cleanly() {
        let mut samples = [1000, -1000, 200, -200];
        apply_volume(&mut samples, 100);
        assert_eq!(samples, [1000, -1000, 200, -200]);

        apply_volume(&mut samples, 50);
        assert_eq!(samples, [500, -500, 100, -100]);

        apply_volume(&mut samples, 0);
        assert_eq!(samples, [0, 0, 0, 0]);
    }

    #[test]
    fn matches_output_device_names_cleanly() {
        let devices = vec![
            (1, "Speakers (Realtek)".to_owned()),
            (2, "Headphones (USB Audio)".to_owned()),
            (3, "Headphones (USB Audio) Pro".to_owned()),
        ];
        assert_eq!(match_device_name(&devices, ""), None);
        assert_eq!(
            match_device_name(&devices, "headphones (usb audio)"),
            Some(2)
        );
        assert_eq!(match_device_name(&devices, "realtek"), Some(1));
        assert_eq!(match_device_name(&devices, "hdmi"), None);
    }
}
