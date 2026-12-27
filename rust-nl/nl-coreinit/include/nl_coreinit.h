/* Written by cbindgen from nl-coreinit/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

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

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
