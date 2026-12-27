/* Written by cbindgen from nl-gx2/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef struct NlGx2Scalar_13 {
  bool valid;
  uint32_t args[13];
} NlGx2Scalar_13;

typedef struct NlGx2Scalar_6 {
  bool valid;
  uint32_t args[6];
} NlGx2Scalar_6;

typedef struct NlGx2Scalar_9 {
  bool valid;
  uint32_t args[9];
} NlGx2Scalar_9;

typedef struct NlGx2Scalar_5 {
  bool valid;
  uint32_t args[5];
} NlGx2Scalar_5;

typedef struct NlGx2Scalar_7 {
  bool valid;
  uint32_t args[7];
} NlGx2Scalar_7;

typedef struct NlGx2UniformBlock {
  bool valid;
  uint32_t address;
  uint32_t size;
} NlGx2UniformBlock;

typedef struct NlGx2Scalar_4 {
  bool valid;
  uint32_t args[4];
} NlGx2Scalar_4;

typedef struct NlGx2Scalar_8 {
  bool valid;
  uint32_t args[8];
} NlGx2Scalar_8;

typedef struct NlGx2Scalar_2 {
  bool valid;
  uint32_t args[2];
} NlGx2Scalar_2;

typedef struct NlGx2Scalar_3 {
  bool valid;
  uint32_t args[3];
} NlGx2Scalar_3;

typedef struct NlGx2Scalar_1 {
  bool valid;
  uint32_t args[1];
} NlGx2Scalar_1;

typedef struct NlGx2ScanBuffer {
  bool valid;
  uint32_t address;
  uint32_t size;
  uint32_t mode;
  uint32_t format;
  uint32_t buffering;
  uint32_t width;
  uint32_t height;
  uint32_t pitch;
} NlGx2ScanBuffer;

/**
 * A display list set aside while another is recorded inside it.
 */
typedef struct NlGx2DisplayList {
  uint32_t address;
  uint32_t capacity;
  uint32_t size;
  bool profiling;
} NlGx2DisplayList;

/**
 * What one core is recording.
 */
typedef struct NlGx2DisplayListContext {
  bool active;
  uint32_t address;
  uint32_t capacity;
  uint32_t size;
  bool profiling;
  struct NlGx2DisplayList stack[4];
  uint32_t depth;
} NlGx2DisplayListContext;

typedef struct NlGx2AttribBuffer {
  bool valid;
  uint32_t address;
  uint32_t size;
  uint32_t stride;
} NlGx2AttribBuffer;

typedef struct NlGx2Draw {
  bool valid;
  bool indexed;
  uint32_t mode;
  uint32_t count;
  uint32_t index_type;
  uint32_t indices;
  uint32_t offset;
  uint32_t instances;
} NlGx2Draw;

typedef struct NlGx2Invalidate {
  bool valid;
  uint32_t count;
  uint32_t mode;
  uint32_t buffer;
  uint32_t size;
  uint32_t aligned_size;
} NlGx2Invalidate;

typedef struct NlGx2State {
  bool initialized;
  uint32_t main_core_id;
  uint32_t command_buffer_base;
  uint32_t command_buffer_size;
  uint32_t app_io_stack_base;
  uint32_t app_io_stack_size;
  uint32_t argc;
  uint32_t argv;
  uint32_t profile_mode;
  uint32_t toss_stage;
  bool events_initialized;
  bool flip_callback_installed;
  bool command_buffer_pool_initialized;
  bool default_state_initialized;
  uint32_t flush_count;
  struct NlGx2Scalar_13 depth_stencil;
  struct NlGx2Scalar_6 stencil_mask;
  struct NlGx2Scalar_9 polygon_control;
  /**
   * Register values: front scale and offset, the same for the back, clamp.
   */
  struct NlGx2Scalar_5 polygon_offset;
  struct NlGx2Scalar_7 shader_mode;
  bool vertex_uniforms_valid;
  bool pixel_uniforms_valid;
  uint32_t vertex_uniform_registers[1024];
  uint32_t pixel_uniform_registers[1024];
  struct NlGx2UniformBlock vertex_uniform_blocks[16];
  struct NlGx2UniformBlock pixel_uniform_blocks[16];
  struct NlGx2Scalar_4 color_control;
  struct NlGx2Scalar_8 blend_controls[8];
  struct NlGx2Scalar_2 color_buffers[8];
  uint32_t depth_buffer_address;
  struct NlGx2Scalar_5 last_color_clear;
  uint64_t color_clear_count;
  struct NlGx2Scalar_4 last_depth_stencil_clear;
  uint64_t depth_stencil_clear_count;
  /**
   * Source surface, level, slice, then the destination's.
   */
  struct NlGx2Scalar_6 last_surface_copy;
  struct NlGx2Scalar_4 blend_constant;
  struct NlGx2Scalar_3 alpha_test;
  struct NlGx2Scalar_8 target_channel_masks;
  struct NlGx2Scalar_2 alpha_to_mask;
  struct NlGx2Scalar_2 context_setup;
  struct NlGx2Scalar_6 viewport;
  struct NlGx2Scalar_4 scissor;
  struct NlGx2Scalar_1 primitive_restart_index;
  struct NlGx2Scalar_1 tv_gamma;
  struct NlGx2Scalar_1 drc_gamma;
  struct NlGx2Scalar_4 conditional_render;
  uint32_t context_state_address;
  struct NlGx2ScanBuffer tv_scan_buffer;
  struct NlGx2ScanBuffer drc_scan_buffer;
  bool tv_enabled;
  bool drc_enabled;
  struct NlGx2Scalar_2 last_scan_copy;
  uint64_t scan_copy_count;
  struct NlGx2Scalar_2 tv_scale;
  struct NlGx2Scalar_2 drc_scale;
  uint32_t swap_interval;
  uint64_t vsync_wait_count;
  uint32_t swap_count;
  uint32_t flip_count;
  uint64_t last_flip;
  uint64_t last_vsync;
  struct NlGx2DisplayListContext display_lists[3];
  uint32_t vertex_shader_address;
  uint32_t pixel_shader_address;
  uint32_t fetch_shader_address;
  uint32_t pixel_texture_addresses[32];
  uint32_t vertex_texture_addresses[32];
  struct NlGx2AttribBuffer attribute_buffers[16];
  uint64_t draw_count;
  struct NlGx2Draw last_draw;
  uint32_t pixel_sampler_addresses[18];
  uint32_t vertex_sampler_addresses[18];
  struct NlGx2Invalidate last_invalidate;
} NlGx2State;

/**
 * Runs one recorded command: eight general and eight floating-point argument
 * registers, and the stack pointer unless that is zero. Returns false to stop
 * the replay.
 */
typedef bool (*NlGx2Replay)(void *context,
                            uint32_t command,
                            const uint32_t *gpr,
                            const uint64_t *fpr,
                            uint32_t stack_pointer);

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * # Safety
 * `symbol` must be null or valid UTF-8 for its length.
 */
bool nl_gx2_is_gpu_command(NlText symbol);

/**
 * Must be given back to `nl_gx2_free`.
 */
struct NlGx2 *nl_gx2_new(void);

/**
 * # Safety
 * `gx2` must come from `nl_gx2_new` and not be used again.
 */
void nl_gx2_free(struct NlGx2 *gx2);

/**
 * The calls of `gx2`.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`.
 */
NlLibrary *nl_gx2_library(const struct NlGx2 *gx2);

/**
 * Where the state stays while `gx2` lives. It changes only inside calls, and
 * must not be read while one is changing it.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`.
 */
const struct NlGx2State *nl_gx2_state(const struct NlGx2 *gx2);

/**
 * Sets what is run for each event, or nothing if `hook` is null. With
 * `gpu_surfaces` the guest memory of colour, depth and scan buffers is left
 * alone.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`; `hook` must be null or readable.
 */
void nl_gx2_set_events(const struct NlGx2 *gx2, const NlHook *hook, bool gpu_surfaces);

/**
 * The texture descriptors bound to a stage, one after another.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`.
 */
const uint8_t *nl_gx2_texture_bytes(const struct NlGx2 *gx2, bool pixel);

/**
 * The sampler descriptors bound to a stage, one after another.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`.
 */
const uint8_t *nl_gx2_sampler_bytes(const struct NlGx2 *gx2, bool pixel);

/**
 * Takes the oldest range the title has invalidated. Returns false if there is
 * none.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`; `address` and `size` must be writable.
 */
bool nl_gx2_take_invalidate(const struct NlGx2 *gx2, uint32_t *address, uint32_t *size);

/**
 * Copies the picture of screen `target` into `output`.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`, the callbacks of `console` must accept
 * its `context`, `output` must be writable for `length` bytes and `copied`
 * writable.
 */
bool nl_gx2_copy_scan_buffer(const struct NlGx2 *gx2,
                             const NlConsole *console,
                             uint32_t target,
                             uint8_t *output,
                             size_t length,
                             bool *copied);

/**
 * Makes `symbol` a command that display lists can hold, and returns its
 * number, which is never zero.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`; `symbol` must be valid text.
 */
uint32_t nl_gx2_register_command(const struct NlGx2 *gx2, NlText symbol);

/**
 * Adds command `command` to the list that `core` is recording, and sets
 * `recorded` if there is one.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`, `command` from
 * `nl_gx2_register_command`, `core` be below 3, and the callbacks of
 * `console` accept its `context`. `gpr` must hold 32 registers, `fpr` 32
 * pairs, and `recorded` be writable.
 */
bool nl_gx2_record(const struct NlGx2 *gx2,
                   const NlConsole *console,
                   uint32_t core,
                   uint32_t command,
                   const uint32_t *gpr,
                   const uint64_t *fpr,
                   uint32_t pc,
                   uint32_t lr,
                   bool *recorded);

/**
 * Replays the display lists at `address` that cover `size` bytes.
 *
 * # Safety
 * `gx2` must come from `nl_gx2_new`, the callbacks of `console` must accept
 * its `context`, and `replay` must accept `context`.
 */
bool nl_gx2_call_display_list(const struct NlGx2 *gx2,
                              const NlConsole *console,
                              uint32_t address,
                              uint32_t size,
                              void *context,
                              NlGx2Replay replay);

/**
 * Copies one slice of a surface to another. Both arrays name the surface
 * structure, the level and the slice.
 *
 * # Safety
 * The callbacks of `console` must accept its `context`; `source` and
 * `destination` must each hold three words.
 */
bool nl_gx2_copy_surface(const NlConsole *console,
                         const uint32_t *source,
                         const uint32_t *destination);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
