/* Written by cbindgen from nl-kernel/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * A title starts on the main core and stays there. Titles keep separate data
 * for each core, so moving this thread would make it share another's.
 */
#define NL_MAIN_THREAD_AFFINITY 2

/**
 * Where the round stands. All zeros is a new round.
 */
typedef struct NlScheduler {
  /**
   * The core of the running thread.
   */
  uint32_t core;
  /**
   * A thread just woken for another core, or 0. It goes ahead of the round.
   */
  uint32_t woken;
  /**
   * The thread each core ran in this round.
   */
  uint32_t turns[3];
  bool done[3];
} NlScheduler;

/**
 * One guest thread, as the scheduler sees it.
 */
typedef struct NlThread {
  uint32_t address;
  /**
   * Lower numbers are more important.
   */
  int32_t priority;
  /**
   * Grows each time a thread becomes ready, so equals take turns.
   */
  uint64_t ready_order;
  /**
   * One bit per core the thread may run on.
   */
  uint8_t affinity;
  /**
   * The core only this thread may use, or a number past the last core.
   */
  uint8_t pinned_core;
  bool ready;
} NlThread;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Returns the index of the thread to run next, or -1 when none is ready, and
 * sets the scheduler's core to the one it runs on.
 *
 * # Safety
 * `scheduler` must be valid and `threads` must point to `count` threads.
 */
int32_t nl_scheduler_next(struct NlScheduler *scheduler,
                          const struct NlThread *threads,
                          uintptr_t count,
                          uint32_t excluded);

/**
 * Gives every core a turn again.
 *
 * # Safety
 * `scheduler` must be valid.
 */
void nl_scheduler_start_round(struct NlScheduler *scheduler);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
