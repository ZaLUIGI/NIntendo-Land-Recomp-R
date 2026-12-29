use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::ptr;

use nl_coreinit::{NlCoreinit, nl_coreinit_free, nl_coreinit_new};
use nl_machine::{
    Context, NlFault, NlMemory, NlPermissions, nl_memory_free, nl_memory_map, nl_memory_new,
};
use nl_sound::{NlSound, nl_sound_free, nl_sound_new};

use crate::machine::Callback;
use crate::scheduler::{Error, INSTRUCTIONS_PER_TICK, NlScheduler, NlSchedulerParts, State};

const EXIT_THREAD: u32 = 0x0200_0000;
const MEMORY: u32 = 0x1000_0000;
const THREAD: u32 = MEMORY;
const OTHER: u32 = MEMORY + 0x1000;
const ALARM: u32 = MEMORY + 0x2000;
const STACK: u32 = MEMORY + 0x8000;

unsafe extern "C-unwind" fn throw(_: *const NlFault) -> ! {
    panic!("no recompiled code runs here");
}

unsafe extern "C" fn exit_thread(_: *mut c_void, address: *mut u32) -> bool {
    // SAFETY: the scheduler passes a place for the address.
    unsafe { address.write(EXIT_THREAD) };
    true
}

unsafe extern "C" fn no_exit_thread(_: *mut c_void, _: *mut u32) -> bool {
    false
}

struct Console {
    scheduler: NlScheduler,
    memory: Box<MaybeUninit<NlMemory>>,
    coreinit: *mut NlCoreinit,
    sound: *mut NlSound,
}

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: made by `console` and not used after this.
        unsafe {
            nl_memory_free(self.memory.as_mut_ptr());
            nl_coreinit_free(self.coreinit);
            nl_sound_free(self.sound);
        }
    }
}

/// A scheduler over one mapped page range, without an executor.
fn console(exit: unsafe extern "C" fn(*mut c_void, *mut u32) -> bool) -> Console {
    let mut memory = Box::new(MaybeUninit::<NlMemory>::uninit());
    let permissions = NlPermissions {
        readable: true,
        writable: true,
        executable: false,
    };
    let coreinit = nl_coreinit_new();
    let sound = nl_sound_new();
    // SAFETY: the handle is filled in before it is mapped into, and the parts
    // live as long as the console.
    unsafe {
        nl_memory_new(memory.as_mut_ptr(), ptr::null(), throw);
        nl_memory_map(
            memory.as_mut_ptr(),
            MEMORY,
            0x1_0000,
            permissions,
            ptr::null(),
            0,
        );
        let scheduler = NlScheduler::new(NlSchedulerParts {
            coreinit,
            sound,
            executor: ptr::null_mut(),
            memory: memory.as_mut_ptr(),
            host: ptr::null_mut(),
            exit_thread: exit,
        });
        Console {
            scheduler,
            memory,
            coreinit,
            sound,
        }
    }
}

fn context() -> Context {
    // SAFETY: a context is plain data, and zero is a value of each field.
    let mut context: Context = unsafe { std::mem::zeroed() };
    context.cpu.pc = 0x0300_0000;
    context.cpu.gpr[1] = STACK;
    context
}

fn add(console: &Console, address: u32) -> Result<(), Error> {
    // SAFETY: the context is readable.
    unsafe { console.scheduler.add(address, &context(), 16, 0b010) }
}

/// A console whose one thread has its turn.
fn running() -> (Console, *mut Context) {
    let console = console(exit_thread);
    assert!(add(&console, THREAD).is_ok());
    console.scheduler.state().machine.resume(THREAD);
    assert!(
        console
            .scheduler
            .start_turn()
            .is_ok_and(|turn| turn.is_some())
    );
    let context = console.scheduler.state().current_context().ok().unwrap();
    (console, context)
}

fn read_word(console: &Console, address: u32) -> u32 {
    console.scheduler.memory().read32(address, 0).unwrap()
}

#[test]
fn a_priority_past_the_last_one_is_refused() {
    let console = console(exit_thread);
    // SAFETY: the context is readable.
    let added = unsafe { console.scheduler.add(THREAD, &context(), 32, 0b010) };
    assert!(matches!(added, Err(Error::BadPriority)));
}

#[test]
fn an_affinity_without_a_core_is_refused() {
    let console = console(exit_thread);
    // SAFETY: the context is readable.
    let added = unsafe { console.scheduler.add(THREAD, &context(), 16, 0) };
    assert!(matches!(added, Err(Error::BadAffinity)));
}

#[test]
fn a_thread_added_twice_is_refused() {
    let console = console(exit_thread);
    assert!(add(&console, THREAD).is_ok());
    assert!(matches!(add(&console, THREAD), Err(Error::DuplicateThread)));
}

#[test]
fn the_boot_thread_only_joins_the_main_thread() {
    let console = console(exit_thread);
    assert!(add(&console, THREAD).is_ok());
    assert!(add(&console, OTHER).is_ok());
    // SAFETY: the context is readable.
    let added = unsafe { console.scheduler.add_boot_thread(ALARM, &context(), 16) };
    assert!(matches!(added, Err(Error::TooManyThreads)));
}

#[test]
fn a_new_thread_takes_over_the_context_of_an_ended_one() {
    let (console, context) = running();
    console.scheduler.state().machine.exit();
    assert!(add(&console, THREAD).is_ok());
    assert_eq!(console.scheduler.state().context(THREAD), Some(context));
}

#[test]
fn a_turn_writes_the_thread_state() {
    let (console, _) = running();
    let state = console.scheduler.memory().read8(THREAD + 0x324, 0).unwrap();
    assert_eq!(state, 2);
}

#[test]
fn a_refused_change_is_reported_and_the_next_one_waits() {
    let console = console(exit_thread);
    assert!(add(&console, 0x500).is_ok());
    assert!(add(&console, THREAD).is_ok());
    console.scheduler.state().machine.resume(0x500);
    console.scheduler.state().machine.resume(THREAD);
    let Err(Error::Refused(refusal)) = console.scheduler.apply_changes() else {
        panic!("the write has no memory");
    };
    assert_eq!(refusal.fault().address, 0x500 + 0x324);
    assert!(console.scheduler.state().machine.take_change().is_some());
}

#[test]
fn a_task_returns_to_the_caller_with_its_result_kept_once() {
    let (console, context) = running();
    // SAFETY: the context is the running thread's and in no other use.
    unsafe {
        let started = console.scheduler.start_task(context, 0x0400_0000, 7);
        assert!(started.is_ok());
        (*context).cpu.gpr[3] = 99;
        (*context).cpu.instruction_count = 12;
    }
    assert!(matches!(console.scheduler.return_from_callback(), Ok(true)));
    // SAFETY: as above.
    let cpu = unsafe { &(*context).cpu };
    assert_eq!((cpu.pc, cpu.instruction_count), (0x0300_0000, 12));
    assert!(matches!(console.scheduler.take_task_result(), Ok(Some(99))));
    assert!(matches!(console.scheduler.take_task_result(), Ok(None)));
}

#[test]
fn a_called_function_gets_an_aligned_stack_below_the_callers() {
    let (console, context) = running();
    // SAFETY: the context is the running thread's and in no other use.
    unsafe {
        (*context).cpu.gpr[1] = STACK + 7;
        let started = console.scheduler.start_task(context, 0x0400_0000, 7);
        assert!(started.is_ok());
        assert_eq!((*context).cpu.gpr[1], STACK - 0x100);
        assert_eq!((*context).cpu.lr, EXIT_THREAD);
    }
}

#[test]
fn an_alarm_handler_is_told_its_thread() {
    let (console, context) = running();
    let callback = Callback {
        function: 0x0400_0000,
        argument: ALARM,
        owner: 0,
        alarm: true,
    };
    // SAFETY: the context is the running thread's and in no other use.
    unsafe {
        let begun = console.scheduler.begin_callback(context, THREAD, callback);
        assert!(begun.is_ok());
        let gpr = (*context).cpu.gpr;
        assert_eq!((gpr[3], gpr[4]), (ALARM, THREAD));
    }
}

#[test]
fn a_callback_needs_the_title_to_import_thread_exit() {
    let console = console(no_exit_thread);
    let queued = console.scheduler.queue_callback(0x0400_0000, 0, true);
    assert!(matches!(queued, Err(Error::NoExitThread)));
}

#[test]
fn unpinning_between_turns_says_nothing_is_pinned() {
    let console = console(exit_thread);
    assert!(matches!(console.scheduler.unpin(), Err(Error::NotPinned)));
}

#[test]
fn an_exit_leaves_its_value_in_the_thread() {
    let (console, _) = running();
    assert!(console.scheduler.exit_current(-2).is_ok());
    assert_eq!(read_word(&console, THREAD + 0x334), -2_i32 as u32);
}

#[test]
fn the_time_includes_what_the_turn_has_run() {
    let (console, context) = running();
    let before = console.scheduler.now();
    // SAFETY: the context is the running thread's and in no other use.
    unsafe { (*context).cpu.instruction_count += 5 * INSTRUCTIONS_PER_TICK };
    assert_eq!(console.scheduler.now(), before + 5);
}

#[test]
fn turns_shorter_than_a_tick_add_up() {
    let mut state = State::default();
    let ticks: u64 = (0..INSTRUCTIONS_PER_TICK).map(|_| state.spend(1)).sum();
    assert_eq!(ticks, 1);
}

#[test]
fn a_periodic_alarm_shows_when_it_fires_next() {
    let console = console(exit_thread);
    console.scheduler.state().machine.arm_alarm(ALARM, 0, 50, 0);
    assert!(add(&console, THREAD).is_ok());
    console.scheduler.state().machine.resume(THREAD);
    assert!(console.scheduler.start_turn().is_ok());
    assert_eq!(read_word(&console, ALARM + 0x1C), 50);
}
