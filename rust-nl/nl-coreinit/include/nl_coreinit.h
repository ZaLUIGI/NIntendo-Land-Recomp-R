/* Written by cbindgen from nl-coreinit/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef enum NlFontStatus {
  NL_FONT_STATUS_LOADED,
  NL_FONT_STATUS_UNOPENABLE,
  NL_FONT_STATUS_INVALID,
} NlFontStatus;

/**
 * A heap function, with its arguments in the order the title passes them.
 */
typedef enum NlHeapCall {
  NL_HEAP_CALL_BASE_HEAP,
  NL_HEAP_CALL_CREATE_EXPANDED,
  NL_HEAP_CALL_DESTROY_EXPANDED,
  NL_HEAP_CALL_CREATE_FRAME,
  NL_HEAP_CALL_DESTROY_FRAME,
  NL_HEAP_CALL_ALLOC_FRAME,
  NL_HEAP_CALL_FRAME_ALLOCATABLE,
  NL_HEAP_CALL_ALLOC_EXPANDED,
  NL_HEAP_CALL_FREE_EXPANDED,
  NL_HEAP_CALL_EXPANDED_ALLOCATABLE,
  NL_HEAP_CALL_EXPANDED_TOTAL_FREE,
} NlHeapCall;

/**
 * The functions the title hands `OSDynLoad` to get memory with.
 */
typedef struct NlDynloadAllocator {
  uint32_t alloc;
  uint32_t free;
} NlDynloadAllocator;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Must be given back to `nl_coreinit_free`.
 */
struct NlCoreinit *nl_coreinit_new(void);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and not be used again.
 */
void nl_coreinit_free(struct NlCoreinit *coreinit);

/**
 * The calls of `coreinit`.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
NlLibrary *nl_coreinit_library(const struct NlCoreinit *coreinit);

/**
 * Writes what a title finds in memory when it starts.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and `console` be valid.
 */
bool nl_coreinit_start(const struct NlCoreinit *coreinit, const NlConsole *console);

/**
 * Says where the title imported `OSExitThread` and `_iob`, zero if it did not.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
void nl_coreinit_set_imports(const struct NlCoreinit *coreinit, uint32_t exit_thread, uint32_t iob);

/**
 * Reads the font that `OSGetSharedData` hands out.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`; `path` must be valid text.
 */
enum NlFontStatus nl_coreinit_load_font(const struct NlCoreinit *coreinit, NlText path);

/**
 * Runs a heap function for the runtime.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`; `console` and the three
 * `arguments` must be valid and `out` writable.
 */
bool nl_coreinit_heap(const struct NlCoreinit *coreinit,
                      const NlConsole *console,
                      enum NlHeapCall call,
                      const uint32_t *arguments,
                      uint32_t *out);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and `console` be valid.
 */
bool nl_coreinit_init_mutex(const struct NlCoreinit *coreinit,
                            const NlConsole *console,
                            uint32_t address);

/**
 * Writes the structure of a thread the runtime starts itself.
 *
 * # Safety
 * `console` must be valid.
 */
bool nl_coreinit_init_boot_thread(const NlConsole *console,
                                  uint32_t address,
                                  uint16_t id,
                                  int32_t priority,
                                  uint32_t stack_start,
                                  uint32_t stack_end);

/**
 * Takes a thread off the waiters of an object whose timed wait ran out.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and `console` be valid.
 */
bool nl_coreinit_cancel_timed_wait(const struct NlCoreinit *coreinit,
                                   const NlConsole *console,
                                   uint32_t thread,
                                   uint32_t object);

/**
 * Where the allocator stays while `coreinit` lives. It changes only inside
 * calls.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
const struct NlDynloadAllocator *nl_coreinit_dynload(const struct NlCoreinit *coreinit);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
uint64_t nl_coreinit_ticks(const struct NlCoreinit *coreinit);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
void nl_coreinit_advance_ticks(const struct NlCoreinit *coreinit, uint64_t delta);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
bool nl_coreinit_home_button_menu_enabled(const struct NlCoreinit *coreinit);

/**
 * One bit for each core whose interrupts are off.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
uint8_t nl_coreinit_disabled_interrupts_mask(const struct NlCoreinit *coreinit);

/**
 * Sets up a mutex as a test wants it.
 *
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
void nl_coreinit_seed_mutex(const struct NlCoreinit *coreinit,
                            uint32_t address,
                            uint32_t owner,
                            uint32_t recursion);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and hold a mutex at `address`.
 */
uint32_t nl_coreinit_mutex_owner(const struct NlCoreinit *coreinit, uint32_t address);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new` and hold a mutex at `address`.
 */
uint32_t nl_coreinit_mutex_recursion(const struct NlCoreinit *coreinit, uint32_t address);

/**
 * # Safety
 * `coreinit` must come from `nl_coreinit_new`.
 */
void nl_coreinit_seed_message_queue(const struct NlCoreinit *coreinit, uint32_t address);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
