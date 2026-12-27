//! What every console library in this workspace shares: the thread that makes
//! a call, the list of calls, and the C interface the runtime binds them by.

mod guest;
mod library;
#[cfg(feature = "testing")]
pub mod testing;
mod thread;

use std::ffi::{c_char, c_void};

pub use guest::{Console, Fault, Guest, Memory};
pub use library::{Call, Library, Module, Name};
pub use thread::{NlNewThread, NlRunning, NlThreadStatus};

/// Console libraries behind one list of calls.
pub struct NlLibrary(Vec<Box<dyn Library>>);

impl NlLibrary {
    /// Hands the libraries to the runtime, which gives them back to
    /// `nl_library_free`.
    pub fn export(parts: Vec<Box<dyn Library>>) -> *mut Self {
        Box::into_raw(Box::new(Self(parts)))
    }

    fn locate(&self, mut index: usize) -> Option<(usize, usize)> {
        for (part, library) in self.0.iter().enumerate() {
            if index < library.len() {
                return Some((part, index));
            }
            index -= library.len();
        }
        None
    }

    fn name(&self, index: usize) -> Option<Name> {
        let (part, index) = self.locate(index)?;
        Some(self.0[part].name(index))
    }
}

/// Text that is not zero-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlText {
    pub bytes: *const u8,
    pub length: usize,
}

impl From<&str> for NlText {
    fn from(text: &str) -> Self {
        Self {
            bytes: text.as_ptr(),
            length: text.len(),
        }
    }
}

impl NlText {
    /// # Safety
    /// The text must be null or point to `length` readable bytes that outlive
    /// the result.
    pub unsafe fn as_str<'a>(self) -> Option<&'a str> {
        if self.bytes.is_null() {
            return None;
        }
        // SAFETY: the caller vouches for the pointer and the length.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.bytes, self.length) }).ok()
    }
}

/// Why something failed, as text that ends with a zero.
#[repr(C)]
pub struct NlReason {
    pub text: [c_char; 128],
}

impl From<&str> for NlReason {
    fn from(reason: &str) -> Self {
        let mut text = [0; 128];
        let (_, room) = text.split_last_mut().expect("the text has room");
        for (to, from) in room.iter_mut().zip(reason.bytes()) {
            *to = from as c_char;
        }
        Self { text }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlAccess {
    Read,
    Write,
    Execute,
}

/// A function of the runtime that a library asks it to run, so that whatever it
/// throws stays on the runtime's side.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlHook {
    pub context: *mut c_void,
    pub run: unsafe extern "C" fn(*mut c_void, u32),
}

/// The memory and the machine. `context` goes to every callback. Those that
/// return false keep the reason, and the call then returns false too.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlConsole {
    pub context: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> bool,
    pub write: unsafe extern "C" fn(*mut c_void, u32, *const u8, u32) -> bool,
    pub check: unsafe extern "C" fn(*mut c_void, u32, u32, NlAccess) -> bool,
    pub refuse: unsafe extern "C" fn(*mut c_void, NlText, u32, NlAccess),
    pub core: unsafe extern "C" fn(*mut c_void) -> u32,
    pub current_thread: unsafe extern "C" fn(*mut c_void) -> u32,
    pub ticks: unsafe extern "C" fn(*mut c_void) -> u64,
    pub arm_alarm: unsafe extern "C" fn(*mut c_void, u32, u64, u64, u32),
    pub disarm_alarm: unsafe extern "C" fn(*mut c_void, u32) -> bool,
    pub block_current: unsafe extern "C" fn(*mut c_void, u32),
    pub wake_waiters: unsafe extern "C" fn(*mut c_void, u32),
    pub queue_callback: unsafe extern "C" fn(*mut c_void, u32, u32, bool) -> bool,
    pub start_task: unsafe extern "C" fn(*mut c_void, u32, u32) -> bool,
    pub take_task_result: unsafe extern "C" fn(*mut c_void, *mut u32) -> bool,
    pub scheduled: unsafe extern "C" fn(*mut c_void) -> bool,
    pub sleep: unsafe extern "C" fn(*mut c_void, u64),
    pub pin_core: unsafe extern "C" fn(*mut c_void) -> bool,
    pub unpin_core: unsafe extern "C" fn(*mut c_void) -> bool,
    pub run_hook: unsafe extern "C" fn(*mut c_void, NlHook, u32) -> bool,
    pub check_whole: unsafe extern "C" fn(*mut c_void, u32, u32, NlAccess) -> bool,
    pub refuse_sized: unsafe extern "C" fn(*mut c_void, NlText, u32, u32, NlAccess),
    pub pc: unsafe extern "C" fn(*mut c_void) -> u32,
    pub running: unsafe extern "C" fn(*mut c_void, *mut NlRunning) -> bool,
    pub float_control: unsafe extern "C" fn(*mut c_void) -> u32,
    pub thread_state: unsafe extern "C" fn(*mut c_void, u32) -> NlThreadStatus,
    pub add_suspended_thread: unsafe extern "C" fn(*mut c_void, *const NlNewThread) -> bool,
    pub resume_thread: unsafe extern "C" fn(*mut c_void, u32),
    pub set_affinity: unsafe extern "C" fn(*mut c_void, u32, u8),
    pub block_current_timed: unsafe extern "C" fn(*mut c_void, u32, u64),
    pub take_wait_timeout: unsafe extern "C" fn(*mut c_void, u32) -> bool,
    pub wake_thread: unsafe extern "C" fn(*mut c_void, u32),
    pub leave_thread: unsafe extern "C" fn(*mut c_void, i32),
    pub reschedule: unsafe extern "C" fn(*mut c_void),
    pub stop_title: unsafe extern "C" fn(*mut c_void),
}

/// The thread that makes a call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlCaller {
    pub gpr: *mut u32,
    pub fpr: *mut u64,
    pub lr: u32,
    pub console: NlConsole,
}

fn allowed(allowed: bool) -> Result<(), Fault> {
    if allowed { Ok(()) } else { Err(Fault) }
}

impl Memory for NlConsole {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        // SAFETY: the callback fills exactly the bytes it is given, and the
        // Rust caller got the console from one who vouches for `context`.
        allowed(unsafe {
            (self.read)(
                self.context,
                address,
                bytes.as_mut_ptr(),
                bytes.len() as u32,
            )
        })
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        // SAFETY: as for `read`; the callback only reads the bytes.
        allowed(unsafe { (self.write)(self.context, address, bytes.as_ptr(), bytes.len() as u32) })
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        // SAFETY: as for `read`; no pointer but `context` is passed.
        allowed(unsafe { (self.check)(self.context, address, length, access) })
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        // SAFETY: as for `read`; the callback copies the text.
        unsafe { (self.refuse)(self.context, reason.into(), address, access) };
        Fault
    }

    fn check_whole(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        // SAFETY: as for `read`; no pointer but `context` is passed.
        allowed(unsafe { (self.check_whole)(self.context, address, length, access) })
    }

    fn refuse_sized(&mut self, reason: &str, address: u32, width: u32, access: NlAccess) -> Fault {
        // SAFETY: as for `read`; the callback copies the text.
        unsafe { (self.refuse_sized)(self.context, reason.into(), address, width, access) };
        Fault
    }
}

// SAFETY of each call below: whoever passed the console vouches for
// `context`, and nothing else is passed by pointer.
impl Console for NlConsole {
    fn core(&self) -> u32 {
        unsafe { (self.core)(self.context) }
    }

    fn current_thread(&self) -> u32 {
        unsafe { (self.current_thread)(self.context) }
    }

    fn ticks(&self) -> u64 {
        unsafe { (self.ticks)(self.context) }
    }

    fn arm_alarm(&mut self, alarm: u32, tick: u64, period: u64, handler: u32) {
        unsafe { (self.arm_alarm)(self.context, alarm, tick, period, handler) }
    }

    fn disarm_alarm(&mut self, alarm: u32) -> bool {
        unsafe { (self.disarm_alarm)(self.context, alarm) }
    }

    fn block_current(&mut self, object: u32) {
        unsafe { (self.block_current)(self.context, object) }
    }

    fn wake_waiters(&mut self, object: u32) {
        unsafe { (self.wake_waiters)(self.context, object) }
    }

    fn queue_callback(
        &mut self,
        function: u32,
        argument: u32,
        on_caller: bool,
    ) -> Result<(), Fault> {
        allowed(unsafe { (self.queue_callback)(self.context, function, argument, on_caller) })
    }

    fn start_task(&mut self, function: u32, argument: u32) -> Result<(), Fault> {
        allowed(unsafe { (self.start_task)(self.context, function, argument) })
    }

    fn scheduled(&self) -> bool {
        unsafe { (self.scheduled)(self.context) }
    }

    fn sleep(&mut self, ticks: u64) {
        unsafe { (self.sleep)(self.context, ticks) }
    }

    fn pin_core(&mut self) -> Result<(), Fault> {
        allowed(unsafe { (self.pin_core)(self.context) })
    }

    fn unpin_core(&mut self) -> Result<(), Fault> {
        allowed(unsafe { (self.unpin_core)(self.context) })
    }

    fn run_hook(&mut self, hook: NlHook, value: u32) -> Result<(), Fault> {
        allowed(unsafe { (self.run_hook)(self.context, hook, value) })
    }

    fn pc(&self) -> u32 {
        unsafe { (self.pc)(self.context) }
    }

    fn running(&mut self) -> Result<NlRunning, Fault> {
        let mut running = NlRunning::default();
        allowed(unsafe { (self.running)(self.context, &mut running) })?;
        Ok(running)
    }

    fn float_control(&self) -> u32 {
        unsafe { (self.float_control)(self.context) }
    }

    fn thread_state(&self, thread: u32) -> NlThreadStatus {
        unsafe { (self.thread_state)(self.context, thread) }
    }

    fn add_suspended_thread(&mut self, thread: &NlNewThread) -> Result<(), Fault> {
        allowed(unsafe { (self.add_suspended_thread)(self.context, thread) })
    }

    fn resume_thread(&mut self, thread: u32) {
        unsafe { (self.resume_thread)(self.context, thread) }
    }

    fn set_affinity(&mut self, thread: u32, affinity: u8) {
        unsafe { (self.set_affinity)(self.context, thread, affinity) }
    }

    fn block_current_timed(&mut self, object: u32, ticks: u64) {
        unsafe { (self.block_current_timed)(self.context, object, ticks) }
    }

    fn take_wait_timeout(&mut self, thread: u32) -> bool {
        unsafe { (self.take_wait_timeout)(self.context, thread) }
    }

    fn wake_thread(&mut self, thread: u32) {
        unsafe { (self.wake_thread)(self.context, thread) }
    }

    fn leave_thread(&mut self, value: i32) {
        unsafe { (self.leave_thread)(self.context, value) }
    }

    fn reschedule(&mut self) {
        unsafe { (self.reschedule)(self.context) }
    }

    fn stop_title(&mut self) {
        unsafe { (self.stop_title)(self.context) }
    }

    fn take_task_result(&mut self) -> Option<u32> {
        let mut result = 0u32;
        if unsafe { (self.take_task_result)(self.context, &mut result) } {
            Some(result)
        } else {
            None
        }
    }
}

/// # Safety
/// `library` must come from this workspace and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_free(library: *mut NlLibrary) {
    if !library.is_null() {
        // SAFETY: the caller hands back what `export` boxed.
        drop(unsafe { Box::from_raw(library) });
    }
}

/// Names call `index`. Returns false when there are no more calls.
///
/// # Safety
/// `library` must come from this workspace; `module` and `symbol` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_name(
    library: *const NlLibrary,
    index: usize,
    module: *mut NlText,
    symbol: *mut NlText,
) -> bool {
    // SAFETY: the caller vouches for the library.
    let Some(name) = (unsafe { &*library }).name(index) else {
        return false;
    };
    // SAFETY: the caller vouches for both outputs.
    unsafe {
        module.write(name.module.into());
        symbol.write(name.symbol.into());
    }
    true
}

/// Makes call `index`. Returns false if the game has to stop.
///
/// # Safety
/// `library` must come from this workspace and `index` have a name in it.
/// `caller` must hold 32 general registers, 32 pairs of floating-point
/// registers, and callbacks that accept the console's `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_library_call(
    library: *mut NlLibrary,
    index: usize,
    caller: *const NlCaller,
) -> bool {
    // SAFETY: the caller vouches for both, and nothing else uses them during
    // the call.
    let (library, caller) = unsafe { (&mut *library, *caller) };
    // SAFETY: the registers are separate arrays of these sizes.
    let (gpr, fpr) = unsafe {
        (
            &mut *caller.gpr.cast::<[u32; 32]>(),
            &mut *caller.fpr.cast::<[[u64; 2]; 32]>(),
        )
    };
    let Some((part, index)) = library.locate(index) else {
        return false;
    };
    let (mut memory, mut console) = (caller.console, caller.console);
    let mut guest = Guest {
        gpr,
        fpr,
        lr: caller.lr,
        memory: &mut memory,
        console: &mut console,
    };
    library.0[part].call(index, &mut guest).is_ok()
}
