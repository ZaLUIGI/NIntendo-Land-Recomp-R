/* Written by cbindgen from nl-gx2/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef enum NlPayloadKind {
  NL_PAYLOAD_KIND_NONE,
  NL_PAYLOAD_KIND_STRUCT,
  NL_PAYLOAD_KIND_INDEXED_DRAW,
  NL_PAYLOAD_KIND_UNIFORM_REG,
} NlPayloadKind;

typedef struct NlScanTarget {
  bool valid;
  uint32_t address;
  uint32_t size;
  uint32_t width;
  uint32_t height;
  uint32_t pitch;
} NlScanTarget;

typedef struct NlGx2InitParams {
  uint32_t command_buffer_base;
  uint32_t command_buffer_size;
  uint32_t app_io_stack_base;
  uint32_t app_io_stack_size;
  uint32_t argc;
  uint32_t argv;
  uint32_t profile_mode;
  uint32_t toss_stage;
} NlGx2InitParams;

/**
 * Callback invoked for each replayed command. Returning false stops replay
 * with the fault already captured on the caller side.
 */
typedef bool (*ReplayDispatch)(void *context,
                               uint32_t command,
                               const uint32_t *gpr,
                               const uint64_t *fpr,
                               uint32_t stack_pointer,
                               uint32_t data_address);

typedef struct NlDefaultState {
  uint32_t depth_stencil[13];
  uint32_t stencil_mask[6];
  uint32_t polygon_control[9];
  uint32_t color_control[4];
  uint32_t blend_controls[8][8];
  uint32_t blend_constant[4];
  uint32_t alpha_test[3];
  uint32_t target_channel_masks[8];
  uint32_t alpha_to_mask[2];
  uint32_t primitive_restart_index;
} NlDefaultState;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * # Safety
 * `symbol` must be null or valid UTF-8 for its length.
 */
bool nl_gx2_is_gpu_command(NlText symbol);

/**
 * # Safety
 * `symbol` must be null or valid UTF-8 for its length.
 */
uint32_t nl_gx2_command_struct_size(NlText symbol);

/**
 * # Safety
 * `out` must be writable for 3 words.
 */
void nl_gx2_decode_alpha_test_reg(uint32_t control, uint32_t reference, uint32_t *out);

/**
 * # Safety
 * `out` must be writable for 8 words.
 */
void nl_gx2_decode_blend_control_reg(uint32_t target, uint32_t value, uint32_t *out);

/**
 * # Safety
 * `out` must be writable for 4 words.
 */
void nl_gx2_decode_color_control_reg(uint32_t value, uint32_t *out);

/**
 * # Safety
 * `out` must be writable for 13 words.
 */
void nl_gx2_decode_depth_control_reg(uint32_t value, uint32_t *out);

/**
 * # Safety
 * `out` must be writable for 9 words.
 */
void nl_gx2_decode_polygon_control_reg(uint32_t value, uint32_t *out);

uint32_t nl_gx2_calc_fetch_shader_size(uint32_t attribs);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_fetch_shader(NlConsole *console,
                              uint32_t fetch_shader,
                              uint32_t buffer,
                              uint32_t attrib_count,
                              uint32_t attribs,
                              uint32_t shader_type,
                              uint32_t tess_mode);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler(NlConsole *console,
                         uint32_t sampler,
                         uint32_t clamp_mode,
                         uint32_t min_mag_filter);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_clamping(NlConsole *console,
                                  uint32_t sampler,
                                  uint32_t clamp_x,
                                  uint32_t clamp_y,
                                  uint32_t clamp_z);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_xy_filter(NlConsole *console,
                                   uint32_t sampler,
                                   uint32_t filter_mag,
                                   uint32_t filter_min,
                                   uint32_t max_aniso);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_zm_filter(NlConsole *console,
                                   uint32_t sampler,
                                   uint32_t filter_z,
                                   uint32_t filter_mip);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_lod(NlConsole *console,
                             uint32_t sampler,
                             double lod_min,
                             double lod_max,
                             double lod_bias);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_depth_compare(NlConsole *console,
                                       uint32_t sampler,
                                       uint32_t depth_compare);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_sampler_border_type(NlConsole *console, uint32_t sampler, uint32_t border_type);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_texture_regs(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` and `scan` must be valid; `present` must be writable.
 */
bool nl_gx2_describe_last_frame(NlConsole *console,
                                uint32_t texture,
                                const struct NlScanTarget *scan,
                                bool *present);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_calc_surface_size_and_alignment(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_calc_depth_buffer_hiz_info(NlConsole *console,
                                       uint32_t depth_buffer,
                                       uint32_t out_size,
                                       uint32_t out_alignment);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_depth_buffer_regs(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_color_buffer_regs(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` must be valid; `color` holds four float bit patterns.
 */
bool nl_gx2_clear_color_surface(NlConsole *console, uint32_t descriptor, const uint32_t *color);

/**
 * # Safety
 * `console` and `scan` must be valid.
 */
bool nl_gx2_copy_color_buffer_to_scan(NlConsole *console,
                                      uint32_t descriptor,
                                      const struct NlScanTarget *scan);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_get_context_state_display_list(NlConsole *console,
                                           uint32_t state,
                                           uint32_t out_display_list,
                                           uint32_t out_size);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_setup_context_state_ex(NlConsole *console, uint32_t address, uint32_t flags);

/**
 * # Safety
 * `console` must be valid and `out` writable.
 */
bool nl_gx2_parse_init(NlConsole *console, uint32_t attributes, struct NlGx2InitParams *out);

struct DisplayLists *nl_gx2_display_lists_new(void);

/**
 * # Safety
 * `lists` must come from `nl_gx2_display_lists_new` and not be used again.
 */
void nl_gx2_display_lists_free(struct DisplayLists *lists);

/**
 * # Safety
 * `lists` must be valid and `core` in `0..3`.
 */
void nl_gx2_display_lists_begin(struct DisplayLists *lists, uint32_t core, bool nested);

/**
 * # Safety
 * `lists` and `console` must be valid, `core` in `0..3`, `gpr` readable for
 * 8 words, `fpr` readable for 8 words.
 */
bool nl_gx2_display_lists_record(struct DisplayLists *lists,
                                 NlConsole *console,
                                 uint32_t core,
                                 uint32_t command,
                                 const uint32_t *gpr,
                                 const uint64_t *fpr,
                                 uint32_t stack_base,
                                 uint8_t stack_words,
                                 enum NlPayloadKind payload_kind,
                                 uint32_t payload_bytes);

/**
 * # Safety
 * `lists` must be valid and `core` in `0..3`.
 */
uint32_t nl_gx2_display_lists_end(struct DisplayLists *lists,
                                  uint32_t core,
                                  uint32_t address,
                                  uint32_t size,
                                  bool pop);

/**
 * # Safety
 * `lists` and `console` must be valid, and `dispatch` safe for `context`.
 */
bool nl_gx2_display_lists_call(struct DisplayLists *lists,
                               NlConsole *console,
                               uint32_t address,
                               uint32_t size,
                               void *context,
                               ReplayDispatch dispatch);

struct StageBindings *nl_gx2_bindings_new(void);

/**
 * # Safety
 * `bindings` must be null or returned by `nl_gx2_bindings_new`.
 */
void nl_gx2_bindings_free(struct StageBindings *bindings);

/**
 * # Safety
 * `bindings` must be valid.
 */
void nl_gx2_bindings_clear(struct StageBindings *bindings);

/**
 * # Safety
 * `bindings` must be valid.
 */
void nl_gx2_bindings_reset_current(struct StageBindings *bindings);

/**
 * # Safety
 * `bindings` must be valid.
 */
void nl_gx2_bindings_save_context(struct StageBindings *bindings, uint32_t context);

/**
 * # Safety
 * `bindings` must be valid.
 */
bool nl_gx2_bindings_load_context(struct StageBindings *bindings, uint32_t context);

/**
 * # Safety
 * `bindings` and `console` must be valid, `unit < 32`.
 */
bool nl_gx2_bindings_set_texture(struct StageBindings *bindings,
                                 const NlConsole *console,
                                 bool pixel,
                                 uint32_t unit,
                                 uint32_t descriptor);

/**
 * # Safety
 * `bindings` and `console` must be valid, `unit < 18`.
 */
bool nl_gx2_bindings_set_sampler(struct StageBindings *bindings,
                                 const NlConsole *console,
                                 bool pixel,
                                 uint32_t unit,
                                 uint32_t descriptor);

/**
 * # Safety
 * `bindings` must be valid.
 */
const uint8_t *nl_gx2_bindings_texture_bytes(const struct StageBindings *bindings, bool pixel);

/**
 * # Safety
 * `bindings` must be valid.
 */
const uint8_t *nl_gx2_bindings_sampler_bytes(const struct StageBindings *bindings, bool pixel);

/**
 * # Safety
 * `out` must be writable.
 */
void nl_gx2_default_state(struct NlDefaultState *out);

/**
 * # Safety
 * `console` must be valid and `registers` writable for 1024 words.
 */
bool nl_gx2_set_uniform_registers(NlConsole *console,
                                  uint32_t offset,
                                  uint32_t count,
                                  uint32_t data,
                                  uint32_t *registers);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_uniform_block(NlConsole *console,
                                   uint32_t index,
                                   uint32_t size,
                                   uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_attrib_buffer(NlConsole *console,
                                   uint32_t index,
                                   uint32_t size,
                                   uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_indexed_draw(NlConsole *console,
                                  uint32_t count,
                                  uint32_t index_type,
                                  uint32_t indices);

/**
 * # Safety
 * `console` must be valid; `active` and `aligned_size` must be writable.
 */
bool nl_gx2_validate_invalidate(NlConsole *console,
                                uint32_t mode,
                                uint32_t buffer,
                                uint32_t size,
                                bool *active,
                                uint32_t *aligned_size);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_calc_color_buffer_aux_info(NlConsole *console,
                                       uint32_t buffer,
                                       uint32_t out_size,
                                       uint32_t out_align);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_set_surface_swizzle(NlConsole *console, uint32_t surface, uint32_t swizzle);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_init_depth_buffer_hiz_enable(NlConsole *console, uint32_t buffer, bool enable);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_set_clear_depth_stencil(NlConsole *console,
                                    uint32_t buffer,
                                    uint32_t depth_bits,
                                    uint32_t stencil);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_mark_color_buffer_copied(NlConsole *console, uint32_t descriptor);

/**
 * # Safety
 * `console` must be valid; `out` must be writable.
 */
bool nl_gx2_shader_gprs(const NlConsole *console, uint32_t shader, uint32_t *out);

/**
 * # Safety
 * `console` must be valid; `out` must be writable.
 */
bool nl_gx2_shader_stack_entries(const NlConsole *console, uint32_t shader, uint32_t *out);

/**
 * # Safety
 * `console` and `scan` must be valid; `output` must be writable for `len`
 * bytes and `copied` must be writable.
 */
bool nl_gx2_copy_scan_buffer(const NlConsole *console,
                             const struct NlScanTarget *scan,
                             uint8_t *output,
                             size_t len,
                             bool *copied);

uint32_t nl_gx2_gpu_version(void);

uint32_t nl_gx2_calc_gs_ring_buffer_size(uint32_t ring_item_size);

/**
 * # Safety
 * `console` and `out` must be valid.
 */
bool nl_gx2_calc_fetch_shader_size_ex(NlConsole *console,
                                      uint32_t attribs,
                                      uint32_t shader_type,
                                      uint32_t *out);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_shader_struct(NlConsole *console, uint32_t kind, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_sampler_binding(NlConsole *console,
                                     bool pixel,
                                     uint32_t id,
                                     uint32_t descriptor);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_blend_target(NlConsole *console, uint32_t target);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_render_target(NlConsole *console, uint32_t target, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_depth_buffer(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_scan_target(NlConsole *console, uint32_t target);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_validate_context_state(NlConsole *console, uint32_t address);

/**
 * # Safety
 * `console` must be valid.
 */
bool nl_gx2_write_scan_size_outputs(NlConsole *console,
                                    uint32_t out_size,
                                    uint32_t out_alignment,
                                    uint32_t size,
                                    uint32_t alignment);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
