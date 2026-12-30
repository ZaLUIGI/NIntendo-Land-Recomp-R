//! The calls of `snd_core`.

use std::cell::RefCell;
use std::rc::Rc;

use nl_guest::{Call, Fault, Guest, Library, Name, NlAccess};

use crate::sound::{Sound, VOICE_IS_PLAYING, VOICE_OBJECT_SIZE, VOICE_OBJECTS};
use crate::voice::{Reader, Voice};

const VOICE_VOLUME: u32 = 0x08;
const VOICE_MIXER: u32 = 0x0C;
const VOICE_PRIORITY: u32 = 0x1C;
const VOICE_CONTEXT: u32 = 0x24;
const VOICE_OFFSETS: u32 = 0x34;
const VOICE_LOOPING: u32 = 0x36;
const VOICE_LOOP_OFFSET: u32 = 0x38;
const VOICE_END_OFFSET: u32 = 0x3C;
const VOICE_DATA: u32 = 0x44;
const VOICE_CALLBACK: u32 = 0x48;
const OFFSETS_SIZE: usize = 0x14;

/// Places in the header of a sound in the console's ADPCM.
const ADPCM_CURRENT_OFFSET: u32 = 0x18;
const ADPCM_COEFFICIENTS: u32 = 0x1C;
const ADPCM_STATE: u32 = 0x3E;

const FAILED: u32 = -1_i32 as u32;
const INVALID_CALLBACK: u32 = -8_i32 as u32;

/// The size of one channel's buses. The main one comes first.
const CHANNEL_BUSES: u32 = 0x10;

pub struct SoundCalls(pub Rc<RefCell<Sound>>);

impl Library for SoundCalls {
    fn len(&self) -> usize {
        CALLS.len()
    }

    fn name(&self, index: usize) -> Name {
        Name {
            module: "snd_core",
            symbol: CALLS[index].symbol,
        }
    }

    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault> {
        (CALLS[index].run)(&mut self.0.borrow_mut(), guest)
    }
}

const fn call(
    symbol: &'static str,
    run: fn(&mut Sound, &mut Guest) -> Result<(), Fault>,
) -> Call<Sound> {
    Call { symbol, run }
}

static CALLS: &[Call<Sound>] = &[
    call("AXInit", free_all),
    call("AXInitProfile", free_all),
    call("AXQuit", free_all),
    call("AXAcquireVoiceEx", acquire),
    call("AXFreeVoice", free),
    call("AXSetVoiceOffsets", set_offsets),
    call("AXGetVoiceOffsets", offsets),
    call("AXGetVoiceCurrentOffsetEx", |sound, guest| {
        let offset = voice(sound, guest)?.current_offset;
        guest.answer(offset)
    }),
    call("AXGetVoiceLoopCount", |sound, guest| {
        let count = voice(sound, guest)?.loop_count;
        guest.answer(count)
    }),
    call("AXSetVoiceEndOffsetEx", |sound, guest| {
        let voice = voice(sound, guest)?;
        (voice.end_offset, voice.data) = (guest.gpr[4], guest.gpr[5]);
        guest.write_word(guest.gpr[3] + VOICE_END_OFFSET, voice.end_offset)?;
        guest.write_word(guest.gpr[3] + VOICE_DATA, voice.data)
    }),
    call("AXSetVoiceLoopOffsetEx", |sound, guest| {
        let voice = voice(sound, guest)?;
        (voice.loop_offset, voice.data) = (guest.gpr[4], guest.gpr[5]);
        guest.write_word(guest.gpr[3] + VOICE_LOOP_OFFSET, voice.loop_offset)?;
        guest.write_word(guest.gpr[3] + VOICE_DATA, voice.data)
    }),
    call("AXSetVoiceLoop", |sound, guest| {
        let voice = voice(sound, guest)?;
        voice.looping = guest.gpr[4] != 0;
        let looping = u16::from(voice.looping).to_be_bytes();
        guest.memory.write(guest.gpr[3] + VOICE_LOOPING, &looping)
    }),
    call("AXSetVoiceState", |sound, guest| {
        let voice = voice(sound, guest)?;
        voice.playing = guest.gpr[4] != 0;
        guest.write_word(guest.gpr[3] + VOICE_IS_PLAYING, voice.playing.into())
    }),
    call("AXSetVoiceType", |sound, guest| {
        voice(sound, guest)?.streaming = guest.gpr[4] != 0;
        Ok(())
    }),
    call("AXSetVoicePriority", |sound, guest| {
        voice(sound, guest)?;
        guest.write_word(guest.gpr[3] + VOICE_PRIORITY, guest.gpr[4])
    }),
    call("AXSetVoiceMixerSelect", |sound, guest| {
        voice(sound, guest)?;
        let mixer = guest.gpr[3] + VOICE_MIXER;
        let before = guest.read_word(mixer)?;
        guest.write_word(mixer, guest.gpr[4])?;
        guest.answer(before)
    }),
    call("AXSetVoiceDeviceMix", set_mix),
    call("AXSetVoiceVe", set_volume),
    call("AXSetVoiceSrc", |sound, guest| {
        voice(sound, guest)?.ratio = guest.read_word(guest.gpr[4])?;
        Ok(())
    }),
    call("AXSetVoiceSrcRatio", set_ratio),
    call("AXSetVoiceAdpcm", set_adpcm),
    call("AXSetVoiceAdpcmLoop", |sound, guest| {
        let voice = voice(sound, guest)?;
        let [header, previous @ ..] = half_words::<3>(guest, guest.gpr[4])?;
        voice.loop_header = header;
        voice.loop_previous = previous.map(|sample| sample as i16);
        Ok(())
    }),
    call("AXRegisterDeviceFinalMixCallback", set_final_mix_callback),
    call("AXGetDeviceFinalMixCallback", |sound, guest| {
        let callback = final_mix_callback(sound, guest)?;
        write_if_wanted(guest, callback)
    }),
    call("AXRegisterAppFrameCallback", set_frame_callback),
    call("AXDeregisterAppFrameCallback", |sound, guest| {
        if sound.frame_callback == guest.gpr[3] {
            sound.frame_callback = 0;
        }
        guest.answer(0)
    }),
    call("AXUserBegin", |sound, guest| {
        sound.protection += 1;
        guest.answer((sound.protection - 1) as u32)
    }),
    call("AXUserEnd", |sound, guest| {
        sound.protection -= 1;
        guest.answer((sound.protection + 1) as u32)
    }),
    call("AXUserIsProtected", |sound, guest| {
        guest.answer((sound.protection > 0).into())
    }),
    call("AXGetDeviceMode", |_, guest| write_if_wanted(guest, 0)),
    Call::answers_zero("AXSetDefaultMixerSelect"),
    Call::answers_zero("AXSetDeviceLinearUpsampler"),
    Call::answers_zero("AXSetDeviceUpsampleStage"),
    Call::answers_zero("AXSetDeviceCompressor"),
    Call::answers_zero("AXSetDRCVSMode"),
    Call::answers_zero("AXSetDRCVSLC"),
    Call::answers_zero("AXSetDRCVSDownmixBalance"),
    Call::answers_zero("AXSetDRCVSLimiter"),
    Call::answers_zero("AXSetDRCVSLimiterThreshold"),
    Call::answers_zero("AXSetDRCVSOutputGain"),
    Call::answers_zero("AXSetDRCVSSpeakerPosition"),
    Call::answers_zero("AXSetDRCVSSurroundDepth"),
    Call::answers_zero("AXSetDRCVSSurroundLevelGain"),
    Call::answers_zero("AXGetSwapProfile"),
    Call::answers_zero("AXRegisterAuxCallback"),
    Call::answers_zero("AXSetAuxReturnVolume"),
    Call::answers_zero("DRCVS_Process"),
    Call::answers_zero("DRCVS_SetOutputMode"),
    Call::answers_zero("AXRmtGetSamples"),
    Call::answers_zero("AXRmtGetSamplesLeft"),
    Call::ignored("AXPrepareEfxData"),
    Call::ignored("AXComputeLpfCoefs"),
    call("AXDecodeAdpcmData", decode_adpcm),
    Call::ignored("AXRmtAdvancePtr"),
    Call::ignored("AXSetVoiceBiquad"),
    Call::ignored("AXSetVoiceBiquadCoefs"),
    Call::ignored("AXSetVoiceLpf"),
    Call::ignored("AXSetVoiceLpfCoefs"),
    Call::ignored("AXSetVoiceRmtIIR"),
    Call::ignored("AXSetVoiceRmtIIRCoefs"),
    Call::ignored("AXSetVoiceRmtOn"),
    Call::ignored("AXSetVoiceSrcType"),
];

/// The voice whose object is in register 3.
fn voice<'a>(sound: &'a mut Sound, guest: &mut Guest) -> Result<&'a mut Voice, Fault> {
    let object = guest.gpr[3];
    let offset = object.wrapping_sub(VOICE_OBJECTS);
    let found = sound
        .voices
        .get_mut((offset / VOICE_OBJECT_SIZE) as usize)
        .filter(|voice| offset.is_multiple_of(VOICE_OBJECT_SIZE) && voice.acquired);
    match found {
        Some(voice) => Ok(voice),
        None => Err(guest
            .memory
            .refuse("invalid AX voice", object, NlAccess::Read)),
    }
}

fn half_words<const COUNT: usize>(guest: &Guest, address: u32) -> Result<[u16; COUNT], Fault> {
    let mut words = [[0; 2]; COUNT];
    guest.memory.read(address, words.as_flattened_mut())?;
    Ok(words.map(u16::from_be_bytes))
}

fn write_if_wanted(guest: &mut Guest, value: u32) -> Result<(), Fault> {
    if guest.gpr[4] != 0 {
        guest.write_word(guest.gpr[4], value)?;
    }
    guest.answer(0)
}

fn free_all(sound: &mut Sound, _: &mut Guest) -> Result<(), Fault> {
    sound.voices.fill(Voice::default());
    Ok(())
}

fn acquire(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let [priority, callback, context] = [guest.gpr[3], guest.gpr[4], guest.gpr[5]];
    let Some(index) = sound.voices.iter().position(|voice| !voice.acquired) else {
        return guest.answer(0);
    };
    sound.voices[index] = Voice {
        acquired: true,
        ..Voice::default()
    };
    let object = VOICE_OBJECTS + index as u32 * VOICE_OBJECT_SIZE;
    guest
        .memory
        .write(object, &[0; VOICE_OBJECT_SIZE as usize])?;
    guest.write_word(object, index as u32)?;
    guest.write_word(object + VOICE_PRIORITY, priority)?;
    guest.write_word(object + VOICE_CONTEXT, context)?;
    guest.write_word(object + VOICE_CALLBACK, callback)?;
    guest.answer(object)
}

fn free(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    *voice(sound, guest)? = Voice::default();
    guest.write_word(guest.gpr[3] + VOICE_IS_PLAYING, 0)
}

fn set_offsets(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let voice = voice(sound, guest)?;
    let mut offsets = [0; OFFSETS_SIZE];
    guest.memory.read(guest.gpr[4], &mut offsets)?;
    let words = offsets.as_chunks::<4>().0;
    voice.format = u16::from_be_bytes([offsets[0], offsets[1]]);
    voice.looping = offsets[2..4] != [0, 0];
    voice.loop_offset = u32::from_be_bytes(words[1]);
    voice.end_offset = u32::from_be_bytes(words[2]);
    voice.current_offset = u32::from_be_bytes(words[3]);
    voice.data = u32::from_be_bytes(words[4]);
    guest.memory.write(guest.gpr[3] + VOICE_OFFSETS, &offsets)
}

fn offsets(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let voice = voice(sound, guest)?;
    let words = [
        u32::from(voice.format) << 16 | u32::from(voice.looping),
        voice.loop_offset,
        voice.end_offset,
        voice.current_offset,
        voice.data,
    ];
    guest
        .memory
        .write(guest.gpr[4], &words.map(u32::to_be_bytes).concat())
}

fn set_mix(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let voice = voice(sound, guest)?;
    let [device, index, buses] = [guest.gpr[4], guest.gpr[5], guest.gpr[6]];
    if device == 0 && index == 0 && buses != 0 {
        for side in 0..voice.mix.len() {
            let main_bus = buses + side as u32 * CHANNEL_BUSES;
            let [volume, delta] = half_words(guest, main_bus)?;
            voice.mix[side] = volume;
            voice.mix_delta[side] = delta as i16;
        }
    }
    guest.answer(0)
}

fn set_volume(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let voice = voice(sound, guest)?;
    let [volume, delta] = half_words(guest, guest.gpr[4])?;
    voice.volume = volume;
    voice.volume_delta = delta as i16;
    guest.write_word(guest.gpr[3] + VOICE_VOLUME, volume.into())
}

fn set_ratio(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let ratio = f64::from_bits(guest.fpr[1][0]);
    if ratio < 0.0 {
        return guest.answer(FAILED);
    }
    voice(sound, guest)?.ratio = (ratio * 65536.0) as u32;
    guest.answer(0)
}

fn set_adpcm(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let voice = voice(sound, guest)?;
    let state = half_words::<20>(guest, guest.gpr[4])?;
    for (coefficient, value) in voice.coefficients.iter_mut().zip(state) {
        *coefficient = value as i16;
    }
    voice.header = state[17];
    voice.previous = [state[18] as i16, state[19] as i16];
    Ok(())
}

/// Decodes samples from the place that the title's header of the sound names.
fn decode_adpcm(_: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let [data, header, count, output] = [3, 4, 5, 6].map(|register| guest.gpr[register]);
    let coefficients = half_words::<16>(guest, header + ADPCM_COEFFICIENTS)?;
    let [first_header, last, one_before] = half_words::<3>(guest, header + ADPCM_STATE)?;
    let mut voice = Voice {
        playing: true,
        data,
        current_offset: guest.read_word(header + ADPCM_CURRENT_OFFSET)?,
        end_offset: u32::MAX,
        header: first_header,
        coefficients: coefficients.map(|value| value as i16),
        previous: [last as i16, one_before as i16],
        ..Voice::default()
    };
    for index in 0..count {
        let sample = voice.next_sample(&mut Reader::new(guest.memory))?;
        guest
            .memory
            .write(output.wrapping_add(index * 2), &sample.to_be_bytes())?;
    }
    Ok(())
}

/// The callback of the device in register 3.
fn final_mix_callback(sound: &Sound, guest: &mut Guest) -> Result<u32, Fault> {
    let device = guest.gpr[3];
    sound.final_mix_callback(device).ok_or_else(|| {
        guest
            .memory
            .refuse("invalid AX device", device, NlAccess::Read)
    })
}

fn set_final_mix_callback(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    final_mix_callback(sound, guest)?;
    let (device, callback) = (guest.gpr[3], guest.gpr[4]);
    if !callback.is_multiple_of(4) {
        let reason = "invalid AX callback";
        return Err(guest.memory.refuse(reason, callback, NlAccess::Execute));
    }
    if callback != 0 {
        guest.memory.check(callback, 4, NlAccess::Execute)?;
    }
    let data = sound.set_final_mix_callback(guest.memory, device, callback)?;
    guest.console.queue_callback(callback, data, true)?;
    guest.answer(0)
}

fn set_frame_callback(sound: &mut Sound, guest: &mut Guest) -> Result<(), Fault> {
    let callback = guest.gpr[3];
    if callback == 0 || !callback.is_multiple_of(4) {
        return guest.answer(INVALID_CALLBACK);
    }
    guest.memory.check(callback, 4, NlAccess::Execute)?;
    sound.frame_callback = callback;
    guest.console.queue_callback(callback, 0, true)?;
    guest.answer(0)
}
