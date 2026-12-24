/* Written by cbindgen from nl-guest/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#define BASE 268435456

typedef enum NlAccess {
  NL_ACCESS_READ,
  NL_ACCESS_WRITE,
  NL_ACCESS_EXECUTE,
} NlAccess;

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
 * The thread that makes a call. The callbacks reach the game's memory; those
 * that return false keep the reason, and the call then returns false too.
 */
typedef struct NlCaller {
  uint32_t *gpr;
  uint64_t *fpr;
  void *memory;
  bool (*read)(void*, uint32_t, uint8_t*, uint32_t);
  bool (*write)(void*, uint32_t, const uint8_t*, uint32_t);
  bool (*check)(void*, uint32_t, uint32_t, enum NlAccess);
  void (*refuse)(void*, struct NlText, uint32_t, enum NlAccess);
} NlCaller;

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
 * registers, and callbacks that accept its `memory`.
 */
bool nl_library_call(struct NlLibrary *library, uintptr_t index, struct NlCaller *caller);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
