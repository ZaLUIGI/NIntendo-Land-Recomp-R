use std::ffi::c_void;

use nl_coreinit::NlCoreinit;
use nl_system::NlControllers;

use super::*;

const COREINIT_CALLS: &str = "\
    IMEnableDim IMIsDimEnabled OSEnableHomeButtonMenu MEMAllocFromDefaultHeap \
    MEMAllocFromDefaultHeapEx MEMFreeToDefaultHeap __ghs_flock_destroy __ghs_flock_file \
    __ghs_flock_ptr __ghs_funlock_file __gh_set_errno MEMAllocFromFrmHeapEx \
    MEMCreateExpHeapEx MEMDestroyExpHeap MEMAllocFromExpHeapEx MEMFreeToExpHeap \
    MEMCreateFrmHeapEx MEMDestroyFrmHeap MEMGetAllocatableSizeForExpHeapEx \
    MEMGetAllocatableSizeForFrmHeapEx MEMGetBaseHeapHandle MEMGetTotalFreeSizeForExpHeap \
    OSBlockMove OSBlockSet OSMemoryBarrier DCZeroRange DCFlushRange DCFlushRangeNoSync \
    DCStoreRange DCStoreRangeNoSync DCInvalidateRange OSIsAddressRangeDCValid UCOpen UCClose \
    UCReadSysConfig OSGetSharedData OSDynLoad_SetAllocator OSDynLoad_Acquire \
    OSDynLoad_FindExport OSReport OSYieldThread OSGetCoreId OSDisableInterrupts \
    OSEnableInterrupts OSCreateAlarm OSSetAlarmUserData OSSetPeriodicAlarm OSSetAlarm \
    OSCancelAlarm OSGetAlarmUserData OSWaitEventWithTimeout OSJoinThread OSGetCurrentThread \
    OSCreateThread OSExitThread OSGetSystemInfo OSGetSystemTime OSGetTime OSGetTick \
    OSGetThreadSpecific OSGetThreadPriority OSIsInterruptEnabled OSRestoreInterrupts \
    OSInitEvent OSResetEvent OSSignalEvent OSSignalEventAll OSWaitEvent OSInitMutex \
    OSInitThreadQueue OSInitMessageQueue OSInitRendezvous OSWaitRendezvous OSSendMessage \
    OSReceiveMessage OSSleepTicks OSIsDebuggerInitialized OSLockMutex OSTryLockMutex \
    OSResumeThread OSSetExceptionCallback OSSetThreadSpecific OSSetThreadName \
    OSSetThreadAffinity OSUnlockMutex __ghsLock __ghsUnlock __ghs_mtx_dst __ghs_mtx_init \
    __ghs_mtx_lock __ghs_mtx_unlock exit memmove memcpy memset";

unsafe extern "C" fn nothing_read(_: *mut c_void, _: *mut u8) -> bool {
    false
}

unsafe extern "C" fn no_remote(_: *mut c_void, _: u32) -> bool {
    false
}

unsafe extern "C" fn no_remote_read(_: *mut c_void, _: u32, _: *mut u8) -> bool {
    false
}

unsafe extern "C" fn no_gamepad_motor(_: *mut c_void, _: *const u8, _: u8) {}
unsafe extern "C" fn no_remote_motor(_: *mut c_void, _: u32, _: bool) {}

/// The handlers of the system libraries, as a title gets them.
fn coreinit_handlers() -> Handlers {
    let controllers = NlControllers {
        context: std::ptr::null_mut(),
        read_gamepad: nothing_read,
        has_remote: no_remote,
        read_remote: no_remote_read,
        set_gamepad_motor: no_gamepad_motor,
        set_remote_motor: no_remote_motor,
    };
    // SAFETY: the function may be called for ever.
    let system = unsafe { nl_system::system_libraries(None, controllers) };
    let gx2 = Shared::default();
    let mut handlers = Handlers::default();
    for library in system.into_iter().chain(NlCoreinit::default().libraries()) {
        assert!(handlers.add_library(library, &gx2).is_ok());
    }
    handlers
}

#[test]
fn every_call_of_the_system_library_has_a_handler() {
    let handlers = coreinit_handlers();
    for symbol in COREINIT_CALLS.split_whitespace() {
        let found = handlers.find(b"coreinit", symbol.as_bytes());
        assert!(found.is_some(), "{symbol}");
    }
}

#[test]
fn semaphore_waits_stay_unbound() {
    let found = coreinit_handlers().find(b"coreinit", b"OSWaitSemaphore");
    assert!(found.is_none());
}

#[test]
fn a_handler_is_found_by_its_module_and_symbol_only() {
    let handlers = coreinit_handlers();
    assert!(handlers.find(b"coreinit", b"OSGetCurrentThread").is_some());
    assert!(handlers.find(b"other", b"OSGetCurrentThread").is_none());
    assert!(handlers.find(b"coreinit", b"OSGetCurrentThreads").is_none());
    assert!(handlers.find(b"proc_ui", b"ProcUIInit").is_some());
}

#[test]
fn a_second_handler_for_a_call_is_refused() {
    let mut handlers = coreinit_handlers();
    let gx2 = Shared::default();
    let mut again = NlCoreinit::default().libraries();
    let refused = handlers.add_library(again.remove(0), &gx2);
    let Err(Failure::Error(message)) = refused else {
        panic!("the calls are bound already");
    };
    assert!(message.contains("already registered"), "{message}");
}

#[test]
fn the_file_calls_have_handlers() {
    let gx2 = Shared::default();
    let mut handlers = Handlers::default();
    let files = nl_files::library(std::path::Path::new("."), None);
    assert!(handlers.add_library(files, &gx2).is_ok());
    assert!(handlers.find(b"coreinit", b"FSInit").is_some());
}

#[test]
fn both_ways_of_calling_a_display_list_have_handlers() {
    let mut handlers = Handlers::default();
    assert!(handlers.add_display_list_calls(&Shared::default()).is_ok());
    for symbol in DISPLAY_LIST_CALLS {
        assert!(handlers.find(b"gx2", symbol.as_bytes()).is_some());
    }
}
