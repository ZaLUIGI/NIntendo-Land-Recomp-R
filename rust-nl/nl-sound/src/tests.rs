use std::rc::Rc;

use nl_guest::testing::{Clock, Game, Ram};
use nl_guest::{Console, Fault, Memory, NlAccess};

use crate::calls::SoundCalls;
use crate::sound::{SAMPLES, Sound, VOICE_OBJECT_SIZE, VOICE_OBJECTS};
use crate::voice::{Reader, Voice};

const SOUND_DATA: u32 = nl_guest::testing::BASE;
const CALLBACK: u32 = SOUND_DATA + 0x100;

/// Everything the library writes itself, plus the title's memory.
struct Machine {
    ram: Ram,
    low: Vec<u8>,
    clock: Clock,
}

const LOW: u32 = 0x0100_0000;

impl Default for Machine {
    fn default() -> Self {
        Self {
            ram: Ram(vec![0; 0x1000]),
            low: vec![0; 0x2_0000],
            clock: Clock::default(),
        }
    }
}

impl Memory for Machine {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        if address >= SOUND_DATA {
            return self.ram.read(address, bytes);
        }
        let start = (address - LOW) as usize;
        bytes.copy_from_slice(&self.low[start..start + bytes.len()]);
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        if address >= SOUND_DATA {
            return self.ram.write(address, bytes);
        }
        let start = (address - LOW) as usize;
        self.low[start..start + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn check(&self, _: u32, _: u32, _: NlAccess) -> Result<(), Fault> {
        Ok(())
    }

    fn refuse(&mut self, _: &str, _: u32, _: NlAccess) -> Fault {
        Fault
    }
}

impl Console for Machine {
    fn core(&self) -> u32 {
        0
    }

    fn ticks(&self) -> u64 {
        0
    }

    fn arm_alarm(&mut self, _: u32, _: u64, _: u64, _: u32) {}

    fn disarm_alarm(&mut self, _: u32) -> bool {
        false
    }

    fn wake_waiters(&mut self, _: u32) {}

    fn queue_callback(&mut self, function: u32, argument: u32, on: bool) -> Result<(), Fault> {
        self.clock.queue_callback(function, argument, on)
    }
}

fn play(mut voice: Voice, data: &[u8]) -> Vec<i64> {
    let mut ram = Ram(vec![0; 0x100]);
    ram.write(SOUND_DATA, data).unwrap();
    (voice.acquired, voice.playing) = (true, true);
    (voice.data, voice.mix) = (SOUND_DATA, [0x8000, 0]);
    let mut mixed = [[0; 2]; SAMPLES];
    voice.play(&mut Reader::new(&ram), &mut mixed).unwrap();
    mixed.map(|sides| sides[0]).to_vec()
}

#[test]
fn adpcm_decodes_and_loops() {
    // Predictor 1 repeats the sample before it. The nibbles are 1, 2, -1, 0.
    let block = [0x12, 0x12, 0xF0];
    let mut voice = Voice {
        current_offset: 2,
        loop_offset: 4,
        end_offset: 5,
        header: 0x12,
        loop_header: 0x12,
        loop_previous: [100, 0],
        ..Voice::default()
    };
    voice.coefficients[2] = 0x800;
    assert_eq!(play(voice, &block)[..6], [4, 12, 8, 8, 0, 0]);
    voice.looping = true;
    assert_eq!(play(voice, &block)[..8], [4, 12, 8, 8, 96, 96, 96, 96]);
}

#[test]
fn half_speed_puts_a_sample_between_each_pair() {
    let voice = Voice {
        format: 0x19,
        end_offset: 3,
        ratio: 0x8000,
        ..Voice::default()
    };
    let expected = [2560, 0, -2560, 1280, 5120, 0, -5120, -5120, 0];
    assert_eq!(play(voice, &[10, 0xF6, 20, 0xEC])[..9], expected);
}

#[test]
fn volumes_ramp_and_stop_at_zero() {
    let voice = Voice {
        format: 0x0A,
        end_offset: 3,
        volume_delta: -0x6000,
        ..Voice::default()
    };
    let samples = [0x10, 0, 0x10, 0, 0x10, 0, 0x10, 0];
    assert_eq!(play(voice, &samples)[..4], [0x1000, 0x400, 0, 0]);
}

#[test]
fn a_frame_is_mixed_even_without_a_final_mix_callback() {
    let (mut sound, mut console) = (Sound::default(), Machine::default());
    console.ram.write(SOUND_DATA, &[0x7F, 0xFF]).unwrap();
    for voice in &mut sound.voices[..2] {
        *voice = Voice {
            acquired: true,
            playing: true,
            format: 0x0A,
            data: SOUND_DATA,
            mix: [0x8000, 0x4000],
            ..Voice::default()
        };
    }
    sound.start_frame(&mut console).unwrap();
    let frame = sound.take_frame().unwrap();
    assert_eq!(frame[..4], [i16::MAX, 32766, 0, 0]);
    assert!(sound.take_frame().is_none());
    assert!(!sound.voices[0].playing);
    assert!(console.clock.callbacks.is_empty());
}

#[test]
fn a_final_mix_callback_changes_the_frame_before_it_is_kept() {
    let (mut sound, mut console) = (Sound::default(), Machine::default());
    let data = sound
        .set_final_mix_callback(&mut console, 0, CALLBACK)
        .unwrap();
    sound.start_frame(&mut console).unwrap();
    assert_eq!(console.clock.callbacks, [(CALLBACK, data, false)]);
    assert!(sound.take_frame().is_none());

    sound.before_callback(&mut console, data).unwrap();
    let samples = data + 0x100;
    console.write(samples, &i32::MIN.to_be_bytes()).unwrap();
    console
        .write(samples + SAMPLES as u32 * 4, &5_i32.to_be_bytes())
        .unwrap();
    sound.after_callback(&mut console, data).unwrap();
    assert_eq!(sound.take_frame().unwrap()[..2], [i16::MIN, 5]);
    let mut left = [1; 4];
    console.read(samples, &mut left).unwrap();
    assert_eq!(left, [0; 4]);
}

#[test]
fn the_oldest_frames_go_when_nobody_takes_them() {
    let (mut sound, mut console) = (Sound::default(), Machine::default());
    for number in 0..70_i32 {
        let samples = 0x0101_D100;
        console.write(samples, &number.to_be_bytes()).unwrap();
        sound.after_callback(&mut console, 0x0101_D000).unwrap();
    }
    assert_eq!(sound.take_frame().unwrap()[0], 6);
}

#[test]
fn only_acquired_voices_are_accepted() {
    let mut game = Game::default();
    let mut calls = SoundCalls(Rc::default());
    for object in [
        0,
        VOICE_OBJECTS,
        VOICE_OBJECTS + 1,
        VOICE_OBJECTS + 96 * VOICE_OBJECT_SIZE,
    ] {
        let result = game.call(&mut calls, "AXSetVoiceType", &[object, 1]);
        assert_eq!(result, Err(Fault));
    }
    calls.0.borrow_mut().voices[1].acquired = true;
    let second = VOICE_OBJECTS + VOICE_OBJECT_SIZE;
    assert!(
        game.call(&mut calls, "AXSetVoiceType", &[second, 1])
            .is_ok()
    );
}

#[test]
fn a_frame_callback_must_be_code() {
    let mut game = Game::default();
    let mut calls = SoundCalls(Rc::default());
    let mut register = |callback| game.call(&mut calls, "AXRegisterAppFrameCallback", &[callback]);
    assert_eq!(register(0), Ok(-8_i32 as u32));
    assert_eq!(register(CALLBACK + 2), Ok(-8_i32 as u32));
    assert_eq!(register(4), Err(Fault));
    assert_eq!(register(CALLBACK), Ok(0));
    assert_eq!(game.clock.callbacks, [(CALLBACK, 0, true)]);
}

#[test]
fn video_frames_bring_fifty_sound_frames_in_nine() {
    let mut sound = Sound::default();
    let mut due = 0;
    for _ in 0..9 {
        sound.video_frame();
        while sound.take_due_frame() {
            due += 1;
        }
    }
    assert_eq!(due, 50);
}

#[test]
fn ax_user_protection_and_init_calls_behave_as_expected() {
    let mut game = Game::default();
    let mut calls = SoundCalls(Rc::default());
    assert_eq!(game.call(&mut calls, "AXUserIsProtected", &[]), Ok(0));
    assert_eq!(game.call(&mut calls, "AXUserBegin", &[]), Ok(0));
    assert_eq!(game.call(&mut calls, "AXUserBegin", &[]), Ok(1));
    assert_eq!(game.call(&mut calls, "AXUserIsProtected", &[]), Ok(1));
    assert_eq!(game.call(&mut calls, "AXUserEnd", &[]), Ok(2));
    assert_eq!(game.call(&mut calls, "AXUserEnd", &[]), Ok(1));
    assert_eq!(game.call(&mut calls, "AXUserIsProtected", &[]), Ok(0));

    assert_eq!(
        game.call(&mut calls, "AXSetDefaultMixerSelect", &[0]),
        Ok(0)
    );
    assert_eq!(
        game.call(&mut calls, "AXSetDeviceLinearUpsampler", &[0, 0, 0]),
        Ok(0)
    );
    let base = nl_guest::testing::BASE;
    game.set_word(base, 0xA5A5_A5A5);
    assert_eq!(
        game.call(&mut calls, "AXGetDeviceFinalMixCallback", &[0, base]),
        Ok(0)
    );
    assert_eq!(game.word(base), 0);
}
