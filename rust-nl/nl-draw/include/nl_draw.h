/* Written by cbindgen from nl-draw/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"
#include "nl_render.h"

typedef struct Display Display;

typedef struct NlDisplayConfig {
  /**
   * UTF-8 path of the translated shaders.
   */
  const uint8_t *shader_pack;
  size_t shader_pack_length;
  NlRenderConfig render;
} NlDisplayConfig;

/**
 * Of no size when the game set none, so everything in it reads as zero.
 */
typedef struct NlAttributeBuffer {
  uint32_t address;
  uint32_t size;
  uint32_t stride;
} NlAttributeBuffer;

typedef struct NlUniformBlock {
  bool valid;
  uint32_t address;
  uint32_t size;
} NlUniformBlock;

/**
 * What the game set for one shader stage.
 */
typedef struct NlStageState {
  /**
   * 1024 words.
   */
  const uint32_t *registers;
  /**
   * Addresses for 32 units.
   */
  const uint32_t *textures;
  /**
   * Addresses for 18 units.
   */
  const uint32_t *samplers;
  /**
   * Optional bind-time snapshots: 32 * 0x9C bytes, or null to read guest RAM.
   */
  const uint8_t *texture_bytes;
  /**
   * Optional bind-time snapshots: 18 * 0x0C bytes, or null to read guest RAM.
   */
  const uint8_t *sampler_bytes;
  struct NlUniformBlock blocks[16];
} NlStageState;

typedef struct NlDrawState {
  uint32_t primitive;
  uint32_t count;
  bool indexed;
  uint32_t index_type;
  uint32_t indices;
  uint32_t base_vertex;
  uint32_t instances;
  uint32_t fetch_shader;
  uint32_t depth_buffer;
  /**
   * GX2SetPrimitiveRestartIndex, 1 word.
   */
  const uint32_t *restart_index;
  /**
   * GX2SetDepthStencilControl, 13 words.
   */
  const uint32_t *depth_stencil;
  /**
   * GX2SetStencilMask, 6 words.
   */
  const uint32_t *stencil_mask;
  /**
   * GX2SetPolygonControl, 8 words.
   */
  const uint32_t *polygon_control;
  /**
   * Front scale and offset, the same for the back, clamp. Never null.
   */
  const uint32_t *polygon_offset;
  /**
   * GX2SetColorControl, 4 words.
   */
  const uint32_t *color_control;
  /**
   * GX2SetBlendControl of each target, 8 words.
   */
  const uint32_t *blend_controls[8];
  /**
   * Address of each GX2ColorBuffer, 1 word.
   */
  const uint32_t *color_buffers[8];
  /**
   * GX2SetTargetChannelMasks, 8 words.
   */
  const uint32_t *channel_masks;
  /**
   * GX2SetBlendConstantColor, 4 words.
   */
  const uint32_t *blend_constant;
  /**
   * GX2SetAlphaTest, 3 words.
   */
  const uint32_t *alpha_test;
  /**
   * GX2SetViewport, 6 words.
   */
  const uint32_t *viewport;
  /**
   * GX2SetScissor, 4 words.
   */
  const uint32_t *scissor;
  struct NlAttributeBuffer attribute_buffers[16];
  struct NlStageState vertex;
  struct NlStageState pixel;
} NlDrawState;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Null on failure, with the reason in `error`.
 *
 * # Safety
 * `config` and everything it points to must be valid, and `error` writable
 * for `capacity` bytes.
 */
struct Display *nl_display_create(const struct NlDisplayConfig *config,
                                  uint8_t *error,
                                  size_t capacity);

/**
 * # Safety
 * `display` must come from nl_display_create and not be used again.
 */
void nl_display_destroy(struct Display *display);

/**
 * A shader address of zero means the game set none.
 *
 * # Safety
 * `display` and `console` must be valid, and the pointers in `state` as its
 * fields say.
 */
void nl_display_draw(struct Display *display,
                     const NlConsole *console,
                     const struct NlDrawState *state,
                     uint32_t vertex_shader,
                     uint32_t pixel_shader);

/**
 * # Safety
 * `display` and `console` must be valid; `args` holds the five words of
 * GX2ClearColor.
 */
void nl_display_clear_color(struct Display *display,
                            const NlConsole *console,
                            const uint32_t *args);

/**
 * # Safety
 * `display` and `console` must be valid; `args` holds the four words of
 * GX2ClearDepthStencilEx.
 */
void nl_display_clear_depth(struct Display *display,
                            const NlConsole *console,
                            const uint32_t *args);

/**
 * # Safety
 * `display` and `console` must be valid; `args` holds the six words of
 * GX2CopySurface.
 */
void nl_display_copy_surface(struct Display *display,
                             const NlConsole *console,
                             const uint32_t *args);

/**
 * Screen 0 is the TV, 1 the GamePad; the size is its scan buffer's.
 *
 * # Safety
 * `display` and `console` must be valid.
 */
void nl_display_scan_out(struct Display *display,
                         const NlConsole *console,
                         uint32_t color_buffer,
                         uint32_t screen,
                         uint32_t width,
                         uint32_t height);

/**
 * # Safety
 * `display` must be valid.
 */
void nl_display_swap(struct Display *display);

/**
 * Counts something the caller had to leave out.
 *
 * # Safety
 * `display` must be valid and `reason` readable.
 */
void nl_display_skip(struct Display *display, NlText reason);

/**
 * The sound frames to make for the time since the last call.
 *
 * # Safety
 * `display` must be valid.
 */
uint32_t nl_display_sound_frames_due(struct Display *display);

/**
 * Queues interleaved stereo taken at `rate` frames a second.
 *
 * # Safety
 * `display` must be valid and `samples` readable for `count` values.
 */
void nl_display_play_audio(struct Display *display,
                           const int16_t *samples,
                           size_t count,
                           uint32_t rate);

/**
 * Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
 * console's own layout.
 *
 * # Safety
 * `display` must be valid and `sample` writable for 0xAC bytes.
 */
void nl_display_read_gamepad(struct Display *display, uint8_t *sample);

/**
 * False once a window has been asked to close.
 *
 * # Safety
 * `display` must be valid.
 */
bool nl_display_pump_events(struct Display *display);

/**
 * False while nothing has been shown on the screen.
 *
 * # Safety
 * The pointers must be valid.
 */
bool nl_display_screen_size(const struct Display *display,
                            uint32_t screen,
                            uint32_t *width,
                            uint32_t *height);

/**
 * RGBA rows from the top; `length` is at least width * height * 4.
 *
 * # Safety
 * `display` must be valid and `out` writable for `length` bytes.
 */
bool nl_display_read_screen(struct Display *display, uint32_t screen, uint8_t *out, size_t length);

/**
 * # Safety
 * `display` must be valid.
 */
uint64_t nl_display_frame_count(const struct Display *display);

/**
 * Frames, draws and what was skipped, one line each. The text lasts until
 * the next call.
 *
 * # Safety
 * `display` must be valid.
 */
NlText nl_display_summary(struct Display *display);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
