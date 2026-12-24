/* Written by cbindgen from nl-ffi/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * What a hook sees of the game: the registers of the thread that reached the
 * hooked address, and its memory through the two callbacks. Registers a hook
 * changes are carried back when it returns.
 */
typedef struct NlGuest {
  uint32_t gpr[32];
  void *memory;
  /**
   * Copies guest memory out; false if the runtime refuses the range.
   */
  bool (*read)(void *memory, uint32_t address, uint8_t *bytes, uint32_t count);
  /**
   * Copies into guest memory; false if the runtime refuses the range.
   */
  bool (*write)(void *memory, uint32_t address, const uint8_t *bytes, uint32_t count);
} NlGuest;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Runs at the start of the game's end-of-frame routine.
 *
 * # Safety
 * `guest` must point to a valid `NlGuest` for the length of the call.
 */
void nl_frame_tick(struct NlGuest *guest);

/**
 * Runs when the game's GamePad read returns, before the game looks at what
 * it got.
 *
 * # Safety
 * `guest` must point to a valid `NlGuest` for the length of the call.
 */
void nl_vpad_hook(struct NlGuest *guest);

/**
 * Writes the player's own Mii, `FFLStoreData`, to `mii`. Returns false and
 * leaves the bytes alone when there is none.
 *
 * # Safety
 * `mii` must point to 96 writable bytes.
 */
bool nl_account_mii(uint8_t *mii);

/**
 * Runs when the game's Wii Remote read returns, before the game looks at
 * what it got.
 *
 * # Safety
 * `guest` must point to a valid `NlGuest` for the length of the call.
 */
void nl_padscore_hook(struct NlGuest *guest);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
