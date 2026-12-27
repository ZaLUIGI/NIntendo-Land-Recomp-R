/* Written by cbindgen from nl-surface/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef enum NlLayoutError {
  NL_LAYOUT_ERROR_DIMENSION,
  NL_LAYOUT_ERROR_FORMAT,
  NL_LAYOUT_ERROR_SAMPLES,
  NL_LAYOUT_ERROR_TILE_MODE,
  NL_LAYOUT_ERROR_OVERFLOW,
} NlLayoutError;

/**
 * What a layout is worked out from.
 */
typedef struct NlSurfaceShape {
  uint32_t dim;
  uint32_t width;
  uint32_t height;
  uint32_t depth;
  uint32_t mip_levels;
  uint32_t format;
  uint32_t aa;
  uint32_t usage;
  uint32_t tile_mode;
  uint32_t swizzle;
} NlSurfaceShape;

/**
 * What the console's library writes back into the structure.
 */
typedef struct NlSurfaceLayout {
  uint32_t tile_mode;
  uint32_t swizzle;
  uint32_t image_size;
  uint32_t mip_size;
  uint32_t alignment;
  uint32_t pitch;
  uint32_t mip_levels;
  uint32_t mip_offsets[13];
} NlSurfaceLayout;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Works out a new surface as GX2CalcSurfaceSizeAndAlignment does.
 *
 * # Safety
 * `shape` must be readable, `layout` and `error` writable.
 */
bool nl_surface_layout(const struct NlSurfaceShape *shape,
                       struct NlSurfaceLayout *layout,
                       enum NlLayoutError *error);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
