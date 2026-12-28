//! The game's memory as recompiled code reads and writes it.

use std::ptr::NonNull;

use crate::{Cpu, host};

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Execute,
}

/// The first field of the runtime's `GuestMemory`, which goes on after it.
#[repr(C)]
pub struct Memory {
    /// The host address of guest address 0 when the whole 32-bit space is one
    /// reserved range, or null.
    flat: *mut u8,
}

/// How the functions of this crate reach the memory. The program counter goes
/// into the report of a refused access.
pub trait Ram {
    fn read8(&self, address: u32, pc: u32) -> u8;
    fn read16(&self, address: u32, pc: u32) -> u16;
    fn read32(&self, address: u32, pc: u32) -> u32;
    fn read64(&self, address: u32, pc: u32) -> u64;
    fn write8(&mut self, address: u32, value: u8, pc: u32);
    fn write16(&mut self, address: u32, value: u16, pc: u32);
    fn write32(&mut self, address: u32, value: u32, pc: u32);
    fn write64(&mut self, address: u32, value: u64, pc: u32);

    /// Unwinds unless the whole range may be accessed.
    fn check(&self, address: u32, size: u32, pc: u32, access: Access);
}

/// Memory that is one reserved range of the host. A page that is not committed
/// ends the program with a report, so nothing here has to check.
pub struct FlatMemory {
    base: NonNull<u8>,
}

macro_rules! access {
    ($read:ident, $write:ident, $value:ty) => {
        #[inline]
        fn $read(&self, address: u32, _: u32) -> $value {
            // SAFETY: the range covers every guest address.
            let raw = unsafe {
                self.base
                    .add(address as usize)
                    .cast::<$value>()
                    .read_unaligned()
            };
            raw.swap_bytes()
        }

        #[inline]
        fn $write(&mut self, address: u32, value: $value, _: u32) {
            // SAFETY: as for reading.
            unsafe {
                self.base
                    .add(address as usize)
                    .cast::<$value>()
                    .write_unaligned(value.swap_bytes());
            }
        }
    };
}

impl Ram for FlatMemory {
    access!(read8, write8, u8);
    access!(read16, write16, u16);
    access!(read32, write32, u32);
    access!(read64, write64, u64);

    #[inline]
    fn check(&self, _: u32, _: u32, _: u32, _: Access) {}
}

macro_rules! either_access {
    ($read:ident, $write:ident, $value:ty, $host_read:ident, $host_write:ident) => {
        #[inline]
        fn $read(&self, address: u32, pc: u32) -> $value {
            match self.as_flat() {
                Some(flat) => flat.$read(address, pc),
                None => host::$host_read(self, address, pc),
            }
        }

        #[inline]
        fn $write(&mut self, address: u32, value: $value, pc: u32) {
            match self.as_flat() {
                Some(mut flat) => flat.$write(address, value, pc),
                None => host::$host_write(self, address, value, pc),
            }
        }
    };
}

impl Ram for Memory {
    either_access!(read8, write8, u8, nl_ppc_read8, nl_ppc_write8);
    either_access!(read16, write16, u16, nl_ppc_read16, nl_ppc_write16);
    either_access!(read32, write32, u32, nl_ppc_read32, nl_ppc_write32);
    either_access!(read64, write64, u64, nl_ppc_read64, nl_ppc_write64);

    #[inline]
    fn check(&self, address: u32, size: u32, pc: u32, access: Access) {
        host::nl_ppc_check(self, address, size, pc, access);
    }
}

impl Memory {
    #[inline]
    fn as_flat(&self) -> Option<FlatMemory> {
        NonNull::new(self.flat).map(|base| FlatMemory { base })
    }

    /// The memory for recompiled code, which runs on nothing else.
    #[inline]
    pub fn flat(&self, cpu: &Cpu) -> FlatMemory {
        self.as_flat()
            .unwrap_or_else(|| host::refuse(cpu, c"recompiled code needs flat memory"))
    }

    #[cfg(test)]
    pub fn with_flat(flat: *mut u8) -> Self {
        Self { flat }
    }
}
