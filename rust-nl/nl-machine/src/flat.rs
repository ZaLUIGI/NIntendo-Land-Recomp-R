//! The whole 32-bit guest address space reserved as one host range, so guest
//! code reads and writes it directly. Only committed parts are accessible, and
//! touching any other ends the program with a report.

use std::cell::Cell;
use std::fmt::Write;
use std::io::Write as _;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use nl_ppc::Access;

use crate::context::Context;
use crate::memory::MemoryError;
use crate::memory_ffi::{NlMemory, state};

/// An access that starts at the last guest address must still land inside.
const RESERVED: u64 = (1 << 32) + 0x10000;
const FAULT_EXIT_CODE: i32 = 3;
const CALLERS: u32 = 12;

static FAULTING_BASE: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

thread_local! {
    static FAULT_CONTEXT: Cell<(*const Context, *const NlMemory)> =
        const { Cell::new((ptr::null(), ptr::null())) };
}

/// Names the processor state to report when this thread touches memory that is
/// not committed.
pub fn set_context(context: *const Context, memory: *const NlMemory) {
    FAULT_CONTEXT.set((context, memory));
}

unsafe extern "C" {
    fn fflush(stream: *mut std::ffi::c_void) -> i32;
    fn _exit(code: i32) -> !;
}

pub struct FlatSpace {
    base: *mut u8,
}

impl FlatSpace {
    pub fn new() -> Result<Self, MemoryError> {
        let base = os::reserve(RESERVED as usize);
        if base.is_null() {
            let message = c"cannot reserve the guest address space";
            return Err(MemoryError::runtime(message));
        }
        let space = Self { base };
        if !os::install_fault_handler() {
            let message = c"cannot install the guest fault handler";
            return Err(MemoryError::runtime(message));
        }
        FAULTING_BASE.store(base, Ordering::SeqCst);
        Ok(space)
    }

    pub fn base(&self) -> *mut u8 {
        self.base
    }

    /// Makes the pages that hold the range readable and writable. Fresh pages
    /// read as zero.
    pub fn commit(&self, address: u32, size: u32) -> Result<(), MemoryError> {
        // SAFETY: the range is inside the reservation.
        if unsafe { os::commit(self.base, address, size) } {
            Ok(())
        } else {
            Err(MemoryError::runtime(c"cannot commit guest memory"))
        }
    }
}

impl Drop for FlatSpace {
    fn drop(&mut self) {
        let _ = FAULTING_BASE.compare_exchange(
            self.base,
            ptr::null_mut(),
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        // SAFETY: the reservation is this value's own.
        unsafe { os::release(self.base, RESERVED as usize) };
    }
}

fn in_guest_space(address: usize) -> bool {
    let base = FAULTING_BASE.load(Ordering::SeqCst) as usize;
    base != 0 && address >= base && (address - base) < RESERVED as usize
}

/// The return addresses on the guest stack, from the innermost call out.
///
/// # Safety
/// `memory` must be live.
unsafe fn call_chain(context: &Context, memory: *const NlMemory) -> String {
    // SAFETY: the caller vouches for the memory.
    let memory = unsafe { state(memory) };
    let pc = context.cpu.pc;
    let word = |address| {
        memory.check(address, 4, pc, Access::Read, true).ok()?;
        memory.read32(address, pc).ok()
    };
    let mut chain = String::new();
    let mut frame = context.cpu.gpr[1];
    for _ in 0..CALLERS {
        let Some(next @ 1..) = word(frame) else {
            break;
        };
        frame = next;
        let Some(caller) = word(frame.wrapping_add(4)) else {
            break;
        };
        let _ = write!(chain, " {caller:08X}");
    }
    chain
}

fn report_fault(address: usize, access: &str) -> ! {
    let offset = address - FAULTING_BASE.load(Ordering::SeqCst) as usize;
    let mut report =
        format!("STOP guest_fault: unmapped guest {access}\nAddress: 0x{offset:08X}\n");
    let (context, memory) = FAULT_CONTEXT.get();
    // SAFETY: the running thread set both, and they outlive its slice.
    if let Some(context) = unsafe { context.as_ref() } {
        let cpu = &context.cpu;
        let _ = writeln!(
            report,
            "PC: 0x{:08X}\nLR: 0x{:08X}\nInstructions: {}",
            cpu.pc, cpu.lr, cpu.instruction_count
        );
        for (index, value) in cpu.gpr.iter().enumerate() {
            let end = if index % 8 == 7 { '\n' } else { ' ' };
            let _ = write!(report, "r{index}={value:08X}{end}");
        }
        // SAFETY: as above.
        let callers = unsafe { call_chain(context, memory) };
        let _ = writeln!(report, "Callers:{callers}");
    }
    // Windows tools expect the line ends that C writes.
    if cfg!(windows) {
        report = report.replace('\n', "\r\n");
    }
    // A closed stream must not keep the program from ending.
    let _ = std::io::stderr().write_all(report.as_bytes());
    // SAFETY: flushes every C stream and ends the process without unwinding.
    unsafe {
        fflush(ptr::null_mut());
        _exit(FAULT_EXIT_CODE)
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::OnceLock;

    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const MEM_RELEASE: u32 = 0x8000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_READWRITE: u32 = 0x04;
    const ACCESS_VIOLATION: u32 = 0xC000_0005;
    const CONTINUE_SEARCH: i32 = 0;
    const WRITE_VIOLATION: usize = 1;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        record: *const ExceptionRecord,
        address: *const c_void,
        parameter_count: u32,
        information: [usize; 15],
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *const ExceptionRecord,
        context: *const c_void,
    }

    type Handler = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
        fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> i32;
        fn AddVectoredExceptionHandler(first: u32, handler: Handler) -> *mut c_void;
    }

    pub fn reserve(size: usize) -> *mut u8 {
        // SAFETY: a new reservation wherever the system likes.
        unsafe { VirtualAlloc(ptr::null_mut(), size, MEM_RESERVE, PAGE_NOACCESS).cast() }
    }

    /// # Safety
    /// The range must lie in a reservation from `base` on.
    pub unsafe fn commit(base: *mut u8, address: u32, size: u32) -> bool {
        // SAFETY: the caller vouches for the range.
        unsafe {
            let start = base.add(address as usize).cast();
            !VirtualAlloc(start, size as usize, MEM_COMMIT, PAGE_READWRITE).is_null()
        }
    }

    /// # Safety
    /// `base` must come from `reserve`.
    pub unsafe fn release(base: *mut u8, _size: usize) {
        // SAFETY: the caller vouches for the reservation.
        unsafe { VirtualFree(base.cast(), 0, MEM_RELEASE) };
    }

    unsafe extern "system" fn on_exception(info: *const ExceptionPointers) -> i32 {
        // SAFETY: the system passes a filled-in record.
        let record = unsafe { &*(*info).record };
        let address = record.information[1];
        if record.code != ACCESS_VIOLATION || !super::in_guest_space(address) {
            return CONTINUE_SEARCH;
        }
        let access = if record.information[0] == WRITE_VIOLATION {
            "write"
        } else {
            "read"
        };
        super::report_fault(address, access)
    }

    pub fn install_fault_handler() -> bool {
        static INSTALLED: OnceLock<bool> = OnceLock::new();
        *INSTALLED.get_or_init(|| {
            // SAFETY: the handler lives as long as the program.
            !unsafe { AddVectoredExceptionHandler(1, on_exception) }.is_null()
        })
    }
}

#[cfg(unix)]
mod os {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::OnceLock;

    const PROT_NONE: i32 = 0;
    const PROT_READ_WRITE: i32 = 1 | 2;
    const MAP_PRIVATE: i32 = 0x02;
    const SIGSEGV: i32 = 11;
    const SIG_DFL: usize = 0;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    mod system {
        pub const MAP_ANONYMOUS: i32 = 0x20;
        pub const MAP_NORESERVE: i32 = 0x4000;
        pub const SIGBUS: i32 = 7;
        pub const SA_SIGINFO: i32 = 4;
        /// Where `siginfo_t` keeps the address.
        pub const FAULT_ADDRESS: usize = 16;
    }

    #[cfg(target_vendor = "apple")]
    mod system {
        pub const MAP_ANONYMOUS: i32 = 0x1000;
        pub const MAP_NORESERVE: i32 = 0x40;
        pub const SIGBUS: i32 = 10;
        pub const SA_SIGINFO: i32 = 0x40;
        pub const FAULT_ADDRESS: usize = 24;
    }

    use system::*;

    /// `struct sigaction`, with room for the largest signal set behind.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[repr(C)]
    struct SignalAction {
        handler: usize,
        mask: [u64; 16],
        flags: i32,
        restorer: usize,
    }

    #[cfg(all(target_os = "android", target_pointer_width = "64"))]
    #[repr(C)]
    struct SignalAction {
        flags: i32,
        handler: usize,
        mask: u64,
        restorer: usize,
    }

    #[cfg(target_vendor = "apple")]
    #[repr(C)]
    struct SignalAction {
        handler: usize,
        mask: u32,
        flags: i32,
    }

    unsafe extern "C" {
        fn mmap(
            address: *mut c_void,
            length: usize,
            protect: i32,
            flags: i32,
            file: i32,
            offset: i64,
        ) -> *mut c_void;
        fn mprotect(address: *mut c_void, length: usize, protect: i32) -> i32;
        fn munmap(address: *mut c_void, length: usize) -> i32;
        fn getpagesize() -> i32;
        fn sigaction(number: i32, action: *const SignalAction, old: *mut SignalAction) -> i32;
        fn signal(number: i32, handler: usize) -> usize;
    }

    pub fn reserve(size: usize) -> *mut u8 {
        let flags = MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE;
        // SAFETY: a new mapping wherever the system likes.
        let reserved = unsafe { mmap(ptr::null_mut(), size, PROT_NONE, flags, -1, 0) };
        if reserved as isize == -1 {
            ptr::null_mut()
        } else {
            reserved.cast()
        }
    }

    /// # Safety
    /// The range must lie in a reservation from `base` on.
    pub unsafe fn commit(base: *mut u8, address: u32, size: u32) -> bool {
        // SAFETY: the caller vouches for the range.
        unsafe {
            let page_mask = getpagesize() as u64 - 1;
            let first = u64::from(address) & !page_mask;
            let length = u64::from(address) + u64::from(size) - first;
            let start = base.add(first as usize).cast();
            mprotect(start, length as usize, PROT_READ_WRITE) == 0
        }
    }

    /// # Safety
    /// `base` must come from `reserve` with the same size.
    pub unsafe fn release(base: *mut u8, size: usize) {
        // SAFETY: the caller vouches for the reservation.
        unsafe { munmap(base.cast(), size) };
    }

    unsafe extern "C" fn on_signal(number: i32, info: *const u8, _context: *mut c_void) {
        // SAFETY: the system passes a `siginfo_t`.
        let address = unsafe { info.add(FAULT_ADDRESS).cast::<usize>().read() };
        if super::in_guest_space(address) {
            super::report_fault(address, "access");
        }
        // SAFETY: the access happens again and ends the program as usual.
        unsafe { signal(number, SIG_DFL) };
    }

    pub fn install_fault_handler() -> bool {
        static INSTALLED: OnceLock<bool> = OnceLock::new();
        *INSTALLED.get_or_init(|| {
            // SAFETY: all zeros is a valid action, and the handler lives as
            // long as the program.
            unsafe {
                let mut action: SignalAction = std::mem::zeroed();
                action.handler = on_signal as *const () as usize;
                action.flags = SA_SIGINFO;
                sigaction(SIGSEGV, &action, ptr::null_mut()) == 0
                    && sigaction(SIGBUS, &action, ptr::null_mut()) == 0
            }
        })
    }
}
