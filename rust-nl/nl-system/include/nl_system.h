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
 * Where the readings of the controllers come from. Every function gets
 * `context`, and those for a remote its number from 0 to 3.
 */
typedef struct NlControllers {
  void *context;
  /**
   * Fills the 172 bytes of a reading, with the held buttons first, or
   * returns false if there is no GamePad.
   */
  bool (*read_gamepad)(void*, uint8_t*);
  bool (*has_remote)(void*, uint32_t);
  /**
   * The same for the 240 bytes of a remote's reading.
   */
  bool (*read_remote)(void*, uint32_t, uint8_t*);
  /**
   * Starts or stops the GamePad motor with `bits` MSB-first steps at 120 Hz.
   */
  void (*set_gamepad_motor)(void*, const uint8_t*, uint8_t);
  /**
   * Starts or stops one Wii Remote's motor.
   */
  void (*set_remote_motor)(void*, uint32_t, bool);
} NlControllers;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * All of the small libraries. `mii` may be null.
 *
 * # Safety
 * `mii` must be safe to call with 96 writable bytes, and the functions of
 * `controllers` with its context and their bytes, for as long as the result is used.
 */
NlLibrary *nl_system_new(NlMiiSource mii, struct NlControllers controllers);

/**
 * Writes the reading of a GamePad that only has buttons held: nothing touches
 * its screen, so both coordinates are marked unusable.
 *
 * # Safety
 * `status` must be writable and as long as a GamePad reading.
 */
void nl_system_held_gamepad(uint32_t buttons, uint8_t *status);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
