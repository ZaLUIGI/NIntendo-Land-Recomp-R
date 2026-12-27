/* Written by cbindgen from nl-ffi/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
typedef struct NlMemory NlMemory;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Writes the player's own Mii, `FFLStoreData`, to `mii`. Returns false and
 * leaves the bytes alone when there is none.
 *
 * # Safety
 * `mii` must point to 96 writable bytes.
 */
bool nl_account_mii(uint8_t *mii);

/**
 * Runs at the start of the game's end-of-frame routine.
 *
 * # Safety
 * `cpu` must be the runtime's `CPUContext` and `memory` its `GuestMemory`,
 * neither in other use.
 */
void nl_native_frame_tick(void *cpu, NlMemory *memory);

/**
 * Runs when the game's GamePad read returns, before the game looks at what
 * it got.
 *
 * # Safety
 * As for `nl_native_frame_tick`.
 */
void nl_native_gamepad_read(void *cpu, NlMemory *memory);

/**
 * Runs when the game's Wii Remote read returns, before the game looks at
 * what it got.
 *
 * # Safety
 * As for `nl_native_frame_tick`.
 */
void nl_native_remote_read(void *cpu, NlMemory *memory);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
