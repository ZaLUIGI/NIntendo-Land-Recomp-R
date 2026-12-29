/* Written by cbindgen from nl-kernel/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_coreinit.h"
#include "nl_machine.h"
#include "nl_sound.h"

/**
 * A title starts on the main core and stays there. Titles keep separate data
 * for each core, so moving this thread would make it share another's.
 */
#define NL_MAIN_THREAD_AFFINITY 2

/**
 * The console runs many instructions in one tick of its clock. With fewer the
 * threads that wait for an idle core, such as those that load, hardly run.
 */
#define INSTRUCTIONS_PER_TICK 4

/**
 * Which exception the runtime throws.
 */
enum NlStatusKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  NL_STATUS_KIND_OK,
  NL_STATUS_KIND_INVALID_ARGUMENT,
  NL_STATUS_KIND_RUNTIME_ERROR,
  NL_STATUS_KIND_LOGIC_ERROR,
  /**
   * `nl_scheduler_fault` says what was refused.
   */
  NL_STATUS_KIND_FAULT,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlStatusKind NlStatusKind;
#else
typedef uint8_t NlStatusKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * The numbers are the ones a title sees in its thread structure.
 */
enum NlThreadState
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  NL_THREAD_STATE_SUSPENDED = 0,
  NL_THREAD_STATE_READY = 1,
  NL_THREAD_STATE_RUNNING = 2,
  NL_THREAD_STATE_WAITING = 4,
  NL_THREAD_STATE_MORIBUND = 8,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlThreadState NlThreadState;
#else
typedef uint8_t NlThreadState;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

enum NlRunEndKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  NL_RUN_END_KIND_BUDGET,
  NL_RUN_END_KIND_DEADLOCK,
  /**
   * `slice` stopped the title. `nl_scheduler_finish_turn` closes the turn.
   */
  NL_RUN_END_KIND_SLICE,
  NL_RUN_END_KIND_FAILED,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlRunEndKind NlRunEndKind;
#else
typedef uint8_t NlRunEndKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

typedef struct NlScheduler NlScheduler;

/**
 * What the scheduler works with. All of it must outlive the scheduler.
 */
typedef struct NlSchedulerParts {
  const NlCoreinit *coreinit;
  const NlSound *sound;
  NlExecutor *executor;
  NlMemory *memory;
  /**
   * Passed to `exit_thread`.
   */
  void *host;
  /**
   * The address at which the title imports `OSExitThread`. Must not throw.
   */
  bool (*exit_thread)(void *host, uint32_t *address);
} NlSchedulerParts;

typedef struct NlStatus {
  NlStatusKind kind;
  /**
   * Static text.
   */
  const char *message;
} NlStatus;

/**
 * One thread, as the host may see it.
 */
typedef struct NlThread {
  uint32_t address;
  int32_t priority;
  uint8_t affinity;
  NlThreadState state;
  uint32_t wait_object;
  bool sleeping;
} NlThread;

typedef struct NlRunEnd {
  NlRunEndKind kind;
  struct NlStatus status;
  NlSliceEnd slice;
  NlFault fault;
  uint32_t thread;
  void *cpu;
  uint64_t executed;
} NlRunEnd;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * # Safety
 * The parts must outlive the scheduler and stay on its thread.
 */
struct NlScheduler *nl_scheduler_new(struct NlSchedulerParts parts);

/**
 * # Safety
 * `machine` must come from `nl_scheduler_new` and not be used again.
 */
void nl_scheduler_free(struct NlScheduler *machine);

/**
 * The fault of the last status of that kind.
 *
 * # Safety
 * See the module. The text is good until the next fault.
 */
NlFault nl_scheduler_fault(const struct NlScheduler *machine);

/**
 * Adds a suspended thread.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_add(const struct NlScheduler *machine,
                                 uint32_t address,
                                 const void *cpu,
                                 int32_t priority,
                                 uint8_t affinity);

/**
 * Adds the one thread the runtime may start beside the main one, ready.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_add_boot_thread(const struct NlScheduler *machine,
                                             uint32_t address,
                                             const void *cpu,
                                             int32_t priority);

/**
 * Adds a thread that is ready to run. The caller has still to write the
 * changes.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_add_ready(const struct NlScheduler *machine,
                                       uint32_t address,
                                       const void *cpu,
                                       int32_t priority,
                                       uint8_t affinity);

/**
 * The context of a thread, which stays where it is.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_context(const struct NlScheduler *machine,
                                     uint32_t address,
                                     void **out);

/**
 * # Safety
 * See the module.
 */
bool nl_scheduler_has_thread(const struct NlScheduler *machine, uint32_t address);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_thread(const struct NlScheduler *machine,
                                    uint32_t address,
                                    struct NlThread *out);

/**
 * The thread added at place `index` and its context.
 *
 * # Safety
 * See the module.
 */
bool nl_scheduler_thread_at(const struct NlScheduler *machine,
                            size_t index,
                            struct NlThread *out,
                            const void **cpu);

/**
 * The running thread. Fails between turns.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_current(const struct NlScheduler *machine, struct NlThread *out);

/**
 * The core of the running thread.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_core(const struct NlScheduler *machine, uint32_t *out);

/**
 * The thread of the last turn, or 0.
 *
 * # Safety
 * See the module.
 */
uint32_t nl_scheduler_last_thread(const struct NlScheduler *machine);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_set_affinity(const struct NlScheduler *machine,
                                          uint32_t address,
                                          uint8_t affinity);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_resume(const struct NlScheduler *machine, uint32_t address);

/**
 * Writes what is still to be written to the title's memory.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_apply_changes(const struct NlScheduler *machine);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_block(const struct NlScheduler *machine,
                                   uint32_t address,
                                   uint32_t object);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_block_until(const struct NlScheduler *machine,
                                         uint32_t object,
                                         uint64_t delta);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_wake(const struct NlScheduler *machine, uint32_t address);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_wake_waiters(const struct NlScheduler *machine, uint32_t object);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_take_timeout(const struct NlScheduler *machine,
                                          uint32_t address,
                                          bool *out);

/**
 * No turn ends in the code from `start` up to `end`, nor in a function it
 * calls directly.
 *
 * # Safety
 * See the module.
 */
void nl_scheduler_keep_whole(const struct NlScheduler *machine, uint32_t start, uint32_t end);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_pin(const struct NlScheduler *machine);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_unpin(const struct NlScheduler *machine);

/**
 * The title's time.
 *
 * # Safety
 * See the module.
 */
uint64_t nl_scheduler_ticks(const struct NlScheduler *machine);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_exit_current(const struct NlScheduler *machine, int32_t value);

/**
 * # Safety
 * See the module.
 */
void nl_scheduler_arm_alarm(const struct NlScheduler *machine,
                            uint32_t alarm,
                            uint64_t tick,
                            uint64_t period,
                            uint32_t handler);

/**
 * Fails if the alarm was not set.
 *
 * # Safety
 * See the module.
 */
bool nl_scheduler_disarm_alarm(const struct NlScheduler *machine, uint32_t alarm);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_queue_callback(const struct NlScheduler *machine,
                                            uint32_t function,
                                            uint32_t argument,
                                            bool external);

/**
 * # Safety
 * See the module.
 */
void nl_scheduler_clear_callbacks(const struct NlScheduler *machine);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_return_from_callback(const struct NlScheduler *machine, bool *ended);

/**
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_start_task(const struct NlScheduler *machine,
                                        void *cpu,
                                        uint32_t function,
                                        uint32_t argument);

/**
 * `found` says whether `result` was written.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_take_task_result(const struct NlScheduler *machine,
                                              uint32_t *result,
                                              bool *found);

/**
 * Runs turns until `budget` instructions are done or the title stops.
 *
 * # Safety
 * See the module.
 */
struct NlRunEnd nl_scheduler_run(const struct NlScheduler *machine,
                                 uint64_t budget,
                                 uint64_t quantum);

/**
 * Closes the turn that stopped the title; `executed` gets what the run ran.
 *
 * # Safety
 * See the module.
 */
struct NlStatus nl_scheduler_finish_turn(const struct NlScheduler *machine, uint64_t *executed);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
