/* Written by cbindgen from nl-guest/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

typedef enum NlAccess {
  NL_ACCESS_READ,
  NL_ACCESS_WRITE,
  NL_ACCESS_EXECUTE,
} NlAccess;

typedef enum NlThreadStatus {
  NL_THREAD_STATUS_UNKNOWN,
  NL_THREAD_STATUS_LIVE,
  NL_THREAD_STATUS_ENDED,
} NlThreadStatus;

/**
 * Console libraries behind one list of calls.
 */
typedef struct NlLibrary NlLibrary;

/**
 * Text that is not zero-terminated.
 */
typedef struct NlText {
  const uint8_t *bytes;
  uintptr_t length;
} NlText;

/**
 * A function of the runtime that a library asks it to run, so that whatever it
 * throws stays on the runtime's side.
 */
typedef struct NlHook {
  void *context;
  void (*run)(void*, uint32_t);
} NlHook;

/**
 * The thread the scheduler runs.
 */
typedef struct NlRunning {
  uint32_t thread;
  uint32_t core;
  int32_t priority;
} NlRunning;

/**
 * A thread for the scheduler, with the registers it starts from.
 */
typedef struct NlNewThread {
  uint32_t thread;
  uint32_t entry;
  uint32_t lr;
  uint32_t sp;
  uint32_t r2;
  uint32_t argc;
  uint32_t argv;
  uint32_t r13;
  uint32_t fpscr;
  int32_t priority;
  uint8_t affinity;
} NlNewThread;

/**
 * The memory and the machine. `context` goes to every callback. Those that
 * return false keep the reason, and the call then returns false too.
 */
typedef struct NlConsole {
  void *context;
  bool (*read)(void*, uint32_t, uint8_t*, uint32_t);
  bool (*write)(void*, uint32_t, const uint8_t*, uint32_t);
  bool (*check)(void*, uint32_t, uint32_t, enum NlAccess);
  void (*refuse)(void*, struct NlText, uint32_t, enum NlAccess);
  uint32_t (*core)(void*);
  uint32_t (*current_thread)(void*);
  uint64_t (*ticks)(void*);
  void (*arm_alarm)(void*, uint32_t, uint64_t, uint64_t, uint32_t);
  bool (*disarm_alarm)(void*, uint32_t);
  void (*block_current)(void*, uint32_t);
  void (*wake_waiters)(void*, uint32_t);
  bool (*queue_callback)(void*, uint32_t, uint32_t, bool);
  bool (*start_task)(void*, uint32_t, uint32_t);
  bool (*take_task_result)(void*, uint32_t*);
  bool (*scheduled)(void*);
  void (*sleep)(void*, uint64_t);
  bool (*pin_core)(void*);
  bool (*unpin_core)(void*);
  bool (*run_hook)(void*, struct NlHook, uint32_t);
  bool (*check_whole)(void*, uint32_t, uint32_t, enum NlAccess);
  void (*refuse_sized)(void*, struct NlText, uint32_t, uint32_t, enum NlAccess);
  uint32_t (*pc)(void*);
  bool (*running)(void*, struct NlRunning*);
  uint32_t (*float_control)(void*);
  enum NlThreadStatus (*thread_state)(void*, uint32_t);
  bool (*add_suspended_thread)(void*, const struct NlNewThread*);
  void (*resume_thread)(void*, uint32_t);
  void (*set_affinity)(void*, uint32_t, uint8_t);
  void (*block_current_timed)(void*, uint32_t, uint64_t);
  bool (*take_wait_timeout)(void*, uint32_t);
  void (*wake_thread)(void*, uint32_t);
  void (*leave_thread)(void*, int32_t);
  void (*reschedule)(void*);
  void (*stop_title)(void*);
} NlConsole;

/**
 * The thread that makes a call.
 */
typedef struct NlCaller {
  uint32_t *gpr;
  uint64_t *fpr;
  uint32_t lr;
  struct NlConsole console;
} NlCaller;

/**
 * Why something failed, as text that ends with a zero.
 */
typedef struct NlReason {
  char text[128];
} NlReason;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * # Safety
 * `library` must come from this workspace and not be used again.
 */
void nl_library_free(struct NlLibrary *library);

/**
 * Names call `index`. Returns false when there are no more calls.
 *
 * # Safety
 * `library` must come from this workspace; `module` and `symbol` must be
 * writable.
 */
bool nl_library_name(const struct NlLibrary *library,
                     uintptr_t index,
                     struct NlText *module,
                     struct NlText *symbol);

/**
 * Makes call `index`. Returns false if the game has to stop.
 *
 * # Safety
 * `library` must come from this workspace and `index` have a name in it.
 * `caller` must hold 32 general registers, 32 pairs of floating-point
 * registers, and callbacks that accept the console's `context`.
 */
bool nl_library_call(struct NlLibrary *library, uintptr_t index, const struct NlCaller *caller);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
