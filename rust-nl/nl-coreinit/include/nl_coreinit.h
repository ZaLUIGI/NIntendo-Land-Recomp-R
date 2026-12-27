/* Written by cbindgen from nl-coreinit/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef enum NlSyncOutcome {
  NL_SYNC_OUTCOME_RETURN,
  NL_SYNC_OUTCOME_BLOCK,
  NL_SYNC_OUTCOME_BLOCK_TIMED,
  NL_SYNC_OUTCOME_RESCHEDULE,
} NlSyncOutcome;

typedef struct NlCalendarTime {
  int32_t second;
  int32_t minute;
  int32_t hour;
  int32_t day_of_month;
  int32_t month;
  int32_t year;
  int32_t day_of_week;
  int32_t day_of_year;
  int32_t millisecond;
  int32_t microsecond;
} NlCalendarTime;

typedef struct NlSyncResult {
  enum NlSyncOutcome outcome;
  bool write_r3;
  uint32_t return_value;
  uint32_t wait_object;
  uint64_t timeout_ticks;
} NlSyncResult;

typedef void (*WakeCallback)(void *context, uint32_t thread);

typedef struct NlThreadInit {
  uint32_t thread;
  uint32_t entry;
  uint32_t lr;
  uint32_t argc;
  uint32_t argv;
  uint32_t stack;
  uint32_t stack_end;
  uint32_t sp;
  uint32_t r2;
  uint32_t r13;
  uint32_t fpscr;
  int32_t priority;
  uint16_t thread_id;
  uint8_t attributes;
  uint8_t affinity;
} NlThreadInit;

typedef struct NlThreadCreateParams {
  uint32_t thread;
  uint32_t entry;
  uint32_t stack;
  uint32_t stack_size;
  int32_t priority;
  uint8_t attributes;
  uint32_t caller_thread;
} NlThreadCreateParams;

typedef struct NlThreadCreateLayout {
  uint32_t stack_end;
  uint32_t aligned_stack;
  uint8_t attributes;
  uint8_t affinity;
} NlThreadCreateLayout;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

uint64_t nl_coreinit_nanoseconds_to_ticks(uint64_t nanoseconds);

struct NlCalendarTime nl_coreinit_ticks_to_calendar(int64_t ticks);

struct Heaps *nl_heaps_new(void);

/**
 * # Safety
 * `heaps` must come from `nl_heaps_new` and not be used again.
 */
void nl_heaps_free(struct Heaps *heaps);

/**
 * # Safety
 * `heaps` and `console` must be valid.
 */
bool nl_heaps_write_base_headers(const struct Heaps *heaps, NlConsole *console);

/**
 * # Safety
 * `console` must be valid and `out` writable.
 */
bool nl_heaps_base_heap(NlConsole *console, uint32_t kind, uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_create_frame(struct Heaps *heaps,
                           NlConsole *console,
                           uint32_t base,
                           uint32_t size,
                           uint32_t flags,
                           uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_destroy_frame(struct Heaps *heaps,
                            NlConsole *console,
                            uint32_t handle,
                            uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_alloc_frame(struct Heaps *heaps,
                          NlConsole *console,
                          uint32_t handle,
                          uint32_t size,
                          int32_t alignment,
                          uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_frame_allocatable(const struct Heaps *heaps,
                                NlConsole *console,
                                uint32_t handle,
                                int32_t alignment,
                                uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_create_expanded(struct Heaps *heaps,
                              NlConsole *console,
                              uint32_t base,
                              uint32_t size,
                              uint32_t flags,
                              uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_destroy_expanded(struct Heaps *heaps,
                               NlConsole *console,
                               uint32_t handle,
                               uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_alloc_expanded(struct Heaps *heaps,
                             NlConsole *console,
                             uint32_t handle,
                             uint32_t size,
                             int32_t alignment,
                             uint32_t *out);

/**
 * # Safety
 * `heaps` and `console` must be valid.
 */
bool nl_heaps_free_expanded(struct Heaps *heaps,
                            NlConsole *console,
                            uint32_t handle,
                            uint32_t address);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_expanded_allocatable(const struct Heaps *heaps,
                                   NlConsole *console,
                                   uint32_t handle,
                                   int32_t alignment,
                                   uint32_t *out);

/**
 * # Safety
 * `heaps`, `console`, and `out` must be valid.
 */
bool nl_heaps_expanded_total_free(const struct Heaps *heaps,
                                  NlConsole *console,
                                  uint32_t handle,
                                  uint32_t *out);

struct Sync *nl_sync_new(void);

/**
 * # Safety
 * `sync` must come from `nl_sync_new` and not be used again.
 */
void nl_sync_free(struct Sync *sync);

/**
 * # Safety
 * `sync` must be valid.
 */
void nl_sync_seed_mutex(struct Sync *sync, uint32_t address, uint32_t owner, uint32_t recursion);

/**
 * # Safety
 * `sync` must be valid and hold a mutex at `address`.
 */
uint32_t nl_sync_mutex_owner(const struct Sync *sync, uint32_t address);

/**
 * # Safety
 * `sync` must be valid and hold a mutex at `address`.
 */
uint32_t nl_sync_mutex_recursion(const struct Sync *sync, uint32_t address);

/**
 * # Safety
 * `sync` must be valid.
 */
void nl_sync_seed_message_queue(struct Sync *sync, uint32_t address);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_erase_mutex(struct Sync *sync, NlConsole *console, uint32_t address);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_init_mutex(struct Sync *sync, NlConsole *console, uint32_t address);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid.
 */
bool nl_sync_lock_mutex(struct Sync *sync,
                        NlConsole *console,
                        uint32_t address,
                        uint32_t current,
                        int32_t priority,
                        struct NlSyncResult *out);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid.
 */
bool nl_sync_try_lock_mutex(struct Sync *sync,
                            NlConsole *console,
                            uint32_t address,
                            uint32_t current,
                            uint32_t *out);

/**
 * # Safety
 * `sync` and `console` must be valid, and `wake` safe for `context`.
 */
bool nl_sync_unlock_mutex(struct Sync *sync,
                          NlConsole *console,
                          uint32_t address,
                          uint32_t current,
                          void *context,
                          WakeCallback wake);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_init_event(struct Sync *sync,
                        NlConsole *console,
                        uint32_t address,
                        bool value,
                        uint32_t mode);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_reset_event(struct Sync *sync, NlConsole *console, uint32_t address);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid.
 */
bool nl_sync_wait_event(struct Sync *sync,
                        NlConsole *console,
                        uint32_t address,
                        uint32_t current,
                        int32_t priority,
                        bool timed,
                        uint64_t timeout_nanoseconds,
                        bool timed_out,
                        struct NlSyncResult *out);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_cancel_timed_wait(struct Sync *sync,
                               NlConsole *console,
                               uint32_t thread,
                               uint32_t wait_object);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
 */
bool nl_sync_signal_event(struct Sync *sync,
                          NlConsole *console,
                          uint32_t address,
                          bool all,
                          void *context,
                          WakeCallback wake,
                          struct NlSyncResult *out);

/**
 * # Safety
 * `sync` and `console` must be valid.
 */
bool nl_sync_init_message_queue(struct Sync *sync,
                                NlConsole *console,
                                uint32_t queue,
                                uint32_t messages,
                                uint32_t size);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
 */
bool nl_sync_send_message(struct Sync *sync,
                          NlConsole *console,
                          uint32_t queue,
                          uint32_t message,
                          uint32_t flags,
                          uint32_t current,
                          int32_t priority,
                          void *context,
                          WakeCallback wake,
                          struct NlSyncResult *out);

/**
 * # Safety
 * `sync`, `console`, and `out` must be valid, and `wake` safe for `context`.
 */
bool nl_sync_receive_message(struct Sync *sync,
                             NlConsole *console,
                             uint32_t queue,
                             uint32_t message,
                             uint32_t flags,
                             uint32_t current,
                             int32_t priority,
                             void *context,
                             WakeCallback wake,
                             struct NlSyncResult *out);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_memmove(NlConsole *console, uint32_t destination, uint32_t source, uint32_t count);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_memset(NlConsole *console, uint32_t destination, uint8_t value, uint32_t count);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_yaz0_decompress(NlConsole *console, uint32_t destination, uint32_t source);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_uc_read_sys_config(NlConsole *console,
                                    uint32_t handle,
                                    uint32_t count,
                                    uint32_t settings,
                                    uint32_t *out);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_dynload_acquire(NlConsole *console,
                                 uint32_t name,
                                 uint32_t out_handle,
                                 uint32_t *out);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_dynload_find_export(NlConsole *console,
                                     uint32_t handle,
                                     uint32_t is_data,
                                     uint32_t name,
                                     uint32_t out_address,
                                     uint32_t *out);

/**
 * # Safety
 * `console` and `init` must be valid.
 */
bool nl_coreinit_write_thread_struct(NlConsole *console, const struct NlThreadInit *init);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_write_system_info(NlConsole *console);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_init_boot_thread(NlConsole *console,
                                  uint32_t address,
                                  uint16_t id,
                                  int32_t priority,
                                  uint32_t stack_start,
                                  uint32_t stack_end);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_get_thread_priority(NlConsole *console, uint32_t thread, uint32_t *out);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_resume_thread_counter(NlConsole *console, uint32_t thread, uint32_t *out);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_set_thread_affinity(NlConsole *console, uint32_t thread, uint8_t affinity);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_coreinit_get_thread_specific(NlConsole *console,
                                     uint32_t thread,
                                     uint32_t index,
                                     uint32_t *out);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_set_thread_specific(NlConsole *console,
                                     uint32_t thread,
                                     uint32_t index,
                                     uint32_t value);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_set_thread_name(NlConsole *console, uint32_t thread, uint32_t name);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_init_thread_queue(NlConsole *console, uint32_t queue);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_init_rendezvous(NlConsole *console, uint32_t rendezvous);

/**
 * # Safety
 * `console` and `complete` must be valid.
 */
bool nl_coreinit_wait_rendezvous(NlConsole *console,
                                 uint32_t rendezvous,
                                 uint32_t core,
                                 uint32_t core_mask,
                                 bool *complete);

bool nl_coreinit_is_address_range_dc_valid(uint32_t begin, uint32_t size);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_write_calendar_time(NlConsole *console, uint32_t out, int64_t ticks);

/**
 * # Safety
 * `console`, `params`, and `out` must be valid.
 */
bool nl_coreinit_validate_create_thread(NlConsole *console,
                                        const struct NlThreadCreateParams *params,
                                        struct NlThreadCreateLayout *out);

/**
 * # Safety
 * `out` must be writable.
 */
bool nl_coreinit_ghs_flock_ptr(uint32_t base,
                               uint32_t alias,
                               uint32_t pointer,
                               uint32_t flocks_base,
                               uint32_t *out);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_write_shared_font_ptrs(NlConsole *console,
                                        uint32_t out_address,
                                        uint32_t out_size,
                                        uint32_t address,
                                        uint32_t size);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
