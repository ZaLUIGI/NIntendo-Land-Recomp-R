use crate::NlAccess;

const STRING_START_CAPACITY: usize = 64;

/// The game did something it may not. The runtime knows what, and stops it.
#[derive(Debug, PartialEq, Eq)]
pub struct Fault;

/// The game's memory.
pub trait Memory {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault>;
    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault>;
    /// Fails unless the game may use the whole range that way.
    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault>;
    /// Stops the game for a reason other than a bad range.
    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault;
}

/// The clock, the alarms and the cores.
pub trait Console {
    /// The core the calling thread runs on.
    fn core(&self) -> u32;
    fn ticks(&self) -> u64;
    /// Calls `handler` at `tick` with the address of the alarm, and then every
    /// `period` ticks unless that is zero.
    fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32);
    /// Returns whether the alarm was armed.
    fn disarm_alarm(&mut self, alarm: u32) -> bool;
    /// Wakes the threads that wait on the object at this address.
    fn wake_waiters(&mut self, object: u32);
    /// Has the title run `function` with `argument` soon, unless `function` is
    /// zero. `on_caller` asks for the calling thread instead of any.
    fn queue_callback(
        &mut self,
        function: u32,
        argument: u32,
        on_caller: bool,
    ) -> Result<(), Fault>;
}

/// The thread that made a call.
pub struct Guest<'a> {
    pub gpr: &'a mut [u32; 32],
    pub fpr: &'a mut [[u64; 2]; 32],
    /// Where the call returns to.
    pub lr: u32,
    pub memory: &'a mut dyn Memory,
    pub console: &'a mut dyn Console,
}

impl Guest<'_> {
    /// Ends a call that returns `value`.
    pub fn answer(&mut self, value: u32) -> Result<(), Fault> {
        self.gpr[3] = value;
        Ok(())
    }

    pub fn answer_float(&mut self, value: f64) -> Result<(), Fault> {
        self.fpr[1][0] = value.to_bits();
        Ok(())
    }

    pub fn read_word(&self, address: u32) -> Result<u32, Fault> {
        let mut bytes = [0; 4];
        self.memory.read(address, &mut bytes)?;
        Ok(u32::from_be_bytes(bytes))
    }

    pub fn write_word(&mut self, address: u32, value: u32) -> Result<(), Fault> {
        self.memory.write(address, &value.to_be_bytes())
    }

    /// The text at `address`, or nothing if it is null, not UTF-8 or has no
    /// end within `limit` bytes.
    pub fn string(&self, address: u32, limit: u32) -> Result<Option<String>, Fault> {
        if address == 0 {
            return Ok(None);
        }
        let mut text = Vec::with_capacity(STRING_START_CAPACITY);
        for offset in 0..limit {
            let mut byte = [0];
            self.memory.read(address.wrapping_add(offset), &mut byte)?;
            if byte[0] == 0 {
                return Ok(String::from_utf8(text).ok());
            }
            text.push(byte[0]);
        }
        Ok(None)
    }
}
