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

typedef enum NlScanError {
  NL_SCAN_ERROR_MODE,
  NL_SCAN_ERROR_FORMAT,
  NL_SCAN_ERROR_BUFFERING,
} NlScanError;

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

typedef struct NlScanBuffer {
  uint32_t width;
  uint32_t height;
  uint32_t size;
  uint32_t alignment;
} NlScanBuffer;

typedef struct NlSurface {
  struct NlSurfaceShape description;
  uint32_t pitch;
  uint32_t image_size;
  uint32_t image_address;
  uint32_t mip_size;
  uint32_t mip_address;
} NlSurface;

/**
 * Why something failed, as text that ends with a zero.
 */
typedef struct NlReason {
  char text[128];
} NlReason;

/**
 * One mip level as the addressing sees it. An element is a pixel, or a 4x4
 * block of a compressed format.
 */
typedef struct NlTiling {
  uint32_t tile_mode;
  uint32_t bits;
  /**
   * Laid out size in elements.
   */
  uint32_t pitch;
  uint32_t height;
  /**
   * Depth buffers order the pixels of a tile in their own way.
   */
  bool depth_order;
  uint32_t pipe_swizzle;
  uint32_t bank_swizzle;
} NlTiling;

/**
 * One slice of one level, and where its bytes are.
 */
typedef struct NlSurfaceSlice {
  /**
   * Size in elements.
   */
  uint32_t columns;
  uint32_t rows;
  uint32_t slice;
  uint32_t address;
  uint32_t size;
  struct NlTiling tiling;
} NlSurfaceSlice;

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

/**
 * # Safety
 * `buffer` and `error` must be writable.
 */
bool nl_tv_scan_buffer(uint32_t mode,
                       uint32_t format,
                       uint32_t buffers,
                       struct NlScanBuffer *buffer,
                       enum NlScanError *error);

/**
 * # Safety
 * `buffer` and `error` must be writable.
 */
bool nl_gamepad_scan_buffer(uint32_t mode,
                            uint32_t format,
                            uint32_t buffers,
                            struct NlScanBuffer *buffer,
                            enum NlScanError *error);

/**
 * Reads the 0x74 bytes of a surface structure.
 *
 * # Safety
 * `structure` must have 0x74 readable bytes, `surface` and `reason` must be
 * writable.
 */
bool nl_surface_read(const uint8_t *structure, struct NlSurface *surface, struct NlReason *reason);

/**
 * Where the bytes of the mip levels start.
 *
 * # Safety
 * `surface` must be readable.
 */
uint32_t nl_surface_mip_data(const struct NlSurface *surface);

/**
 * # Safety
 * `surface` must be readable, `view` and `reason` writable.
 */
bool nl_surface_slice(const struct NlSurface *surface,
                      uint32_t level,
                      uint32_t slice,
                      struct NlSurfaceSlice *view,
                      struct NlReason *reason);

/**
 * Copies between two slices whose elements have the same size.
 *
 * # Safety
 * `input` and `output` must have as many bytes as their slices say, and must
 * not overlap.
 */
bool nl_surface_copy(const struct NlSurfaceSlice *from,
                     const uint8_t *input,
                     const struct NlSurfaceSlice *to,
                     uint8_t *output,
                     struct NlReason *reason);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
