//! The GamePad microphone, which hears silence.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

use crate::TICKS_PER_SECOND;

const HANDLE: u32 = 0;
const SAMPLE_RATE: u32 = 32000;
const SAMPLE_SIZE: u32 = 2;

const SUCCESS: i32 = 0;
const BAD_PARAMETER: i32 = -2;
const ALREADY_OPEN: i32 = -5;
const NOT_OPEN: i32 = -6;
const NOT_INITIALIZED: i32 = -7;
const NOT_CONNECTED: i32 = -8;

const FLAG_PCM16: u32 = 1;
const FLAG_OPEN: u32 = 2;
const FLAG_CONNECTED: u32 = 4;

const STATE_GAIN: usize = 1;
const STATE_MUTE: usize = 5;
const STATE_ECHO_CANCELLATION: usize = 7;
const STATE_AUTO_SELECTION: usize = 8;
/// The sample rate, the gain with its least, most and step, mute, one unused
/// state, echo cancellation and automatic selection.
const FIRST_STATES: [u32; 9] = [SAMPLE_RATE, 0, 0, 0x200, 1, 0, 0, 1, 1];

struct Recording {
    start: u64,
    samples: u64,
}

struct Ring {
    capacity: u32,
    samples: u32,
    read: u32,
    write: u32,
    recording: Option<Recording>,
    states: [u32; 9],
}

#[derive(Default)]
pub struct Microphone(Option<Ring>);

pub fn library() -> Module<Microphone> {
    Module::new("mic", CALLS)
}

static CALLS: &[Call<Microphone>] = &[
    Call {
        symbol: "MICInit",
        run: init,
    },
    Call {
        symbol: "MICUninit",
        run: uninit,
    },
    Call {
        symbol: "MICOpen",
        run: |microphone, guest| microphone.run(guest, Ring::open),
    },
    Call {
        symbol: "MICClose",
        run: |microphone, guest| microphone.run(guest, Ring::close),
    },
    Call {
        symbol: "MICGetStatus",
        run: |microphone, guest| microphone.run(guest, Ring::status),
    },
    Call {
        symbol: "MICGetState",
        run: |microphone, guest| microphone.run(guest, Ring::state),
    },
    Call {
        symbol: "MICSetState",
        run: |microphone, guest| microphone.run(guest, Ring::set_state),
    },
    Call {
        symbol: "MICSetDataConsumed",
        run: |microphone, guest| microphone.run(guest, Ring::consume),
    },
];

fn init(microphone: &mut Microphone, guest: &mut Guest) -> Result<(), Fault> {
    let error = guest.gpr[6];
    let result = microphone.init(guest)?;
    if error != 0 {
        guest.write_word(error, result as u32)?;
    }
    guest.answer(if result == SUCCESS { HANDLE } else { u32::MAX })
}

fn uninit(microphone: &mut Microphone, guest: &mut Guest) -> Result<(), Fault> {
    let result = match (guest.gpr[3], &microphone.0) {
        (HANDLE, Some(_)) => SUCCESS,
        (HANDLE, None) => NOT_INITIALIZED,
        _ => BAD_PARAMETER,
    };
    if result == SUCCESS {
        microphone.0 = None;
    }
    guest.answer(result as u32)
}

impl Microphone {
    fn init(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        let (device, ring) = (guest.gpr[3], guest.gpr[5]);
        if device != 0 {
            return Ok(NOT_CONNECTED);
        }
        if self.0.is_some() {
            return Ok(ALREADY_OPEN);
        }
        if ring == 0 {
            return Ok(BAD_PARAMETER);
        }
        let capacity = guest.read_word(ring)?;
        let samples = guest.read_word(ring.wrapping_add(4))?;
        if !(2..=u32::MAX / SAMPLE_SIZE).contains(&capacity) || samples == 0 {
            return Ok(BAD_PARAMETER);
        }
        guest
            .memory
            .check(samples, capacity * SAMPLE_SIZE, NlAccess::Write)?;
        self.0 = Some(Ring {
            capacity,
            samples,
            read: 0,
            write: 0,
            recording: None,
            states: FIRST_STATES,
        });
        Ok(SUCCESS)
    }

    fn run(
        &mut self,
        guest: &mut Guest,
        run: fn(&mut Ring, &mut Guest) -> Result<i32, Fault>,
    ) -> Result<(), Fault> {
        let result = match &mut self.0 {
            _ if guest.gpr[3] != HANDLE => BAD_PARAMETER,
            None => NOT_INITIALIZED,
            Some(ring) => {
                ring.capture(guest)?;
                run(ring, guest)?
            }
        };
        guest.answer(result as u32)
    }
}

impl Ring {
    fn unread(&self) -> u32 {
        let read_from_write = u64::from(self.capacity) + u64::from(self.write);
        ((read_from_write - u64::from(self.read)) % u64::from(self.capacity)) as u32
    }

    /// Adds the samples of the time since the last call.
    fn capture(&mut self, guest: &mut Guest) -> Result<(), Fault> {
        let Some(recording) = &mut self.recording else {
            return Ok(());
        };
        let elapsed = guest.console.ticks() - recording.start;
        let rate = u64::from(SAMPLE_RATE);
        let total = elapsed / TICKS_PER_SECOND * rate
            + elapsed % TICKS_PER_SECOND * rate / TICKS_PER_SECOND;
        let fresh = total - recording.samples;
        recording.samples = total;

        let capacity = u64::from(self.capacity);
        let silent = fresh.min(capacity);
        let first = (u64::from(self.write) + fresh - silent) % capacity;
        let to_end = silent.min(capacity - first);
        self.silence(guest, first, to_end)?;
        self.silence(guest, 0, silent - to_end)?;

        let overrun = u64::from(self.unread()) + fresh >= capacity;
        self.write = ((u64::from(self.write) + fresh) % capacity) as u32;
        if overrun {
            self.read = (self.write + 1) % self.capacity;
        }
        Ok(())
    }

    fn silence(&self, guest: &mut Guest, first: u64, count: u64) -> Result<(), Fault> {
        if count == 0 {
            return Ok(());
        }
        let bytes = vec![0; count as usize * SAMPLE_SIZE as usize];
        guest
            .memory
            .write(self.samples + first as u32 * SAMPLE_SIZE, &bytes)
    }

    fn open(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        if self.recording.is_some() {
            return Ok(ALREADY_OPEN);
        }
        self.recording = Some(Recording {
            start: guest.console.ticks(),
            samples: 0,
        });
        Ok(SUCCESS)
    }

    fn close(&mut self, _: &mut Guest) -> Result<i32, Fault> {
        Ok(if self.recording.take().is_some() {
            SUCCESS
        } else {
            NOT_OPEN
        })
    }

    fn status(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        let output = guest.gpr[4];
        if output == 0 {
            return Ok(BAD_PARAMETER);
        }
        let open = if self.recording.is_some() {
            FLAG_OPEN
        } else {
            0
        };
        guest.write_word(output, FLAG_PCM16 | FLAG_CONNECTED | open)?;
        guest.write_word(output.wrapping_add(4), self.unread())?;
        guest.write_word(output.wrapping_add(8), self.read)?;
        Ok(SUCCESS)
    }

    fn state(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        match self.states.get(guest.gpr[4] as usize) {
            Some(&state) if guest.gpr[5] != 0 => {
                guest.write_word(guest.gpr[5], state)?;
                Ok(SUCCESS)
            }
            _ => Ok(BAD_PARAMETER),
        }
    }

    fn set_state(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        let state = guest.gpr[4] as usize;
        let writable = [
            STATE_GAIN,
            STATE_MUTE,
            STATE_ECHO_CANCELLATION,
            STATE_AUTO_SELECTION,
        ];
        if !writable.contains(&state) {
            return Ok(BAD_PARAMETER);
        }
        self.states[state] = guest.gpr[5];
        Ok(SUCCESS)
    }

    fn consume(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        if self.recording.is_none() {
            return Ok(NOT_OPEN);
        }
        let count = guest.gpr[4];
        if count > self.unread() {
            self.read = self.write;
            return Ok(BAD_PARAMETER);
        }
        self.read = ((u64::from(self.read) + u64::from(count)) % u64::from(self.capacity)) as u32;
        Ok(SUCCESS)
    }
}
