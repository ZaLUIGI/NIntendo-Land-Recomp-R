//! A title put together: its memory, its libraries, its executor and its
//! scheduler.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::path::Path;
use std::ptr::NonNull;

use nl_analyzer::{ExecutionImage, ImportTarget};
use nl_coreinit::{NlCoreinit, NlFontStatus, init_boot_thread};
use nl_draw::Bridge;
use nl_gx2::Shared;
use nl_input::{Hold, View};
use nl_kernel::{
    NL_MAIN_THREAD_AFFINITY, NlScheduler, NlSchedulerParts, NlThread, Stop as SchedulerStop,
};
use nl_machine::{
    Context, MemoryState, NlExecutor, NlFault, NlHleCall, NlMemory, NlPermissions, NlSliceEnd,
    TRACE_CAPACITY, nl_executor_dispatch_count, nl_executor_fallback_count, nl_executor_free,
    nl_executor_new, nl_executor_register_native, nl_executor_register_patch,
    nl_executor_set_trace, nl_executor_trace, nl_memory_free,
};
use nl_ppc::Access;
use nl_sound::NlSound;

use crate::address_map::AddressMap;
use crate::executor::HOST;
use crate::fault::{self, Failure, GuestFault};
use crate::handlers::Handlers;
use crate::hooks::{NativeThunk, find_native_hook};
use crate::report::{Category, ExecutionStop, HleCall};

// The console's memory layout, as cafe_abi.h has it.
const CAFE_RANGES: [(u32, u32); 4] = [
    (0x0100_0000, 0x0102_0000),
    (0x1052_0000, 0x4DFA_0000),
    (0xE000_0000, 0xE280_0000),
    (0xF400_0000, 0xF600_0000),
];
const MAIN_THREAD: u32 = 0x0100_0000;
const MAIN_THREAD_ID: u16 = 1;
const MAIN_THREAD_PRIORITY: i32 = 16;
const THREAD_SIZE: u32 = 0x6A0;
const THREAD_ATTRIBUTE_OFFSET: u32 = 0x325;
const GHS_IOB: u32 = 0x0101_0000;
/// The title's own table starts with three files; the data imports need the
/// whole of it.
const IMPORTED_IOB_PREFIX: u32 = 0x20;
const IMPORTED_IOB_REST: u32 = 0x30;
const DISPLAY_LIST_SCRATCH: u32 = 0x5000_0000;
const DISPLAY_LIST_SCRATCH_SIZE: u32 = 0x1000_0000;
const LOCKED_CACHE_CORES: u32 = 3;
const LOCKED_CACHE: u32 = 0xFFC0_0000;
const LOCKED_CACHE_STRIDE: u32 = 0x4_0000;
const LOCKED_CACHE_SIZE: u32 = 0x4000;
/// An import that no title has, for the error viewer it asks the loader for.
const ERROR_VIEWER_STUB: u32 = 0xC100_0000;
const NO_RESERVATION: u32 = 0xFFFF_FFFF;
const DATA: NlPermissions = NlPermissions {
    readable: true,
    writable: true,
    executable: false,
};

/// Registers the blocks of one file of recompiled code with an executor.
pub type RegisterShard = unsafe extern "C-unwind" fn(executor: *mut c_void);

/// A thread's context before it has run.
pub fn new_context() -> Context {
    // SAFETY: a context is plain data, and zero is a value of each field.
    let mut context: Context = unsafe { std::mem::zeroed() };
    context.cpu.reservation_address = NO_RESERVATION;
    context.running = true;
    context
}

/// The path to a word of the game and the values that count: an address, then
/// an offset for each pointer on the way.
pub type WordRule<'a> = (&'a [u32], &'a [u32]);
type OwnedRule = (Vec<u32>, Vec<u32>);

fn owned((path, values): WordRule) -> OwnedRule {
    (path.to_vec(), values.to_vec())
}

/// What a title is put together with besides its program.
pub struct TitleConfig<'a> {
    pub title_root: &'a Path,
    pub save_root: Option<&'a Path>,
    pub shared_font: Option<&'a Path>,
    /// Native functions by the address of the block they stand in for.
    pub hooks: &'a [(u32, &'a [u8])],
    /// Ranges in which no thread's turn ends.
    pub whole_code: &'a [(u32, u32)],
    /// While remotes are held on their side.
    pub sideways_remote: WordRule<'a>,
    /// While a Nunchuk is plugged into them.
    pub nunchuk: WordRule<'a>,
    /// The same, for a title that forgets the first word while it is played.
    pub nunchuk_in_play: WordRule<'a>,
    /// While the GamePad's player looks around through it.
    pub look_around: WordRule<'a>,
    /// While that player draws a bow with the right stick.
    pub bow: WordRule<'a>,
    /// A mutex and the calls that take it before their own.
    pub lock_first: WordRule<'a>,
}

/// The executor of nl-machine, freed with the title.
#[repr(transparent)]
struct ExecutorHandle(NlExecutor);

impl Drop for ExecutorHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is live or empty.
        unsafe { nl_executor_free(&mut self.0) };
    }
}

struct GuestRam(NlMemory);

impl Drop for GuestRam {
    fn drop(&mut self) {
        // SAFETY: the handle is this title's own.
        unsafe { nl_memory_free(&mut self.0) };
    }
}

/// The parts of a title. It stays in one place, because the executor, the
/// scheduler and the libraries keep pointers into it.
#[repr(C)]
pub struct Core {
    /// First, so that the executor's pointer is also the title's.
    executor: ExecutorHandle,
    // Fields drop in this order: what points into the others goes first.
    pub display: RefCell<Option<Bridge>>,
    scheduler: OnceCell<NlScheduler>,
    pub handlers: Handlers,
    /// The handler of each import that has one, by the import's address.
    pub handled: AddressMap<usize>,
    pub imports: AddressMap<ImportTarget>,
    pub branch_overrides: BTreeMap<u32, u32>,
    pub gx2: Shared,
    pub sound: NlSound,
    coreinit: NlCoreinit,
    memory: GuestRam,
    sideways_remote: OwnedRule,
    nunchuk: OwnedRule,
    nunchuk_in_play: OwnedRule,
    look_around: OwnedRule,
    bow: OwnedRule,
    /// What ended the last call that could not say why.
    thrown: RefCell<Option<Failure>>,
    /// Why the last sound frame failed.
    pub sound_failure: RefCell<Option<Failure>>,
}

impl Core {
    pub fn memory(&self) -> &MemoryState {
        // SAFETY: the memory lives as long as the title.
        unsafe { nl_machine::state(&self.memory.0) }
    }

    /// How the game now wants the Wii Remotes held.
    pub fn wanted_hold(&self) -> Hold {
        if self.applies(&self.sideways_remote) {
            Hold::Sideways
        } else if self.applies(&self.nunchuk) || self.applies(&self.nunchuk_in_play) {
            Hold::WithNunchuk
        } else {
            Hold::Upright
        }
    }

    /// What the game now has the GamePad's player do with the view.
    pub fn wanted_view(&self) -> View {
        if self.applies(&self.bow) {
            View::AlongBow
        } else if self.applies(&self.look_around) {
            View::Around
        } else {
            View::Still
        }
    }

    fn applies(&self, (path, values): &OwnedRule) -> bool {
        let mut words = path.iter().copied();
        let read = |address| self.memory().read32(address, 0).ok();
        let Some(first) = words.next().and_then(read) else {
            return false;
        };
        words
            .try_fold(first, |pointer, offset| read(pointer.wrapping_add(offset)))
            .is_some_and(|word| values.contains(&word))
    }

    /// None while the title is put together.
    pub fn scheduler(&self) -> Option<&NlScheduler> {
        self.scheduler.get()
    }

    pub fn keep(&self, failure: Failure) {
        *self.thrown.borrow_mut() = Some(failure);
    }

    fn executor(&self) -> *mut NlExecutor {
        std::ptr::from_ref(self).cast_mut().cast()
    }
}

pub struct Title {
    core: NonNull<Core>,
}

impl Drop for Title {
    fn drop(&mut self) {
        // SAFETY: `new` boxed it, and nothing else frees it.
        drop(unsafe { Box::from_raw(self.core.as_ptr()) });
    }
}

fn memory_error(error: nl_machine::MemoryError) -> Failure {
    Failure::Error(error.message.to_string_lossy().into_owned())
}

fn map_cafe_memory(memory: &mut MemoryState) -> Result<(), Failure> {
    for (start, end) in CAFE_RANGES {
        let mapped = memory.map(start, end - start, DATA, &[]);
        mapped.map_err(|error| {
            let message = error.message.to_string_lossy();
            Failure::Error(format!("Cafe memory collision: {message}"))
        })?;
    }
    Ok(())
}

/// Points the data imports of the table of open files at the runtime's.
fn map_imported_files(
    memory: &mut MemoryState,
    imports: &BTreeMap<u32, ImportTarget>,
) -> Result<(), Failure> {
    for (&address, import) in imports {
        if import.module == b"coreinit" && import.symbol == b"_iob" {
            let rest = address.wrapping_add(IMPORTED_IOB_PREFIX);
            let mapped = memory.map(rest, IMPORTED_IOB_REST, DATA, &[]);
            mapped.map_err(memory_error)?;
            memory.patch32(address, GHS_IOB)?;
        }
    }
    Ok(())
}

/// The lowest address the title imported `symbol` of coreinit at, or zero.
fn import_address(imports: &AddressMap<ImportTarget>, symbol: &[u8]) -> u32 {
    let found = imports
        .iter()
        .filter(|(_, import)| import.module == b"coreinit" && import.symbol == symbol)
        .map(|(&address, _)| address);
    found.min().unwrap_or(0)
}

unsafe extern "C" fn find_exit_thread(core: *mut c_void, address: *mut u32) -> bool {
    // SAFETY: the scheduler hands back the title it belongs to.
    let core = unsafe { &*core.cast::<Core>() };
    let found = import_address(&core.imports, b"OSExitThread");
    // SAFETY: the scheduler passes room for the address.
    unsafe { address.write(found) };
    found != 0
}

fn load_font(coreinit: &NlCoreinit, path: &Path) -> Result<(), Failure> {
    let refused = |what| Failure::Error(format!("{what} shared font: {}", path.display()));
    match coreinit.load_font(path) {
        NlFontStatus::Loaded => Ok(()),
        NlFontStatus::Unopenable => Err(refused("cannot open")),
        NlFontStatus::Invalid => Err(refused("invalid")),
    }
}

impl Title {
    pub fn new(image: ExecutionImage, config: &TitleConfig) -> Result<Self, Failure> {
        fault::install();
        let mut main = new_context();
        image.initialize_cpu(&mut main);
        let (stack_top, stack_base) = (image.stack_top, image.stack_base);
        let mut memory = image.memory;
        map_cafe_memory(&mut memory)?;
        map_imported_files(&mut memory, &image.imports)?;
        if memory
            .validate_range(
                DISPLAY_LIST_SCRATCH,
                DISPLAY_LIST_SCRATCH_SIZE,
                0,
                Access::Write,
            )
            .is_err()
        {
            let size = DISPLAY_LIST_SCRATCH_SIZE;
            let mapped = memory.map(DISPLAY_LIST_SCRATCH, size, DATA, &[]);
            mapped.map_err(memory_error)?;
        }
        for core in 0..LOCKED_CACHE_CORES {
            let start = LOCKED_CACHE + core * LOCKED_CACHE_STRIDE;
            let mapped = memory.map(start, LOCKED_CACHE_SIZE, DATA, &[]);
            mapped.map_err(memory_error)?;
        }
        let memory = GuestRam(NlMemory {
            flat_base: memory.flat_base(),
            state: Box::into_raw(Box::new(memory)),
        });
        let core = Box::new(Core {
            executor: ExecutorHandle(NlExecutor {
                state: std::ptr::null_mut(),
            }),
            display: RefCell::new(None),
            scheduler: OnceCell::new(),
            handlers: Handlers::default(),
            handled: AddressMap::default(),
            imports: image.imports.into_iter().collect(),
            branch_overrides: image.branch_overrides,
            gx2: Shared::default(),
            sound: NlSound::default(),
            coreinit: NlCoreinit::default(),
            memory,
            sideways_remote: owned(config.sideways_remote),
            nunchuk: owned(config.nunchuk),
            nunchuk_in_play: owned(config.nunchuk_in_play),
            look_around: owned(config.look_around),
            bow: owned(config.bow),
            thrown: RefCell::new(None),
            sound_failure: RefCell::new(None),
        });
        let mut title = Self {
            core: NonNull::from(Box::leak(core)),
        };
        title.start_libraries(config)?;
        title.bind_code(config.hooks)?;
        title.start_scheduler(main, stack_top, stack_base)?;
        for &(start, end) in config.whole_code {
            title.scheduler().keep_whole(start..end);
        }
        if let (&[pointer, offset], &[locked, unlocked]) = config.lock_first {
            let coreinit = &title.core().coreinit;
            coreinit.set_lock_first([pointer, offset], [locked, unlocked]);
        }
        Ok(title)
    }

    pub(crate) fn core(&self) -> &Core {
        // SAFETY: the box lives as long as the title.
        unsafe { self.core.as_ref() }
    }

    pub(crate) fn core_pointer(&self) -> *const Core {
        self.core.as_ptr()
    }

    fn scheduler(&self) -> &NlScheduler {
        let scheduler = self.core().scheduler();
        scheduler.expect("a title that is put together has its scheduler")
    }

    /// Writes what the console has in memory and registers every library.
    fn start_libraries(&mut self, config: &TitleConfig) -> Result<(), Failure> {
        let core = self.core();
        // SAFETY: the call gets no context.
        unsafe {
            core.with_console(std::ptr::null_mut(), 0, |mut caller| {
                core.coreinit.start(&mut caller)
            })?;
        }
        if let Some(font) = config.shared_font {
            load_font(&core.coreinit, font)?;
        }
        let files = nl_files::library(config.title_root, config.save_root);
        let system = self.system_libraries();
        let gx2 = self.core().gx2.clone();
        // SAFETY: nothing runs yet, so no other reference to the parts lives.
        let core = unsafe { self.core.as_mut() };
        for library in system {
            core.handlers.add_library(library, &gx2)?;
        }
        core.handlers.add_library(core.sound.library(), &gx2)?;
        core.handlers.add_library(nl_gx2::library(&gx2), &gx2)?;
        core.handlers.add_display_list_calls(&gx2)?;
        core.imports
            .entry(ERROR_VIEWER_STUB)
            .or_insert_with(|| ImportTarget {
                module: b"erreula".to_vec(),
                symbol: b"unrendered_stub".to_vec(),
            });
        core.coreinit.set_imports(
            import_address(&core.imports, b"OSExitThread"),
            import_address(&core.imports, b"_iob"),
        );
        let settings = std::env::var_os("NL_SETTINGS_PATH")
            .map(|path| nl_settings::Settings::load(Path::new(&path)))
            .unwrap_or_else(|| nl_settings::Settings::load(Path::new("settings.toml")))
            .unwrap_or_default();
        let language = match settings.game.language {
            nl_settings::Language::Auto | nl_settings::Language::En => 1,
            nl_settings::Language::Fr => 2,
            nl_settings::Language::Es => 5,
            nl_settings::Language::Pt => 9,
        };
        core.coreinit.set_language(language);
        for library in core.coreinit.libraries() {
            core.handlers.add_library(library, &gx2)?;
        }
        core.handlers.add_library(files, &gx2)?;
        core.handled = core
            .imports
            .iter()
            .filter_map(|(&address, import)| {
                let handler = core.handlers.find(&import.module, &import.symbol)?;
                Some((address, handler))
            })
            .collect();
        Ok(())
    }

    /// Makes the executor and binds the profile's hooks.
    fn bind_code(&mut self, hooks: &[(u32, &[u8])]) -> Result<(), Failure> {
        let executor = self.core().executor();
        // SAFETY: the executor is the title's own, and empty.
        unsafe { nl_executor_new(executor, &HOST) };
        for &(address, name) in hooks {
            let Some(thunk) = find_native_hook(name) else {
                let name = String::from_utf8_lossy(name);
                return Err(Failure::Error(format!("unknown HLE hook '{name}'")));
            };
            // SAFETY: the executor was just made.
            let refused = unsafe { nl_executor_register_patch(executor, address, thunk) };
            if !refused.is_null() {
                // SAFETY: nl-machine returns static text.
                let reason = unsafe { CStr::from_ptr(refused) };
                return Err(Failure::Error(reason.to_string_lossy().into_owned()));
            }
        }
        Ok(())
    }

    fn start_scheduler(
        &mut self,
        main: Context,
        stack_top: u32,
        stack_base: u32,
    ) -> Result<(), Failure> {
        let core = self.core();
        let parts = NlSchedulerParts {
            coreinit: &core.coreinit,
            sound: &core.sound,
            executor: core.executor(),
            memory: std::ptr::from_ref(&core.memory.0).cast_mut(),
            host: self.core.as_ptr().cast(),
            exit_thread: find_exit_thread,
        };
        // SAFETY: the parts live in the title, which also owns the scheduler.
        let scheduler = core
            .scheduler
            .get_or_init(|| unsafe { NlScheduler::new(parts) });
        // SAFETY: the context is copied.
        unsafe {
            scheduler.add_ready(
                MAIN_THREAD,
                &main,
                MAIN_THREAD_PRIORITY,
                NL_MAIN_THREAD_AFFINITY,
            )?;
        }
        let memory = core.memory();
        memory.check(MAIN_THREAD, THREAD_SIZE, 0, Access::Write, true)?;
        // SAFETY: the call gets no context.
        unsafe {
            core.with_console(std::ptr::null_mut(), 0, |mut caller| {
                init_boot_thread(
                    &mut caller,
                    MAIN_THREAD,
                    MAIN_THREAD_ID,
                    MAIN_THREAD_PRIORITY,
                    stack_top,
                    stack_base,
                )
            })?;
        }
        // Its structure now says what the scheduler already knows.
        scheduler.apply_changes()?;
        let attribute = MAIN_THREAD + THREAD_ATTRIBUTE_OFFSET;
        memory.write8(attribute, NL_MAIN_THREAD_AFFINITY, 0)?;
        Ok(())
    }

    /// Registers the recompiled blocks of a program.
    ///
    /// # Safety
    /// Each function must register blocks that work on this crate's contexts
    /// and memory, as `nwiiu-recompile` writes them.
    pub unsafe fn register(&self, shards: &[RegisterShard]) {
        let executor = self.core().executor();
        for register in shards {
            // SAFETY: the caller vouches for the functions.
            unsafe { register(executor.cast()) };
        }
    }

    /// Makes `thunk` answer for the block of `count` instructions at `address`.
    ///
    /// # Safety
    /// The thunk must work on the context and the memory it is given.
    pub unsafe fn register_native(&self, address: u32, count: u64, thunk: NativeThunk) {
        // SAFETY: the executor is live, and the caller vouches for the thunk.
        unsafe { nl_executor_register_native(self.core().executor(), address, count, thunk) };
    }

    pub fn set_trace(&self, enabled: bool) {
        // SAFETY: the executor is live.
        unsafe { nl_executor_set_trace(self.core().executor(), enabled) };
    }

    pub fn dispatch_count(&self) -> u64 {
        // SAFETY: the executor is live.
        unsafe { nl_executor_dispatch_count(self.core().executor()) }
    }

    pub fn fallback_count(&self) -> u64 {
        // SAFETY: the executor is live.
        unsafe { nl_executor_fallback_count(self.core().executor()) }
    }

    pub fn memory(&self) -> &MemoryState {
        self.core().memory()
    }

    /// Every thread and the registers it has, in the order they were made.
    pub fn threads(&self) -> Vec<(NlThread, &Context)> {
        (0..)
            .map_while(|index| self.scheduler().thread_at(index))
            // SAFETY: a context stays where it is, and nothing runs while the
            // title is borrowed.
            .map(|(thread, context)| (thread, unsafe { &*context }))
            .collect()
    }

    /// Runs turns until `budget` instructions are done or the title stops.
    pub fn run(&mut self, budget: u64, quantum: u64) -> Result<ExecutionStop, Failure> {
        let scheduler = self.scheduler();
        match scheduler.run(budget, quantum)? {
            SchedulerStop::Budget { executed } => Ok(self.scheduler_stop(
                Category::InstructionBudget,
                "global instruction budget exhausted",
                executed,
            )),
            SchedulerStop::Deadlock { executed } => {
                Ok(self.scheduler_stop(Category::Deadlock, "Cafe scheduler deadlock", executed))
            }
            SchedulerStop::Slice {
                end,
                fault,
                thread,
                context,
            } => {
                // SAFETY: the scheduler names the context of the thread whose
                // turn ended, which nothing else uses now.
                let cpu = unsafe { &*context.cast::<Context>() };
                // A failure leaves here with the turn open.
                let mut stop = self.end_slice(cpu, end, fault, thread)?;
                stop.instruction_count = scheduler.finish_turn()?;
                Ok(stop)
            }
        }
    }

    fn scheduler_stop(&self, category: Category, reason: &str, executed: u64) -> ExecutionStop {
        let scheduler = self.scheduler();
        let last = scheduler.last_thread();
        let thread = if last == 0 { MAIN_THREAD } else { last };
        let context = scheduler.context(thread);
        // SAFETY: a context stays where it is, and nothing runs now.
        let context = context.and_then(|context| unsafe { context.as_ref() });
        let mut stop = context.map_or_else(ExecutionStop::default, stop_at);
        stop.category = category;
        stop.reason = reason.to_owned();
        stop.instruction_count = executed;
        self.add_trace(&mut stop, last);
        stop
    }

    fn add_trace(&self, stop: &mut ExecutionStop, active_thread: u32) {
        stop.active_thread = active_thread;
        let empty = NlHleCall {
            address: 0,
            thread_id: 0,
            module: "".into(),
            symbol: "".into(),
            returned: false,
        };
        let mut calls = [empty; TRACE_CAPACITY];
        let mut truncated = false;
        // SAFETY: there is room for every call that is kept.
        let count = unsafe {
            nl_executor_trace(self.core().executor(), calls.as_mut_ptr(), &mut truncated)
        };
        // SAFETY: the names are the title's imports.
        let name = |text: nl_guest::NlText| unsafe {
            std::slice::from_raw_parts(text.bytes, text.length).to_vec()
        };
        stop.calls = calls[..count]
            .iter()
            .map(|call| HleCall {
                address: call.address,
                thread_id: call.thread_id,
                module: name(call.module),
                symbol: name(call.symbol),
                returned: call.returned,
            })
            .collect();
        stop.calls_truncated = truncated;
    }

    /// The report of a turn that stopped the title.
    fn end_slice(
        &self,
        cpu: &Context,
        end: NlSliceEnd,
        fault: NlFault,
        thread: u32,
    ) -> Result<ExecutionStop, Failure> {
        let core = self.core();
        let mut stop = stop_at(cpu);
        match end {
            NlSliceEnd::Exit => {
                stop.category = Category::GuestExit;
                stop.reason = "guest requested exit".to_owned();
            }
            NlSliceEnd::MissingImport => {
                stop.category = Category::MissingHle;
                stop.reason = "unimplemented Cafe import".to_owned();
                if let Some(import) = core.imports.get(&cpu.cpu.pc) {
                    stop.module = import.module.clone();
                    stop.symbol = import.symbol.clone();
                }
                stop.arguments.copy_from_slice(&cpu.cpu.gpr[3..11]);
            }
            NlSliceEnd::Fault => self.add_fault(&mut stop, cpu, fault.into()),
            _ => match core.thrown.borrow_mut().take() {
                Some(Failure::Fault(fault)) => self.add_fault(&mut stop, cpu, fault),
                Some(failure) => return Err(failure),
                None => return Err(Failure::Error("guest fault".to_owned())),
            },
        }
        self.add_trace(&mut stop, thread);
        Ok(stop)
    }

    fn add_fault(&self, stop: &mut ExecutionStop, cpu: &Context, fault: GuestFault) {
        stop.category = Category::GuestFault;
        stop.reason = fault.reason;
        stop.pc = fault.pc;
        stop.fault_address = fault.address;
        stop.fault_width = fault.width;
        stop.fault_access = fault.access;
        let current = cpu.current_instruction;
        stop.raw_instruction = current.present.then_some(current.word);
        // Recompiled blocks keep no instruction word. A fetch that failed has
        // none to read.
        if stop.raw_instruction.is_none() && fault.access != Access::Execute as u32 {
            stop.raw_instruction = self.memory().read32(stop.pc, stop.pc).ok();
        }
    }
}

/// Where a thread is.
fn stop_at(context: &Context) -> ExecutionStop {
    let length = context.pc_history.len();
    let oldest = context.history_cursor + length - context.history_size;
    ExecutionStop {
        pc: context.cpu.pc,
        lr: context.cpu.lr,
        instruction_count: context.cpu.instruction_count,
        history: (0..context.history_size)
            .map(|index| context.pc_history[(oldest + index) % length])
            .collect(),
        ..ExecutionStop::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_memory_is_reserved_exactly() {
        let mut memory = MemoryState::default();
        assert!(map_cafe_memory(&mut memory).is_ok());
        let expected: u64 = [0x2_0000, 0x3DA8_0000, 0x0280_0000, 0x0200_0000]
            .iter()
            .sum();
        assert_eq!(memory.mapped_bytes(), expected);
    }

    #[test]
    fn a_mapping_in_the_way_is_a_collision() {
        let mut memory = MemoryState::default();
        assert!(memory.map(0x3000_0000, 0x1000, DATA, &[]).is_ok());
        let refused = map_cafe_memory(&mut memory);
        let Err(Failure::Error(message)) = refused else {
            panic!("the range is taken");
        };
        assert!(message.starts_with("Cafe memory collision"), "{message}");
    }

    const CODE: u32 = 0x0200_0000;
    const EXIT: u32 = 0xC000_9000;
    const STACK: u32 = 0x1000_0000;
    const ADD_ONE: u32 = 0x3863_0001;
    const BACK_ONE: u32 = 0x4BFF_FFFC;

    /// A title that runs `words`, with OSExitThread imported.
    fn program(words: &[u32]) -> Title {
        let code: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let executable = NlPermissions {
            readable: true,
            writable: false,
            executable: true,
        };
        let mut memory = MemoryState::default();
        assert!(memory.map(CODE, 0x100, executable, &code).is_ok());
        assert!(memory.map(STACK, 0x1000, DATA, &[]).is_ok());
        let exit = ImportTarget {
            module: b"coreinit".to_vec(),
            symbol: b"OSExitThread".to_vec(),
        };
        let image = ExecutionImage {
            memory,
            entry_point: CODE,
            stack_base: STACK,
            stack_top: STACK + 0x1000,
            sda_base: 0,
            sda2_base: 0,
            branch_overrides: BTreeMap::new(),
            imports: BTreeMap::from([(EXIT, exit)]),
        };
        let root = std::env::temp_dir();
        let config = TitleConfig {
            title_root: &root,
            save_root: None,
            shared_font: None,
            hooks: &[],
            whole_code: &[],
            sideways_remote: (&[STACK], &[1]),
            nunchuk: (&[STACK + 4, 8], &[6]),
            nunchuk_in_play: (&[STACK + 0x10], &[1]),
            look_around: (&[STACK + 0x10], &[1]),
            bow: (&[STACK + 0x10], &[2]),
            lock_first: (&[], &[]),
        };
        Title::new(image, &config).ok().unwrap()
    }

    #[test]
    fn words_of_the_game_tell_how_controllers_are_held() {
        let title = program(&[ADD_ONE]);
        let core = title.core();
        let write = |address, word| assert!(core.memory().write32(address, word, 0).is_ok());
        assert_eq!(core.wanted_hold(), Hold::Upright);
        write(STACK + 4, STACK + 0x100);
        write(STACK + 0x108, 6);
        assert_eq!(core.wanted_hold(), Hold::WithNunchuk);
        write(STACK, 1);
        assert_eq!(core.wanted_hold(), Hold::Sideways);
        for (word, view) in [(0, View::Still), (1, View::Around), (2, View::AlongBow)] {
            write(STACK + 0x10, word);
            assert_eq!(core.wanted_view(), view);
        }
        write(STACK, 0);
        write(STACK + 0x108, 0);
        assert_eq!(core.wanted_hold(), Hold::Upright);
        write(STACK + 0x10, 1);
        assert_eq!(core.wanted_hold(), Hold::WithNunchuk);
    }

    #[test]
    fn a_run_stops_exactly_at_its_budget() {
        let mut title = program(&[ADD_ONE, BACK_ONE]);
        let stop = title.run(7, 3).ok().unwrap();
        assert!(matches!(stop.category, Category::InstructionBudget));
        assert_eq!((stop.instruction_count, stop.pc), (7, CODE + 4));
    }

    #[test]
    fn a_turn_needs_a_quantum() {
        assert!(program(&[BACK_ONE]).run(7, 0).is_err());
    }

    #[test]
    fn the_only_thread_exiting_leaves_nothing_to_run() {
        // lis r12, ori r12, mtctr r12, bctr
        let jump = [0x3D80_C000, 0x618C_9000, 0x7D89_03A6, 0x4E80_0420];
        let mut title = program(&jump);
        let stop = title.run(10, 10).ok().unwrap();
        assert!(matches!(stop.category, Category::Deadlock));
    }
}
