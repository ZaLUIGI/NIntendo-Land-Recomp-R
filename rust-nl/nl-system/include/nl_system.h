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

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * All of the small libraries. `mii` may be null.
 *
 * # Safety
 * `mii` must be safe to call with 96 writable bytes for as long as the
 * result is used.
 */
NlLibrary *nl_system_new(NlMiiSource mii);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
