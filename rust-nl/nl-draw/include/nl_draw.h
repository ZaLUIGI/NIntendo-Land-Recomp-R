/* Written by cbindgen from nl-draw/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"
typedef struct NlGx2 NlGx2;

/**
 * The display of a title, or why it could not be had.
 */
typedef struct NlBridge NlBridge;

/**
 * Where the sound of the title comes from. The runtime makes its frames, so
 * they are asked for through it.
 */
typedef struct NlSoundSource {
  void *context;
  /**
   * Makes one more frame. False leaves why in `reason`.
   */
  bool (*queue_frame)(void *context, NlText *reason);
  /**
   * Writes the oldest frame not yet taken to `samples`, if there is one.
   */
  bool (*take_frame)(void *context, int16_t *samples);
  size_t frame_samples;
  /**
   * Sample pairs a second.
   */
  uint32_t rate;
} NlSoundSource;

typedef struct NlBridgeConfig {
  /**
   * UTF-8 path of the translated shaders.
   */
  NlText shader_pack;
  /**
   * UTF-8 folder of the title, whose metadata names the windows.
   */
  NlText title_root;
  NlText program_name;
  bool windows;
  bool debug;
  /**
   * The GLSL of the renderer's own shaders.
   */
  NlText swizzle_vertex;
  NlText swizzle_fragment;
  NlText block_fragment;
  NlText empty_fragment;
  /**
   * Used only with windows.
   */
  struct NlSoundSource sound;
} NlBridgeConfig;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Makes the display and has it told of the events of `gx2`, in place of
 * whoever was. Check `nl_bridge_failure` before anything else.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`, and `config` and what it points to be
 * valid. The sound functions must be callable until the bridge is destroyed.
 */
struct NlBridge *nl_bridge_create(const NlGx2 *gx2, const struct NlBridgeConfig *config);

/**
 * Empty text if the bridge was made.
 *
 * # Safety
 * `bridge` must come from `nl_bridge_create`.
 */
NlText nl_bridge_failure(const struct NlBridge *bridge);

/**
 * Whoever is told of the events then, nobody is afterwards.
 *
 * # Safety
 * `bridge` must come from `nl_bridge_create` and not be used again.
 */
void nl_bridge_destroy(struct NlBridge *bridge);

/**
 * Plays the sound that is due and handles the windows. False once a window
 * has been asked to close. After a failed sound frame the windows are left
 * for the next call.
 *
 * # Safety
 * `bridge` must come from `nl_bridge_create` and have no failure.
 */
bool nl_bridge_pump_events(struct NlBridge *bridge);

/**
 * Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
 * console's own layout.
 *
 * # Safety
 * As for `nl_bridge_pump_events`; `sample` must be writable for 0xAC bytes.
 */
void nl_bridge_read_gamepad(struct NlBridge *bridge, uint8_t *sample);

/**
 * Screen 0 is the TV, 1 the GamePad. False while nothing has been shown there.
 *
 * # Safety
 * As for `nl_bridge_pump_events`; `width` and `height` must be writable.
 */
bool nl_bridge_screen_size(struct NlBridge *bridge,
                           uint32_t screen,
                           uint32_t *width,
                           uint32_t *height);

/**
 * RGBA rows from the top; `length` is at least width * height * 4.
 *
 * # Safety
 * As for `nl_bridge_pump_events`; `out` must be writable for `length` bytes.
 */
bool nl_bridge_read_screen(struct NlBridge *bridge, uint32_t screen, uint8_t *out, size_t length);

/**
 * Frames shown so far.
 *
 * # Safety
 * As for `nl_bridge_pump_events`.
 */
uint64_t nl_bridge_frame_count(struct NlBridge *bridge);

/**
 * Frames, draws and what was skipped, one line each. The text lasts until
 * the next call.
 *
 * # Safety
 * As for `nl_bridge_pump_events`.
 */
NlText nl_bridge_summary(struct NlBridge *bridge);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
