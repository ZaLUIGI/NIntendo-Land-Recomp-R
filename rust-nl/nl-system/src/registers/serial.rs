//! The serial bus with nothing plugged in, so no polled channel responds.

const TICKS_PER_POLL: u64 = 248_625_000 / 60;
const CHANNELS: u32 = 4;
/// An output buffer and two input buffers.
const CHANNEL_REGISTERS: u32 = 3;
const POLL: u32 = 12;
const COMMUNICATION: u32 = 13;
const STATUS: u32 = 14;

const OUTPUT_BITS: u32 = 0x00FF_FFFF;
const TRANSFER_START: u32 = 1;
const TRANSFER_COMPLETE: u32 = 1 << 31;

#[derive(Default)]
pub struct Serial {
    output: [u32; CHANNELS as usize],
    poll: u32,
    communication: u32,
    /// The "no response" bits of the status register.
    status: u32,
    last_poll: u64,
}

impl Serial {
    pub fn read(&mut self, register: u32, ticks: u64) -> Result<u32, String> {
        self.update(ticks);
        match register {
            POLL => Ok(self.poll),
            COMMUNICATION => Ok(self.communication),
            STATUS => Ok(self.status),
            _ => Ok(self.output(register)?.map_or(0, |output| *output)),
        }
    }

    pub fn write(&mut self, register: u32, value: u32, ticks: u64) -> Result<(), String> {
        match register {
            POLL => {
                self.update(ticks);
                self.status |= silent_channels(value & !self.poll);
                self.poll = value;
            }
            COMMUNICATION if value & TRANSFER_START != 0 => {
                return Err("unmodelled serial interface transfer".into());
            }
            COMMUNICATION => self.communication = value & !TRANSFER_COMPLETE,
            STATUS => self.status &= !value,
            _ => {
                if let Some(output) = self.output(register)? {
                    *output = value & OUTPUT_BITS;
                }
            }
        }
        Ok(())
    }

    /// The output buffer at `register`, or `None` for an input buffer.
    fn output(&mut self, register: u32) -> Result<Option<&mut u32>, String> {
        let channel = self
            .output
            .get_mut((register / CHANNEL_REGISTERS) as usize)
            .ok_or_else(|| format!("unmodelled serial interface register {register}"))?;
        Ok(register
            .is_multiple_of(CHANNEL_REGISTERS)
            .then_some(channel))
    }

    fn update(&mut self, ticks: u64) {
        let poll = ticks / TICKS_PER_POLL;
        if poll != self.last_poll {
            self.last_poll = poll;
            self.status |= silent_channels(self.poll);
        }
    }
}

/// The status bits of the channels that `poll` has turned on.
fn silent_channels(poll: u32) -> u32 {
    (0..CHANNELS)
        .filter(|channel| poll >> (7 - channel) & 1 != 0)
        .map(|channel| 1 << (27 - 8 * channel))
        .sum()
}
