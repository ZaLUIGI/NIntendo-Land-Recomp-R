//! Which registers and bindings were written, so that a copy of them can
//! follow without taking everything each time.

use std::ops::Range;

use crate::bindings::{SAMPLER_UNITS, TEXTURE_UNITS};
use crate::state::UNIFORM_REG_COUNT;

/// What was written for one shader stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageWritten {
    /// Covers every register that was written, and maybe some between them.
    pub registers: Range<usize>,
    /// A bit for each unit.
    pub textures: u32,
    pub samplers: u32,
}

impl StageWritten {
    pub const NOTHING: Self = Self {
        registers: 0..0,
        textures: 0,
        samplers: 0,
    };
    pub const EVERYTHING: Self = Self {
        registers: 0..UNIFORM_REG_COUNT,
        textures: u32::MAX >> (32 - TEXTURE_UNITS),
        samplers: u32::MAX >> (32 - SAMPLER_UNITS),
    };

    pub(crate) fn add_registers(&mut self, first: u32, count: u32) {
        if count == 0 {
            return;
        }
        let added = first as usize..(first + count) as usize;
        self.registers = if self.registers.is_empty() {
            added
        } else {
            self.registers.start.min(added.start)..self.registers.end.max(added.end)
        };
    }
}

pub struct Written {
    pub vertex: StageWritten,
    pub pixel: StageWritten,
}

impl Default for Written {
    /// A new copy has nothing yet.
    fn default() -> Self {
        Self {
            vertex: StageWritten::EVERYTHING,
            pixel: StageWritten::EVERYTHING,
        }
    }
}

impl Written {
    pub(crate) fn stage(&mut self, pixel: bool) -> &mut StageWritten {
        if pixel {
            &mut self.pixel
        } else {
            &mut self.vertex
        }
    }

    /// What was written since the last time this was asked.
    pub fn take(&mut self) -> Self {
        let nothing = Self {
            vertex: StageWritten::NOTHING,
            pixel: StageWritten::NOTHING,
        };
        std::mem::replace(self, nothing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_written_apart_are_covered_by_one_range() {
        let mut written = StageWritten::NOTHING;
        written.add_registers(40, 4);
        written.add_registers(8, 4);
        written.add_registers(100, 0);
        assert_eq!(written.registers, 8..44);
    }

    #[test]
    fn a_new_copy_takes_everything_once() {
        let mut written = Written::default();
        assert_eq!(written.take().pixel, StageWritten::EVERYTHING);
        assert_eq!(written.take().pixel, StageWritten::NOTHING);
    }
}
