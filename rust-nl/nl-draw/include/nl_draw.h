/* Written by cbindgen from nl-draw/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"
#include "nl_render.h"
#include "nl_surface.h"

typedef struct Drawer Drawer;

/**
 * What a draw works with. `note` hears of everything that was left out.
 */
typedef struct NlDrawHost {
  struct Drawer *drawer;
  Renderer *renderer;
  const NlConsole *console;
  void *context;
  void (*note)(void*, NlText);
} NlDrawHost;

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

typedef struct NlVertexSlot {
  uint32_t slot;
  uint32_t semantic;
} NlVertexSlot;

typedef struct NlSamplerUse {
  uint32_t unit;
  /**
   * Numbered as in `NlTextureKey`.
   */
  uint8_t kind;
} NlSamplerUse;

/**
 * A translated shader and what it reads and writes.
 */
typedef struct NlStageShader {
  NlSpirv code;
  uint8_t id[16];
  const struct NlVertexSlot *inputs;
  size_t input_count;
  const struct NlSamplerUse *samplers;
  size_t sampler_count;
  const uint32_t *blocks;
  size_t block_count;
  const uint32_t *outputs;
  size_t output_count;
} NlStageShader;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

struct Drawer *nl_drawer_create(void);

/**
 * # Safety
 * `drawer` must come from nl_drawer_create and not be used again.
 */
void nl_drawer_destroy(struct Drawer *drawer);

/**
 * Returns whether anything was drawn. `pixel` is null for a draw that has no
 * pixel shader.
 *
 * # Safety
 * Everything in `host` must be valid, and the other pointers as the fields
 * of what they point to say.
 */
bool nl_drawer_draw(const struct NlDrawHost *host,
                    const struct NlDrawState *state,
                    const struct NlStageShader *vertex,
                    const struct NlStageShader *pixel);

/**
 * The texture that shows one level and slice of a surface, whether it was
 * drawn or filled by the game. Zero when there is none.
 *
 * # Safety
 * Everything in `host` must be valid and `surface` readable.
 */
uint64_t nl_drawer_texture(const struct NlDrawHost *host,
                           const NlSurface *surface,
                           uint32_t mip,
                           uint32_t slice);

/**
 * One level and slice of a surface as a target of the renderer.
 *
 * # Safety
 * `surface` must be readable.
 */
NlImage nl_surface_image(const NlSurface *surface, uint32_t mip, uint32_t slice);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
