/* Written by cbindgen from nl-shader/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef struct NlVertexInput {
  uint32_t semantic;
  uint32_t buffer;
  /**
   * Within the vertex.
   */
  uint32_t offset;
  uint32_t data_format;
  /**
   * Normalised, integer or scaled.
   */
  uint32_t num_format;
  bool is_signed;
  /**
   * Component for each channel; 4 is zero, 5 is one.
   */
  uint32_t select[4];
  /**
   * Bytes swapped together: none, pairs or fours.
   */
  uint32_t endian;
  bool per_instance;
  /**
   * Instances that share one element.
   */
  uint32_t step_rate;
} NlVertexInput;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Reads the attributes of a fetch shader and returns how many there are, or
 * zero with the reason.
 *
 * # Safety
 * `program` must have `length` readable bytes, `inputs` room for `capacity`
 * attributes and `reason` must be writable.
 */
size_t nl_fetch_shader_inputs(const uint8_t *program,
                              size_t length,
                              struct NlVertexInput *inputs,
                              size_t capacity,
                              NlReason *reason);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
