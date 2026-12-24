//! The game's memory as recompiled code reads and writes it.

use crate::host;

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

macro_rules! access {
    ($read:ident, $write:ident, $value:ty, $host_read:ident, $host_write:ident) => {
        #[inline]
        pub fn $read(&self, address: u32, pc: u32) -> $value {
            if self.flat.is_null() {
                return host::$host_read(self, address, pc);
            }
            // SAFETY: the range covers every guest address. A page that is not
            // committed ends the program with a report.
            let raw = unsafe {
                self.flat
                    .add(address as usize)
                    .cast::<$value>()
                    .read_unaligned()
            };
            raw.swap_bytes()
        }

        #[inline]
        pub fn $write(&mut self, address: u32, value: $value, pc: u32) {
            if self.flat.is_null() {
                return host::$host_write(self, address, value, pc);
            }
            // SAFETY: as for reading.
            unsafe {
                self.flat
                    .add(address as usize)
                    .cast::<$value>()
                    .write_unaligned(value.swap_bytes());
            }
        }
    };
}

impl Memory {
    access!(read8, write8, u8, nl_ppc_read8, nl_ppc_write8);
    access!(read16, write16, u16, nl_ppc_read16, nl_ppc_write16);
    access!(read32, write32, u32, nl_ppc_read32, nl_ppc_write32);
    access!(read64, write64, u64, nl_ppc_read64, nl_ppc_write64);

    /// Unwinds unless the whole range may be accessed.
    #[inline]
    pub fn check(&self, address: u32, size: u32, pc: u32, access: Access) {
        host::nl_ppc_check(self, address, size, pc, access);
    }

    #[cfg(test)]
    pub fn with_flat(flat: *mut u8) -> Self {
        Self { flat }
    }
}
