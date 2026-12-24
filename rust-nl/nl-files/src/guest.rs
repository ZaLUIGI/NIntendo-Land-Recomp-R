use crate::error::Failure;

const STRING_START_CAPACITY: usize = 64;

pub trait Memory {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Failure>;
    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Failure>;
}

/// The registers and memory of the thread that made a call.
pub struct Guest<'a> {
    pub gpr: [u32; 32],
    pub memory: &'a mut dyn Memory,
}

impl Guest<'_> {
    pub fn read_word(&self, address: u32) -> Result<u32, Failure> {
        let mut bytes = [0; 4];
        self.memory.read(address, &mut bytes)?;
        Ok(u32::from_be_bytes(bytes))
    }

    pub fn write_word(&mut self, address: u32, value: u32) -> Result<(), Failure> {
        self.memory.write(address, &value.to_be_bytes())
    }

    /// The text at `address`, or nothing if it is null, not UTF-8 or has no
    /// end within `limit` bytes.
    pub fn string(&self, address: u32, limit: u32) -> Result<Option<String>, Failure> {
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
