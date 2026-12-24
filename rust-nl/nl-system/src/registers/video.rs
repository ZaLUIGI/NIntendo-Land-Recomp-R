//! The old video interface: plain storage, reached directly or through a
//! window that shows one register at a time.

const REGISTERS: usize = 64;
const WINDOW_DATA: u32 = 0;
const WINDOW_INDEX: u32 = 2;
const WINDOW_CONTROL: u32 = 3;
const WINDOW_OPEN: u32 = 1;

pub struct Video {
    registers: [u16; REGISTERS],
    index: u32,
    control: u32,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            registers: [0; REGISTERS],
            index: 0,
            control: 0,
        }
    }
}

impl Video {
    pub fn direct(&mut self, offset: u32) -> Result<&mut u16, String> {
        self.registers
            .get_mut(offset as usize / 2)
            .filter(|_| offset.is_multiple_of(2))
            .ok_or_else(|| format!("video interface register offset {offset}"))
    }

    pub fn read(&mut self, register: u32) -> Result<u32, String> {
        match register {
            WINDOW_DATA => self.shown().map(|value| u32::from(*value)),
            WINDOW_INDEX => Ok(self.index),
            WINDOW_CONTROL => Ok(self.control),
            _ => Err(unknown(register)),
        }
    }

    pub fn write(&mut self, register: u32, value: u32) -> Result<(), String> {
        match register {
            WINDOW_DATA => *self.shown()? = value as u16,
            WINDOW_INDEX => self.index = value,
            WINDOW_CONTROL => self.control = value,
            _ => return Err(unknown(register)),
        }
        Ok(())
    }

    fn shown(&mut self) -> Result<&mut u16, String> {
        if self.control & WINDOW_OPEN == 0 {
            return Err("video interface data window closed".into());
        }
        let index = self.index;
        self.registers
            .get_mut(index as usize)
            .ok_or_else(|| format!("video interface register index {index}"))
    }
}

fn unknown(register: u32) -> String {
    format!("video interface window register {register}")
}
