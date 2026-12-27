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

enum NlChangeKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  /**
   * Thread `address` is now in state `value`.
   */
  NL_CHANGE_KIND_STATE,
  /**
   * Thread `address` no longer waits on the object `value`.
   */
  NL_CHANGE_KIND_TIMED_OUT,
  /**
   * Alarm `address` went off and does so again at `value`, unless it is 0.
   */
  NL_CHANGE_KIND_ALARM_FIRED,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlChangeKind NlChangeKind;
#else
typedef uint8_t NlChangeKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * The threads of one title.
 */
typedef struct NlMachine NlMachine;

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

/**
 * Something the title's memory has to show.
 */
typedef struct NlChange {
  NlChangeKind kind;
  uint32_t address;
  uint64_t value;
} NlChange;

/**
 * A function of the title that the console calls.
 */
typedef struct NlCallback {
  uint32_t function;
  uint32_t argument;
  /**
   * The thread that asked for it and that it must not interrupt, or 0.
   */
  uint32_t owner;
  /**
   * An alarm's handler, which may run on a thread that waits.
   */
  bool alarm;
} NlCallback;

/**
 * The thread to run next. `callback.function` is 0 if it just goes on.
 */
typedef struct NlTurn {
  uint32_t thread;
  struct NlCallback callback;
} NlTurn;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

struct NlMachine *nl_machine_new(void);

/**
 * # Safety
 * `machine` must come from `nl_machine_new` and not be used again.
 */
void nl_machine_free(struct NlMachine *machine);

/**
 * Adds a suspended thread. Fails if it exists and has not ended.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_add(struct NlMachine *machine,
                    uint32_t address,
                    int32_t priority,
                    uint8_t affinity);

/**
 * Describes thread `address`. Fails if it is unknown.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointer be
 * writable.
 */
bool nl_machine_thread(struct NlMachine *machine, uint32_t address, struct NlThread *out);

/**
 * Describes the thread added at place `index`.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointer be
 * writable.
 */
bool nl_machine_thread_at(struct NlMachine *machine, uintptr_t index, struct NlThread *out);

/**
 * Describes the running thread. Fails between turns.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointer be
 * writable.
 */
bool nl_machine_current(struct NlMachine *machine, struct NlThread *out);

/**
 * The core of the running thread.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
uint32_t nl_machine_core(struct NlMachine *machine);

/**
 * Takes the oldest change that the title's memory does not show yet.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointer be
 * writable.
 */
bool nl_machine_take_change(struct NlMachine *machine, struct NlChange *out);

/**
 * Sets the cores that a thread may run on. Fails if it is unknown.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_set_affinity(struct NlMachine *machine, uint32_t address, uint8_t affinity);

/**
 * Lets a suspended thread run. Fails if it is unknown.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_resume(struct NlMachine *machine, uint32_t address);

/**
 * Keeps other threads off the current core. Fails if it is taken.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_pin(struct NlMachine *machine);

/**
 * Opens the current core again. Fails if the current thread did not pin it.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_unpin(struct NlMachine *machine);

/**
 * Makes a thread wait for `object`. Fails if it is unknown or has ended.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_block(struct NlMachine *machine, uint32_t address, uint32_t object);

/**
 * Makes the current thread wait until `tick`, or for `object` if that comes
 * first and is not 0.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_block_until(struct NlMachine *machine, uint32_t object, uint64_t tick);

/**
 * Ends a thread's wait. Fails if it does not wait.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_wake(struct NlMachine *machine, uint32_t address);

/**
 * No turn ends in the code from `start` up to `end`, nor in a function it calls directly.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_keep_whole(struct NlMachine *machine, uint32_t start, uint32_t end);

/**
 * Whether a turn may end at `pc` with the return address `lr`.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_may_end_turn(struct NlMachine *machine, uint32_t pc, uint32_t lr);

/**
 * Ends the wait of every thread that waits for `object`.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_wake_waiters(struct NlMachine *machine, uint32_t object);

/**
 * True once after a wait of the thread for an object ran out of time.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_take_timeout(struct NlMachine *machine, uint32_t address);

/**
 * Ends the current thread.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_exit(struct NlMachine *machine);

/**
 * Sets an alarm, or gives one that is set a new time.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_arm_alarm(struct NlMachine *machine,
                          uint32_t alarm,
                          uint64_t tick,
                          uint64_t period,
                          uint32_t handler);

/**
 * Fails if the alarm was not set.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_disarm_alarm(struct NlMachine *machine, uint32_t alarm);

/**
 * Has the title's `function` called with `argument`. `on_caller` keeps it back
 * until the current thread waits.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_queue_callback(struct NlMachine *machine,
                               uint32_t function,
                               uint32_t argument,
                               bool on_caller);

/**
 * The callback that the current thread runs. Fails if there is none.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointer be
 * writable.
 */
bool nl_machine_callback(struct NlMachine *machine, struct NlCallback *out);

/**
 * Lets the current thread go on where its callback interrupted it.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
bool nl_machine_end_callback(struct NlMachine *machine);

/**
 * Forgets the callbacks, both the queued ones and the one that runs.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_clear_callbacks(struct NlMachine *machine);

/**
 * Tells the scheduler when sound callbacks must wait.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_set_sound_gates(struct NlMachine *machine,
                                bool sound_protected,
                                uint8_t disabled_interrupts);

/**
 * Picks the thread that runs next, moving `now` on while every thread waits.
 * Fails if they would wait for ever.
 *
 * # Safety
 * `machine` must come from `nl_machine_new` and the other pointers be valid.
 */
bool nl_machine_start_turn(struct NlMachine *machine, uint64_t *now, struct NlTurn *out);

/**
 * Ends the turn. With `goes_on`, a thread that still runs gets more turns.
 *
 * # Safety
 * `machine` must come from `nl_machine_new`.
 */
void nl_machine_end_turn(struct NlMachine *machine, bool goes_on);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
