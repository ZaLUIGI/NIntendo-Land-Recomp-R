//! The game's address space. It is either checked page by page against what
//! was mapped, one flat host range, or somebody else's memory behind callbacks.

use std::cell::UnsafeCell;
use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use nl_ppc::Access;

use crate::fault::NlFault;
use crate::flat::FlatSpace;
use crate::pages::{PAGE_SIZE, Pages};

const SPACE_END: u64 = 1 << 32;
const UNMAPPED: &CStr = c"unmapped guest memory access";
const OUT_OF_BOUNDS: &CStr = c"out-of-bounds guest memory access";
const FORBIDDEN: &CStr = c"guest memory permission fault";

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlErrorKind {
    None,
    Runtime,
    Logic,
    InvalidArgument,
}

#[derive(Clone, Copy, Debug)]
pub struct MemoryError {
    pub kind: NlErrorKind,
    pub message: &'static CStr,
}

impl MemoryError {
    pub fn runtime(message: &'static CStr) -> Self {
        let kind = NlErrorKind::Runtime;
        Self { kind, message }
    }

    fn logic(message: &'static CStr) -> Self {
        let kind = NlErrorKind::Logic;
        Self { kind, message }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlPermissions {
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
}

impl NlPermissions {
    fn allows(self, access: Access) -> bool {
        match access {
            Access::Read => self.readable,
            Access::Write => self.writable,
            Access::Execute => self.executable,
        }
    }
}

type Read<T> = unsafe extern "C-unwind" fn(*mut c_void, u32) -> T;
type Write<T> = unsafe extern "C-unwind" fn(*mut c_void, u32, T);
type ReadBytes = unsafe extern "C-unwind" fn(*mut c_void, u32, *mut u8, u32);
type WriteBytes = unsafe extern "C-unwind" fn(*mut c_void, u32, *const u8, u32);

/// The layout of the runtime's `GuestMemoryCallbacks`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlMemoryCallbacks {
    pub context: *mut c_void,
    pub read8: Option<unsafe extern "C-unwind" fn(*mut c_void, u32) -> u8>,
    pub read16: Option<unsafe extern "C-unwind" fn(*mut c_void, u32) -> u16>,
    pub read32: Option<unsafe extern "C-unwind" fn(*mut c_void, u32) -> u32>,
    pub read64: Option<unsafe extern "C-unwind" fn(*mut c_void, u32) -> u64>,
    pub write8: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, u8)>,
    pub write16: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, u16)>,
    pub write32: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, u32)>,
    pub write64: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, u64)>,
    pub read_bytes: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, *mut u8, u32)>,
    pub write_bytes: Option<unsafe extern "C-unwind" fn(*mut c_void, u32, *const u8, u32)>,
    /// A big-endian mapping of the guest space, or null.
    pub flat_base: *const u8,
    pub flat_size: u64,
}

/// Callbacks that are all there.
#[derive(Clone, Copy)]
struct External {
    context: *mut c_void,
    read8: Read<u8>,
    read16: Read<u16>,
    read32: Read<u32>,
    read64: Read<u64>,
    write8: Write<u8>,
    write16: Write<u16>,
    write32: Write<u32>,
    write64: Write<u64>,
    read_bytes: ReadBytes,
    write_bytes: WriteBytes,
}

impl External {
    fn new(given: &NlMemoryCallbacks) -> Option<Self> {
        Some(Self {
            context: given.context,
            read8: given.read8?,
            read16: given.read16?,
            read32: given.read32?,
            read64: given.read64?,
            write8: given.write8?,
            write16: given.write16?,
            write32: given.write32?,
            write64: given.write64?,
            read_bytes: given.read_bytes?,
            write_bytes: given.write_bytes?,
        })
    }
}

#[derive(Clone, Copy)]
struct Mapping {
    address: u32,
    size: u32,
    permissions: NlPermissions,
}

impl Mapping {
    fn end(&self) -> u64 {
        u64::from(self.address) + u64::from(self.size)
    }
}

/// Methods that only touch the bytes take `&self`: like the console's memory,
/// it does not order what different threads do to it. Pages that are not flat
/// yet belong to one thread.
#[derive(Default)]
pub struct MemoryState {
    /// The host address of guest address 0, or null.
    flat: *mut u8,
    external: Option<External>,
    space: Option<FlatSpace>,
    mappings: Vec<Mapping>,
    pages: UnsafeCell<Pages>,
    /// The mapping that answered the last check.
    last: AtomicUsize,
    allowed: Allowed,
}

/// What may be done to all of each 64 KiB, one bit for each access. A part
/// that no single mapping fills has none set.
struct Allowed(Box<[u8]>);

impl Default for Allowed {
    fn default() -> Self {
        Self(vec![0; 1 << (32 - Self::SHIFT)].into())
    }
}

impl Allowed {
    const SHIFT: u32 = 16;

    fn add(&mut self, mapping: &Mapping) {
        let part = 1 << Self::SHIFT;
        let first = u64::from(mapping.address).div_ceil(part);
        let filled = first..(mapping.end() / part).max(first);
        let bits = [Access::Read, Access::Write, Access::Execute]
            .into_iter()
            .filter(|&access| mapping.permissions.allows(access))
            .fold(0, |bits, access| bits | 1 << access as u8);
        self.0[filled.start as usize..filled.end as usize].fill(bits);
    }

    /// False also where only the mappings can tell.
    #[inline]
    fn covers(&self, address: u32, size: u32, access: Access) -> bool {
        let last = u64::from(address) + u64::from(size) - 1;
        let ends = [address >> Self::SHIFT, (last >> Self::SHIFT) as u32];
        size <= 1 << Self::SHIFT
            && ends.iter().all(|&part| {
                let bits = self.0.get(part as usize);
                bits.is_some_and(|bits| bits & 1 << access as u8 != 0)
            })
    }
}

macro_rules! accessors {
    ($read:ident, $write:ident, $value:ty) => {
        #[inline]
        pub fn $read(&self, address: u32, pc: u32) -> Result<$value, NlFault> {
            if !self.flat.is_null() {
                // SAFETY: a flat range covers every guest address.
                let raw = unsafe {
                    self.flat
                        .add(address as usize)
                        .cast::<$value>()
                        .read_unaligned()
                };
                return Ok(<$value>::from_be(raw));
            }
            if let Some(external) = &self.external {
                // SAFETY: the callbacks take any address.
                return Ok(unsafe { (external.$read)(external.context, address) });
            }
            let size = size_of::<$value>() as u32;
            self.check(address, size, pc, Access::Read, true)?;
            Ok(<$value>::from_be_bytes(self.load(address)))
        }

        #[inline]
        pub fn $write(&self, address: u32, value: $value, pc: u32) -> Result<(), NlFault> {
            if !self.flat.is_null() {
                // SAFETY: as for reading.
                unsafe {
                    self.flat
                        .add(address as usize)
                        .cast::<$value>()
                        .write_unaligned(value.to_be());
                }
                return Ok(());
            }
            if let Some(external) = &self.external {
                // SAFETY: the callbacks take any address.
                unsafe { (external.$write)(external.context, address, value) };
                return Ok(());
            }
            let size = size_of::<$value>() as u32;
            self.check(address, size, pc, Access::Write, true)?;
            self.store(address, value.to_be_bytes());
            Ok(())
        }
    };
}

impl MemoryState {
    pub fn with_callbacks(given: &NlMemoryCallbacks) -> Result<Self, MemoryError> {
        let Some(external) = External::new(given) else {
            return Err(MemoryError {
                kind: NlErrorKind::InvalidArgument,
                message: c"incomplete guest memory callbacks",
            });
        };
        // A shorter mapping would need a bounds check on every access.
        let whole = !given.flat_base.is_null() && given.flat_size >= SPACE_END;
        Ok(Self {
            flat: if whole {
                given.flat_base.cast_mut()
            } else {
                ptr::null_mut()
            },
            external: Some(external),
            ..Self::default()
        })
    }

    pub fn flat_base(&self) -> *const u8 {
        self.flat
    }

    accessors!(read8, write8, u8);
    accessors!(read16, write16, u16);
    accessors!(read32, write32, u32);
    accessors!(read64, write64, u64);

    pub fn map(
        &mut self,
        address: u32,
        size: u32,
        permissions: NlPermissions,
        initial: &[u8],
    ) -> Result<(), MemoryError> {
        if self.external.is_some() {
            return Err(MemoryError::logic(
                c"cannot map callback-backed guest memory",
            ));
        }
        if size == 0 {
            return Err(MemoryError::runtime(c"zero-sized memory map"));
        }
        let end = u64::from(address) + u64::from(size);
        if end > SPACE_END {
            return Err(MemoryError::runtime(c"memory map wraps address space"));
        }
        if initial.len() > size as usize {
            return Err(MemoryError::runtime(c"initial data exceeds memory map"));
        }
        let next = self.mappings.partition_point(|m| m.address < address);
        let overlaps_next = self
            .mappings
            .get(next)
            .is_some_and(|m| end > u64::from(m.address));
        let overlaps_previous = next > 0 && self.mappings[next - 1].end() > u64::from(address);
        if overlaps_next || overlaps_previous {
            return Err(MemoryError::runtime(c"overlapping memory map"));
        }
        if let Some(space) = &self.space {
            space.commit(address, size)?;
        }
        let mapping = Mapping {
            address,
            size,
            permissions,
        };
        self.allowed.add(&mapping);
        self.mappings.insert(next, mapping);
        self.copy_in(address, initial);
        Ok(())
    }

    /// Moves the memory into one flat host range.
    pub fn use_flat_space(&mut self) -> Result<(), MemoryError> {
        if self.external.is_some() || self.space.is_some() {
            return Err(MemoryError::logic(
                c"guest memory already has a host mapping",
            ));
        }
        let space = FlatSpace::new()?;
        for mapping in &self.mappings {
            space.commit(mapping.address, mapping.size)?;
        }
        for (number, page) in self.pages.get_mut().iter() {
            let address = number as usize * PAGE_SIZE;
            // SAFETY: a page is only there if its mapping was committed.
            unsafe {
                ptr::copy_nonoverlapping(page.as_ptr(), space.base().add(address), PAGE_SIZE)
            };
        }
        *self.pages.get_mut() = Pages::default();
        self.flat = space.base();
        self.space = Some(space);
        Ok(())
    }

    pub fn mapped_bytes(&self) -> u64 {
        self.mappings.iter().map(|m| u64::from(m.size)).sum()
    }

    pub fn resident_bytes(&self) -> u64 {
        // SAFETY: nothing borrows the pages between calls.
        let pages = unsafe { &*self.pages.get() };
        (pages.count() * PAGE_SIZE) as u64
    }

    pub fn check(
        &self,
        address: u32,
        width: u32,
        pc: u32,
        access: Access,
        check_permissions: bool,
    ) -> Result<(), NlFault> {
        if self.external.is_some() {
            return Ok(());
        }
        let fault = |reason| NlFault::new(reason, address, width, pc, access);
        let end = u64::from(address) + u64::from(width);
        let permit = |mapping: &Mapping| {
            if check_permissions && !mapping.permissions.allows(access) {
                Err(fault(FORBIDDEN))
            } else {
                Ok(())
            }
        };
        if let Some(cached) = self.mappings.get(self.last.load(Ordering::Relaxed))
            && address >= cached.address
            && end <= cached.end()
        {
            return permit(cached);
        }
        let mut index = self.mappings.partition_point(|m| m.address < address);
        if self.mappings.get(index).map(|m| m.address) != Some(address) {
            index = index.checked_sub(1).ok_or_else(|| fault(UNMAPPED))?;
        }
        let mapping = &self.mappings[index];
        if address < mapping.address || end > mapping.end() {
            return Err(fault(OUT_OF_BOUNDS));
        }
        self.last.store(index, Ordering::Relaxed);
        permit(mapping)
    }

    /// A range may run over several mappings that follow each other.
    pub fn validate_range(
        &self,
        address: u32,
        size: u32,
        pc: u32,
        access: Access,
    ) -> Result<(), NlFault> {
        if self.external.is_some() || size == 0 || self.allowed.covers(address, size, access) {
            return Ok(());
        }
        let fault = |reason| NlFault::new(reason, address, size, pc, access);
        let end = u64::from(address) + u64::from(size);
        if end > SPACE_END {
            return Err(fault(OUT_OF_BOUNDS));
        }
        let after = self.mappings.partition_point(|m| m.address <= address);
        let first = after.checked_sub(1).ok_or_else(|| fault(UNMAPPED))?;
        let mut current = u64::from(address);
        for mapping in &self.mappings[first..] {
            if current < u64::from(mapping.address) || current >= mapping.end() {
                break;
            }
            if !mapping.permissions.allows(access) {
                return Err(fault(FORBIDDEN));
            }
            current = end.min(mapping.end());
            if current == end {
                return Ok(());
            }
        }
        Err(fault(OUT_OF_BOUNDS))
    }

    /// The bytes of a checked access to memory that is not flat.
    #[inline]
    fn load<const N: usize>(&self, address: u32) -> [u8; N] {
        let offset = address as usize % PAGE_SIZE;
        if offset + N > PAGE_SIZE {
            let mut bytes = [0; N];
            self.copy_out(address, &mut bytes);
            return bytes;
        }
        // SAFETY: nothing else borrows the pages during an access.
        let pages = unsafe { &*self.pages.get() };
        match pages.get(address / PAGE_SIZE as u32) {
            Some(page) => std::array::from_fn(|index| page[offset + index]),
            None => [0; N],
        }
    }

    /// Writes a checked access to memory that is not flat.
    #[inline]
    fn store<const N: usize>(&self, address: u32, bytes: [u8; N]) {
        if address as usize % PAGE_SIZE + N > PAGE_SIZE {
            return self.copy_in(address, &bytes);
        }
        // SAFETY: the access stays in one page.
        unsafe { self.host(address).cast::<[u8; N]>().write_unaligned(bytes) };
    }

    /// Calls `each` with every stretch of a range that lies in one page.
    fn chunks(address: u32, length: usize, mut each: impl FnMut(u32, usize, usize)) {
        let mut done = 0;
        while done < length {
            let current = address.wrapping_add(done as u32);
            let count = (length - done).min(PAGE_SIZE - current as usize % PAGE_SIZE);
            each(current, done, count);
            done += count;
        }
    }

    fn copy_out(&self, address: u32, output: &mut [u8]) {
        Self::chunks(address, output.len(), |current, done, count| {
            let target = &mut output[done..done + count];
            let offset = current as usize % PAGE_SIZE;
            if self.space.is_some() {
                // SAFETY: the range was checked, so it is committed.
                unsafe { ptr::copy(self.flat.add(current as usize), target.as_mut_ptr(), count) };
                return;
            }
            // SAFETY: nothing else borrows the pages during an access.
            let pages = unsafe { &*self.pages.get() };
            match pages.get(current / PAGE_SIZE as u32) {
                Some(page) => target.copy_from_slice(&page[offset..offset + count]),
                None => target.fill(0),
            }
        });
    }

    /// Where to write the byte at `address`, good up to the end of its page.
    fn host(&self, address: u32) -> *mut u8 {
        if self.space.is_some() {
            // SAFETY: the flat range covers every guest address.
            return unsafe { self.flat.add(address as usize) };
        }
        // SAFETY: nothing else borrows the pages during an access.
        let pages = unsafe { &mut *self.pages.get() };
        let page = pages.get_or_insert(address / PAGE_SIZE as u32);
        page[address as usize % PAGE_SIZE..].as_mut_ptr()
    }

    fn copy_in(&self, address: u32, input: &[u8]) {
        Self::chunks(address, input.len(), |current, done, count| {
            // SAFETY: the range was checked or mapped, and stays in one page.
            unsafe { ptr::copy(input[done..].as_ptr(), self.host(current), count) };
        });
    }

    pub fn read_bytes(&self, address: u32, output: &mut [u8], pc: u32) -> Result<(), NlFault> {
        if let Some(external) = &self.external {
            // SAFETY: the flat range or the callback fills the whole output.
            unsafe {
                if self.flat.is_null() {
                    let length = output.len() as u32;
                    (external.read_bytes)(external.context, address, output.as_mut_ptr(), length);
                } else {
                    let source = self.flat.add(address as usize);
                    ptr::copy(source, output.as_mut_ptr(), output.len());
                }
            }
            return Ok(());
        }
        self.validate_range(address, output.len() as u32, pc, Access::Read)?;
        self.copy_out(address, output);
        Ok(())
    }

    /// Borrows a readable range straight from flat guest memory when possible.
    pub fn read_slice(&self, address: u32, length: usize, pc: u32) -> Option<&[u8]> {
        if self.flat.is_null() {
            return None;
        }
        let size = u32::try_from(length).ok()?;
        if u64::from(address) + u64::from(size) > 1 << 32 {
            return None;
        }
        if self.external.is_none()
            && self
                .validate_range(address, size, pc, Access::Read)
                .is_err()
        {
            return None;
        }
        // SAFETY: the flat range covers every valid guest address for `self`'s lifetime.
        Some(unsafe { std::slice::from_raw_parts(self.flat.add(address as usize), length) })
    }

    pub fn write_bytes(&self, address: u32, input: &[u8], pc: u32) -> Result<(), NlFault> {
        if let Some(external) = &self.external {
            // SAFETY: as for reading.
            unsafe {
                if self.flat.is_null() {
                    let length = input.len() as u32;
                    (external.write_bytes)(external.context, address, input.as_ptr(), length);
                } else {
                    let target = self.flat.add(address as usize);
                    ptr::copy(input.as_ptr(), target, input.len());
                }
            }
            return Ok(());
        }
        self.validate_range(address, input.len() as u32, pc, Access::Write)?;
        self.copy_in(address, input);
        Ok(())
    }

    /// Repeats `pattern`, which must not be empty, over the range.
    pub fn fill(&self, address: u32, size: u32, pattern: &[u8], pc: u32) -> Result<(), NlFault> {
        if size == 0 || pattern.is_empty() {
            return Ok(());
        }
        if let Some(external) = &self.external {
            for index in 0..size {
                let byte = pattern[index as usize % pattern.len()];
                // SAFETY: the callbacks take any address.
                unsafe {
                    (external.write8)(external.context, address.wrapping_add(index), byte);
                }
            }
            return Ok(());
        }
        self.validate_range(address, size, pc, Access::Write)?;
        Self::chunks(address, size as usize, |current, done, count| {
            // SAFETY: the range was checked, and the slice stays in one page.
            let target = unsafe { std::slice::from_raw_parts_mut(self.host(current), count) };
            if let [byte] = pattern {
                target.fill(*byte);
            } else {
                for (index, byte) in target.iter_mut().enumerate() {
                    *byte = pattern[(done + index) % pattern.len()];
                }
            }
        });
        Ok(())
    }

    #[inline]
    pub fn fetch32(&self, address: u32) -> Result<u32, NlFault> {
        if !address.is_multiple_of(4) {
            let reason = c"unaligned instruction fetch";
            return Err(NlFault::instruction(reason, address));
        }
        if let Some(external) = &self.external {
            // SAFETY: the callbacks take any address.
            return Ok(unsafe { (external.read32)(external.context, address) });
        }
        self.check(address, 4, address, Access::Execute, true)?;
        if self.space.is_some() {
            return self.read32(address, address);
        }
        Ok(u32::from_be_bytes(self.load(address)))
    }

    /// Writes code, whatever its mapping allows.
    pub fn patch16(&self, address: u32, value: u16) -> Result<(), NlFault> {
        if let Some(external) = &self.external {
            // SAFETY: the callbacks take any address.
            unsafe { (external.write16)(external.context, address, value) };
            return Ok(());
        }
        self.check(address, 2, 0, Access::Write, false)?;
        self.copy_in(address, &value.to_be_bytes());
        Ok(())
    }

    pub fn patch32(&self, address: u32, value: u32) -> Result<(), NlFault> {
        if let Some(external) = &self.external {
            // SAFETY: the callbacks take any address.
            unsafe { (external.write32)(external.context, address, value) };
            return Ok(());
        }
        self.check(address, 4, 0, Access::Write, false)?;
        self.copy_in(address, &value.to_be_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: NlPermissions = NlPermissions {
        readable: true,
        writable: true,
        executable: false,
    };
    const CONSTANTS: NlPermissions = NlPermissions {
        writable: false,
        ..DATA
    };

    #[test]
    fn a_range_is_refused_unless_mappings_fill_and_allow_it() {
        let mut memory = MemoryState::default();
        memory.map(0x1_0000, 0x2_8000, DATA, &[]).unwrap();
        memory.map(0x3_8000, 0x1_8000, CONSTANTS, &[]).unwrap();
        let read = |address, size| {
            memory
                .validate_range(address, size, 0, Access::Read)
                .is_ok()
        };
        let write = |address, size| {
            memory
                .validate_range(address, size, 0, Access::Write)
                .is_ok()
        };
        assert!(write(0x1_0000, 0x2_8000) && write(0x1_FFFC, 8) && write(0x3_7FFC, 4));
        assert!(!write(0x3_7FFC, 8) && !write(0x4_0000, 4));
        assert!(read(0x3_7FFC, 8) && read(0x4_FFFF, 1));
        assert!(!read(0x4_FFFC, 8) && !read(0xFFFC, 8) && !read(0xFFFF_FFFF, 1));
        assert!(!read(0xFFFF_FFFC, 8) && read(0xFFFF_FFFC, 0));
    }
}
