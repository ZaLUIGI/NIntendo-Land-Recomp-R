use std::rc::Rc;

use nl_guest::testing::{Clock, Game, Ram};
use nl_guest::{Console, Fault, Guest, Library, Memory, NlAccess};

use crate::calls::SoundCalls;
use crate::sound::{SAMPLES, Sound, VOICE_OBJECT_SIZE, VOICE_OBJECTS, VOICE_SAMPLES};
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
    let mut mixed = [[0; 2]; VOICE_SAMPLES];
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
    assert_eq!(frame[..4], [0, 0, i16::MAX, 21844]);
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

/// Where the title keeps the structures and samples of the calls below.
const SAMPLE_DATA: u32 = SOUND_DATA;
const OFFSETS: u32 = SOUND_DATA + 0x100;
const DEVICE_MIX: u32 = SOUND_DATA + 0x120;
const ENVELOPE: u32 = SOUND_DATA + 0x190;
const SOURCE: u32 = SOUND_DATA + 0x1A0;
const ADPCM: u32 = SOUND_DATA + 0x200;
const LOOP_CONTEXT: u32 = SOUND_DATA + 0x240;
const PCM16: u16 = 0x0A;
const PCM8: u16 = 0x19;
const ADPCM_FORMAT: u16 = 0;

fn call(calls: &mut SoundCalls, game: &mut Voices, symbol: &str, arguments: &[u32]) -> u32 {
    let index = (0..calls.len())
        .find(|&index| calls.name(index).symbol == symbol)
        .unwrap();
    let (mut gpr, mut fpr) = ([0; 32], [[0; 2]; 32]);
    gpr[3..3 + arguments.len()].copy_from_slice(arguments);
    let mut guest = Guest {
        gpr: &mut gpr,
        fpr: &mut fpr,
        lr: 0,
        memory: &mut game.machine,
        console: &mut game.clock,
    };
    calls.call(index, &mut guest).unwrap();
    gpr[3]
}

#[derive(Default)]
struct Voices {
    machine: Machine,
    clock: Clock,
}

impl Voices {
    fn word(&mut self, address: u32, value: u32) {
        self.machine.write(address, &value.to_be_bytes()).unwrap();
    }

    fn half(&mut self, address: u32, value: u16) {
        self.machine.write(address, &value.to_be_bytes()).unwrap();
    }
}

/// How one voice of one frame is set up.
struct Playing {
    format: u16,
    looping: bool,
    loop_at: u32,
    end: u32,
    current: u32,
}

/// Sets a voice up through the calls and mixes one frame of it, both sides
/// taking it at full volume.
fn play_frame(
    game: &mut Voices,
    playing: Playing,
    ratio: u32,
    data: &[u8],
) -> [i16; VOICE_SAMPLES * 2] {
    let mut calls = SoundCalls(Rc::default());
    game.machine.write(SAMPLE_DATA, data).unwrap();
    game.half(OFFSETS, playing.format);
    game.half(OFFSETS + 2, playing.looping.into());
    game.word(OFFSETS + 4, playing.loop_at);
    game.word(OFFSETS + 8, playing.end);
    game.word(OFFSETS + 0x0C, playing.current);
    game.word(OFFSETS + 0x10, SAMPLE_DATA);
    game.half(DEVICE_MIX, 0x8000);
    game.half(DEVICE_MIX + 0x10, 0x8000);
    game.half(ENVELOPE, 0x8000);
    game.word(SOURCE, ratio);
    // Predictor 1 repeats the sample before it; the loop starts from 100.
    game.half(ADPCM + 4, 0x800);
    game.half(ADPCM + 0x22, 0x12);
    game.half(LOOP_CONTEXT, 0x12);
    game.half(LOOP_CONTEXT + 2, 100);
    let voice = call(&mut calls, game, "AXAcquireVoiceEx", &[31, 0, 0]);
    assert_ne!(voice, 0);
    call(&mut calls, game, "AXSetVoiceOffsets", &[voice, OFFSETS]);
    call(
        &mut calls,
        game,
        "AXSetVoiceDeviceMix",
        &[voice, 0, 0, DEVICE_MIX],
    );
    call(&mut calls, game, "AXSetVoiceVe", &[voice, ENVELOPE]);
    if ratio != 0 {
        call(&mut calls, game, "AXSetVoiceSrc", &[voice, SOURCE]);
    }
    if playing.format == ADPCM_FORMAT {
        call(&mut calls, game, "AXSetVoiceAdpcm", &[voice, ADPCM]);
        call(
            &mut calls,
            game,
            "AXSetVoiceAdpcmLoop",
            &[voice, LOOP_CONTEXT],
        );
    }
    call(&mut calls, game, "AXSetVoiceState", &[voice, 1]);
    let mut sound = calls.0.borrow_mut();
    let mixed = sound.mix(&mut game.machine).unwrap();
    std::array::from_fn(|index| mixed[index / 2][index % 2] as i16)
}

fn left(frame: [i16; VOICE_SAMPLES * 2]) -> [i16; 9] {
    std::array::from_fn(|index| frame[index * 2])
}

#[test]
fn a_voice_set_up_by_the_calls_reaches_both_sides() {
    let samples: Vec<u8> = [1000_i16, -1000, 2000, -2000]
        .iter()
        .flat_map(|sample| sample.to_be_bytes())
        .collect();
    let playing = Playing {
        format: PCM16,
        looping: false,
        loop_at: 0,
        end: 3,
        current: 0,
    };
    let frame = play_frame(&mut Voices::default(), playing, 0, &samples);
    assert_eq!(frame[..4], [1000, 1000, -1000, -1000]);
}

#[test]
fn an_adpcm_voice_takes_its_loop_context_from_the_title() {
    for (looping, expected) in [
        (false, [4, 12, 8, 8, 0, 0, 0, 0, 0]),
        (true, [4, 12, 8, 8, 96, 96, 96, 96, 96]),
    ] {
        let playing = Playing {
            format: ADPCM_FORMAT,
            looping,
            loop_at: 4,
            end: 5,
            current: 2,
        };
        let frame = play_frame(
            &mut Voices::default(),
            playing,
            0x1_0000,
            &[0x12, 0x12, 0xF0],
        );
        assert_eq!(left(frame)[..8], expected[..8], "{looping}");
    }
}

#[test]
fn a_resampled_voice_draws_its_line_into_the_loop() {
    for (looping, expected) in [
        (false, [2560, 0, -2560, 1280, 5120, 0, -5120, -5120, 0]),
        (true, [2560, 0, -2560, 1280, 5120, 0, -5120, -3840, -2560]),
    ] {
        let playing = Playing {
            format: PCM8,
            looping,
            loop_at: u32::from(looping),
            end: 3,
            current: 0,
        };
        let frame = play_frame(
            &mut Voices::default(),
            playing,
            0x8000,
            &[10, 0xF6, 20, 0xEC],
        );
        assert_eq!(left(frame), expected, "{looping}");
    }
}

#[test]
fn starting_the_sound_library_answers_nothing() {
    let mut calls = SoundCalls(Rc::default());
    let answer = call(&mut calls, &mut Voices::default(), "AXInit", &[0x1234_5678]);
    assert_eq!(answer, 0x1234_5678);
}

#[test]
fn a_final_mix_callback_is_given_the_shape_of_the_frame() {
    let (mut sound, mut console) = (Sound::default(), Machine::default());
    let data = sound
        .set_final_mix_callback(&mut console, 0, CALLBACK)
        .unwrap();
    sound.start_frame(&mut console).unwrap();
    sound.before_callback(&mut console, data).unwrap();
    let mut shape = [0; 12];
    console.read(data, &mut shape).unwrap();
    let halves: Vec<u16> = shape[4..]
        .chunks(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    assert_eq!(data, 0x0101_D000);
    assert_eq!(shape[..4], 0x0101_D010_u32.to_be_bytes());
    assert_eq!(halves, [6, 144, 1, 6]);
    let mut first_channel = [0; 4];
    console.read(0x0101_D010, &mut first_channel).unwrap();
    assert_eq!(u32::from_be_bytes(first_channel), 0x0101_D100);
}

#[test]
fn a_registered_final_mix_callback_is_called_for_each_frame() {
    let mut calls = SoundCalls(Rc::default());
    let mut game = Voices::default();
    let arguments = [0, CALLBACK];
    let answer = call(
        &mut calls,
        &mut game,
        "AXRegisterDeviceFinalMixCallback",
        &arguments,
    );
    assert_eq!(answer, 0);
    let mut sound = calls.0.borrow_mut();
    for _ in 0..2 {
        sound.start_frame(&mut game.machine).unwrap();
    }
    let callbacks = &game.machine.clock.callbacks;
    assert_eq!(callbacks.len(), 2);
    assert_eq!(callbacks[0], (CALLBACK, 0x0101_D000, false));
}

#[test]
fn adpcm_nibbles_are_scaled_by_the_header() {
    let voice = Voice {
        current_offset: 2,
        end_offset: 3,
        header: 0x01,
        ..Voice::default()
    };
    assert_eq!(play(voice, &[0x01, 0x12])[..2], [2, 4]);
}

#[test]
fn voices_reach_the_rate_of_the_device_without_a_seam() {
    let (mut sound, mut console) = (Sound::default(), Machine::default());
    let samples: Vec<u8> = (1..=2 * VOICE_SAMPLES as i16)
        .flat_map(|sample| (sample * 3).to_be_bytes())
        .collect();
    console.write(SOUND_DATA, &samples).unwrap();
    sound.voices[0] = Voice {
        acquired: true,
        playing: true,
        format: PCM16,
        data: SOUND_DATA,
        end_offset: 2 * VOICE_SAMPLES as u32,
        mix: [0x8000, 0],
        ..Voice::default()
    };
    let mut left = Vec::new();
    for _ in 0..2 {
        sound.start_frame(&mut console).unwrap();
        let frame = sound.take_frame().unwrap();
        left.extend(frame.iter().step_by(2).copied());
    }
    let line: Vec<i16> = (0..2 * SAMPLES as i16).map(|index| index * 2).collect();
    assert_eq!(left, line);
}

#[test]
fn the_title_can_have_adpcm_decoded() {
    let (mut calls, mut game) = (SoundCalls(Rc::default()), Voices::default());
    let (data, header, output) = (SOUND_DATA, SOUND_DATA + 0x100, SOUND_DATA + 0x200);
    // Predictor 1 repeats the sample before it. The nibbles are 1, 2, -1, 0.
    game.machine.write(data, &[0x12, 0x12, 0xF0]).unwrap();
    game.word(header + 0x18, 2);
    game.half(header + 0x1C + 4, 0x800);
    game.half(header + 0x3E, 0x12);
    game.half(header + 0x40, 100);
    call(
        &mut calls,
        &mut game,
        "AXDecodeAdpcmData",
        &[data, header, 4, output],
    );
    let mut decoded = [0; 10];
    game.machine.read(output, &mut decoded).unwrap();
    let samples = decoded
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| i16::from_be_bytes(*bytes));
    assert_eq!(samples.collect::<Vec<_>>(), [104, 112, 108, 108, 0]);
}
