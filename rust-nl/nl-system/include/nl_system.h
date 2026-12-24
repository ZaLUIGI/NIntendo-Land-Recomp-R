/* Written by cbindgen from nl-system/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

/**
 * Writes the 96 bytes of the account's Mii, or returns false if it has none.
 */
typedef bool (*NlMiiSource)(uint8_t*);

/**
 * Where the GamePad's readings come from. `read` gets `context` and fills the
 * 172 bytes of one, with the held buttons first, or returns false if there is
 * no GamePad.
 */
typedef struct NlGamepad {
  void *context;
  bool (*read)(void*, uint8_t*);
} NlGamepad;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * All of the small libraries. `mii` may be null.
 *
 * # Safety
 * `mii` must be safe to call with 96 writable bytes, and `gamepad.read` with
 * its context and 172, for as long as the result is used.
 */
NlLibrary *nl_system_new(NlMiiSource mii, struct NlGamepad gamepad);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
