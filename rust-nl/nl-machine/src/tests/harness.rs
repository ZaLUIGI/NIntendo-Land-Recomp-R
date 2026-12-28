//! An executor over a little code and data, with a runtime made up of tables.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any, resume_unwind};

use nl_guest::NlText;

use crate::context::Context;
use crate::executor::{
    self, NlExecutor, NlExecutorHost, NlHleResult, NlImport, NlSliceEnd, NlThunk, NlWork,
};
use crate::executor_ffi::{nl_executor_free, nl_executor_new, nl_executor_register_patch};
use crate::fault::{NlFault, set_throw};
use crate::memory::{MemoryState, NlPermissions};
use crate::memory_ffi::NlMemory;

pub const CODE: u32 = 0x0200_0000;
pub const DATA: u32 = 0x1000_0000;
pub const IMPORT: u32 = 0xC000_9BC8;
pub const CODE_BYTES: u32 = 0x100;

pub const READ_WRITE: NlPermissions = NlPermissions {
    readable: true,
    writable: true,
    executable: false,
};

pub type Handler = fn(&mut Context) -> NlHleResult;

thread_local! {
    /// The imports the title has, each with what answers it.
    static IMPORTS: RefCell<BTreeMap<u32, Option<Handler>>> = RefCell::default();
    static MOVED: RefCell<BTreeMap<u32, u32>> = RefCell::default();
    static THROWN: Cell<Option<NlFault>> = Cell::default();
}

unsafe extern "C-unwind" fn throw(fault: *const NlFault) -> ! {
    // SAFETY: the executor passes a fault it owns.
    panic_any(Thrown(unsafe { *fault }))
}

struct Thrown(NlFault);

// SAFETY: the reason is a literal.
unsafe impl Send for Thrown {}

fn thrown(payload: Box<dyn Any + Send>) -> NlFault {
    match payload.downcast::<Thrown>() {
        Ok(thrown) => thrown.0,
        Err(other) => resume_unwind(other),
    }
}

unsafe extern "C" fn import(_: *mut NlExecutor, address: u32, import: *mut NlImport) -> bool {
    let Some(handler) = IMPORTS.with_borrow(|imports| imports.get(&address).copied()) else {
        return false;
    };
    // SAFETY: the executor passes a place for the import.
    unsafe {
        import.write(NlImport {
            module: NlText::from("coreinit"),
            symbol: NlText::from("Call"),
            handled: handler.is_some(),
        });
    }
    true
}

unsafe extern "C" fn branch_override(_: *mut NlExecutor, address: u32, target: *mut u32) -> bool {
    let Some(moved) = MOVED.with_borrow(|moved| moved.get(&address).copied()) else {
        return false;
    };
    // SAFETY: the executor passes a place for the target.
    unsafe { target.write(moved) };
    true
}

unsafe extern "C-unwind" fn call_blocks(
    _: *mut NlExecutor,
    thunk: NlThunk,
    cpu: *mut c_void,
    memory: *mut c_void,
    _: u64,
    entry: *mut u32,
) -> bool {
    // SAFETY: the executor passes the context it runs and a place for the
    // address it started at.
    unsafe {
        entry.write((*cpu.cast::<Context>()).cpu.pc);
        thunk(cpu, memory);
    }
    true
}

unsafe extern "C-unwind" fn call_hle(executor: *mut NlExecutor, cpu: *mut c_void) -> NlHleResult {
    let _ = executor;
    // SAFETY: the executor passes the context it runs.
    let context = unsafe { &mut *cpu.cast::<Context>() };
    let handler = IMPORTS.with_borrow(|imports| imports[&context.cpu.pc]);
    handler.expect("only handled imports are called")(context)
}

unsafe extern "C-unwind" fn guard(_: *mut NlExecutor, work: NlWork, argument: *mut c_void) -> bool {
    // SAFETY: the executor passes its work and what the work needs.
    let run = AssertUnwindSafe(|| unsafe { work(argument) });
    match catch_unwind(run) {
        Ok(()) => true,
        Err(payload) => {
            THROWN.set(Some(thrown(payload)));
            false
        }
    }
}

static HOST: NlExecutorHost = NlExecutorHost {
    import,
    branch_override,
    call_blocks,
    call_hle,
    guard,
};

pub fn reason(fault: &NlFault) -> &'static str {
    // SAFETY: the reasons are literals.
    unsafe { CStr::from_ptr(fault.reason) }.to_str().unwrap()
}

/// How a slice ended and what was refused, if something was.
pub struct Stop {
    pub end: NlSliceEnd,
    pub fault: Option<NlFault>,
}

pub struct Machine {
    executor: Box<MaybeUninit<NlExecutor>>,
    pub context: Box<Context>,
    pub memory: Box<MemoryState>,
}

impl Drop for Machine {
    fn drop(&mut self) {
        // SAFETY: made in `new` and not used after this.
        unsafe { nl_executor_free(self.executor.as_mut_ptr()) };
    }
}

impl Machine {
    /// Zeroed registers at the start of the code, which holds `words`, and a
    /// page of data.
    pub fn new(words: &[u32]) -> Self {
        set_throw(throw);
        IMPORTS.with_borrow_mut(BTreeMap::clear);
        MOVED.with_borrow_mut(BTreeMap::clear);
        THROWN.set(None);
        let mut executor = Box::new(MaybeUninit::uninit());
        // SAFETY: the place is writable and the host lives for ever.
        unsafe { nl_executor_new(executor.as_mut_ptr(), &HOST) };
        // SAFETY: zero is a value of every field of the processor state.
        let mut context: Box<Context> = Box::new(unsafe { std::mem::zeroed() });
        context.cpu.pc = CODE;
        context.running = true;
        let mut machine = Self {
            executor,
            context,
            memory: Box::default(),
        };
        let code = NlPermissions {
            readable: true,
            writable: false,
            executable: true,
        };
        machine.map(CODE, CODE_BYTES, code);
        machine.map(DATA, 0x1000, READ_WRITE);
        for (address, &word) in (CODE..).step_by(4).zip(words) {
            machine.memory.patch32(address, word).unwrap();
        }
        machine
    }

    pub fn map(&mut self, address: u32, size: u32, permissions: NlPermissions) {
        self.memory.map(address, size, permissions, &[]).unwrap();
    }

    /// Lets the loader move the branch at `address`.
    pub fn move_branch(&mut self, address: u32, target: u32) {
        MOVED.with_borrow_mut(|moved| moved.insert(address, target));
    }

    /// Adds an import, answered by `handler` if there is one.
    pub fn import(&mut self, address: u32, handler: Option<Handler>) {
        IMPORTS.with_borrow_mut(|imports| imports.insert(address, handler));
    }

    pub fn executor(&mut self) -> *mut NlExecutor {
        self.executor.as_mut_ptr()
    }

    pub fn register_native(&mut self, address: u32, count: u64, thunk: NlThunk) {
        // SAFETY: the executor is the machine's own.
        unsafe { executor::register_native(self.executor(), address, count, thunk) };
    }

    pub fn register_patch(&mut self, address: u32, thunk: NlThunk) {
        // SAFETY: the executor is the machine's own.
        let refused = unsafe { nl_executor_register_patch(self.executor(), address, thunk) };
        assert!(refused.is_null());
    }

    /// Blocks run by the executor, and blocks it had to interpret instead.
    pub fn counts(&mut self) -> (u64, u64) {
        // SAFETY: the executor is the machine's own and idle.
        let state = unsafe { &*(*self.executor()).state };
        (state.dispatch.dispatched, state.fallbacks)
    }

    fn handle(&mut self) -> NlMemory {
        NlMemory {
            flat_base: std::ptr::null(),
            state: &mut *self.memory,
        }
    }

    /// Interprets the instruction at the program counter.
    pub fn step(&mut self) -> Result<(), NlFault> {
        let mut handle = self.handle();
        let executor = self.executor();
        let context: *mut Context = &mut *self.context;
        // SAFETY: all three are the machine's own.
        let run = AssertUnwindSafe(|| unsafe { executor::step(executor, context, &mut handle) });
        catch_unwind(run).unwrap_or_else(|payload| Err(thrown(payload)))
    }

    /// Carries out `word` from the start of the code.
    pub fn execute(&mut self, word: u32) -> Result<(), NlFault> {
        self.memory.patch32(CODE, word).unwrap();
        self.context.cpu.pc = CODE;
        self.step()
    }

    /// As `execute`, for a word that has to be accepted.
    #[track_caller]
    pub fn run_word(&mut self, word: u32) {
        if let Err(fault) = self.execute(word) {
            panic!("{word:#010x}: {}", reason(&fault));
        }
    }

    /// Runs until `endpoint` instructions have run or something stops it.
    pub fn run(&mut self, endpoint: u64) -> Stop {
        let mut handle = self.handle();
        let executor = self.executor();
        let context: *mut Context = &mut *self.context;
        let mut fault = MaybeUninit::uninit();
        // SAFETY: all are the machine's own, and the fault is writable.
        let end = unsafe {
            executor::run_slice(
                executor,
                context,
                &mut handle,
                endpoint,
                1,
                fault.as_mut_ptr(),
            )
        };
        let fault = match end {
            // SAFETY: the executor filled it in.
            NlSliceEnd::Fault => Some(unsafe { fault.assume_init() }),
            NlSliceEnd::Threw => THROWN.take(),
            _ => None,
        };
        Stop { end, fault }
    }

    /// The addresses of the latest instructions, the oldest first.
    pub fn history(&self) -> Vec<u32> {
        let context = &self.context;
        let size = context.history_size;
        let ring = context.pc_history.len();
        let first = (context.history_cursor + ring - size) % ring;
        (0..size)
            .map(|index| context.pc_history[(first + index) % ring])
            .collect()
    }

    pub fn word(&self, address: u32) -> u32 {
        self.memory.read32(address, 0).unwrap()
    }

    pub fn set_word(&mut self, address: u32, value: u32) {
        self.memory.write32(address, value, 0).unwrap();
    }
}
