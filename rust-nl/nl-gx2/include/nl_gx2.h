/* Written by cbindgen from nl-gx2/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef struct NlScanTarget {
  bool valid;
  uint32_t address;
  uint32_t size;
  uint32_t width;
  uint32_t height;
  uint32_t pitch;
} NlScanTarget;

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

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
