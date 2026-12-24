/* Written by cbindgen from nl-render/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_surface.h"

/* The renderer behind the functions; C++ only holds a pointer. */
typedef struct Renderer Renderer;

typedef enum NlTextureState {
  /**
   * The handle can be bound.
   */
  Ready,
  /**
   * Call nl_render_check_texture with the guest bytes.
   */
  NeedBytes,
  /**
   * Call nl_render_upload_texture with the decoded texture.
   */
  NeedData,
} NlTextureState;

/**
 * SPIR-V, borrowed for the length of the call.
 */
typedef struct NlSpirv {
  const uint32_t *words;
  size_t count;
} NlSpirv;

typedef struct NlRenderConfig {
  /**
   * UTF-8 folder of the title, whose metadata names the windows.
   */
  const uint8_t *title_root;
  size_t title_root_length;
  /**
   * UTF-8 name used when the title has no metadata.
   */
  const uint8_t *program_name;
  size_t program_name_length;
  /**
   * Without windows the screens can only be read back.
   */
  bool windows;
  bool debug;
  /**
   * Copies a texture with its channels rearranged.
   */
  struct NlSpirv swizzle_vertex;
  struct NlSpirv swizzle_fragment;
  /**
   * Unpacks BC1 and BC3 blocks the game drew as texels.
   */
  struct NlSpirv block_fragment;
  /**
   * For draws that have no pixel shader.
   */
  struct NlSpirv empty_fragment;
} NlRenderConfig;

typedef struct NlTextureAnswer {
  enum NlTextureState state;
  uint64_t handle;
} NlTextureAnswer;

/**
 * Everything that tells one texture from another, apart from its bytes.
 */
typedef struct NlTextureKey {
  uint32_t image;
  uint32_t mips;
  uint32_t format;
  uint32_t dim;
  uint32_t width;
  uint32_t height;
  uint32_t depth;
  uint32_t pitch;
  uint32_t tile_mode;
  uint32_t tile_swizzle;
  uint32_t first_mip;
  uint32_t mip_count;
  uint32_t first_slice;
  /**
   * Component selects: red, green, blue, alpha, zero, one.
   */
  uint8_t select[4];
  /**
   * Sampler kind: plain, depth compare, cube, cube array, volume, array.
   */
  uint32_t kind;
} NlTextureKey;

typedef struct NlTextureLevel {
  uint32_t width;
  uint32_t height;
  /**
   * All layers, one after another.
   */
  const uint8_t *data;
  size_t length;
} NlTextureLevel;

typedef struct NlTextureData {
  /**
   * HostTextureFormat of the runtime.
   */
  uint32_t format;
  const struct NlTextureLevel *levels;
  uint32_t level_count;
  /**
   * Layers or depth of the first level; six for each cube.
   */
  uint32_t layers;
} NlTextureData;

typedef struct NlShader {
  /**
   * Empty when the draw has no shader for the stage.
   */
  struct NlSpirv code;
  uint8_t id[16];
  uint32_t sampler_count;
  uint32_t storage_count;
} NlShader;

/**
 * The stage's second uniform buffer.
 */
typedef struct NlStageParameters {
  int32_t block_base[16];
  /**
   * Depth adjustment of the vertex stage, alpha test of the pixel stage.
   */
  float values[4];
} NlStageParameters;

/**
 * The decoded sampler registers.
 */
typedef struct NlSampler {
  uint8_t clamp[3];
  bool min_linear;
  bool mag_linear;
  uint8_t mip_filter;
  uint8_t compare;
  uint32_t max_anisotropy;
  float min_lod;
  float max_lod;
  float lod_bias;
} NlSampler;

typedef struct NlBinding {
  /**
   * Zero when the game set no usable texture.
   */
  uint64_t texture;
  uint32_t kind;
  struct NlSampler sampler;
} NlBinding;

typedef struct NlStage {
  struct NlShader shader;
  /**
   * 1024 register words.
   */
  const uint32_t *registers;
  struct NlStageParameters parameters;
  const uint8_t *blocks;
  size_t block_bytes;
  const struct NlBinding *bindings;
  uint32_t binding_count;
} NlStage;

/**
 * The numbering of every field is the runtime's PipelineState.
 */
typedef struct NlDepthBias {
  float constant;
  float slope;
  float clamp;
} NlDepthBias;

typedef struct NlStencilFace {
  uint8_t compare;
  uint8_t pass;
  uint8_t depth_fail;
  uint8_t fail;
} NlStencilFace;

typedef struct NlBlend {
  bool enabled;
  uint8_t color_source;
  uint8_t color_destination;
  uint8_t color_op;
  uint8_t alpha_source;
  uint8_t alpha_destination;
  uint8_t alpha_op;
  uint8_t write_mask;
} NlBlend;

typedef struct NlPipelineState {
  struct NlDepthBias depth_bias;
  uint8_t topology;
  uint8_t cull;
  uint8_t front_face;
  uint8_t fill;
  bool depth_test;
  bool depth_write;
  uint8_t depth_compare;
  bool stencil_test;
  struct NlStencilFace stencil_front;
  struct NlStencilFace stencil_back;
  uint8_t stencil_compare_mask;
  uint8_t stencil_write_mask;
  struct NlBlend color[8];
} NlPipelineState;

/**
 * Four words per element, as the hardware's vertex fetch leaves them.
 */
typedef struct NlVertexStream {
  const uint32_t *words;
  uint32_t element_count;
  uint32_t location;
  bool per_instance;
  /**
   * The words are integers rather than floats.
   */
  bool integer;
} NlVertexStream;

/**
 * One level and slice of a colour or depth buffer.
 */
typedef struct NlImage {
  uint32_t address;
  uint32_t mip;
  uint32_t slice;
  /**
   * GX2 surface format.
   */
  uint32_t format;
  /**
   * Size of this level.
   */
  uint32_t width;
  uint32_t height;
  bool bound;
  bool depth;
} NlImage;

typedef struct NlDraw {
  struct NlStage vertex;
  struct NlStage pixel;
  struct NlPipelineState pipeline;
  const struct NlVertexStream *streams;
  uint32_t stream_count;
  const uint32_t *indices;
  uint32_t index_count;
  /**
   * Every three indices are a rectangle missing its fourth corner.
   */
  bool rects;
  uint32_t instance_count;
  /**
   * x, y, width, height, near, far.
   */
  float viewport[6];
  /**
   * x, y, width, height.
   */
  uint32_t scissor[4];
  float blend_constant[4];
  uint8_t stencil_reference;
  struct NlImage colors[8];
  struct NlImage depth;
} NlDraw;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Null on failure, with the reason in `error`.
 *
 * # Safety
 * `config` and everything it points to must be valid.
 */
Renderer *nl_render_create(const struct NlRenderConfig *config, uint8_t *error, size_t capacity);

/**
 * # Safety
 * `renderer` must come from nl_render_create and not be used again.
 */
void nl_render_destroy(Renderer *renderer);

/**
 * False once a window has been asked to close.
 *
 * # Safety
 * `renderer` must be valid.
 */
bool nl_render_pump_events(Renderer *renderer);

/**
 * Writes the GamePad as the keyboard, mouse and gamepad hold it, in the
 * console's own layout. A press shorter than a frame is in one sample.
 *
 * # Safety
 * `renderer` must be valid and `sample` writable for 0xAC bytes.
 */
void nl_render_read_gamepad(Renderer *renderer, uint8_t *sample);

/**
 * Queues interleaved stereo taken at `rate` frames a second.
 *
 * # Safety
 * `renderer` must be valid and `samples` readable for `count` values.
 */
void nl_render_play_audio(Renderer *renderer, const int16_t *samples, size_t count, uint32_t rate);

/**
 * # Safety
 * `renderer` and `key` must be valid.
 */
struct NlTextureAnswer nl_render_find_texture(Renderer *renderer, const struct NlTextureKey *key);

/**
 * # Safety
 * The pointers must be readable for their lengths.
 */
struct NlTextureAnswer nl_render_check_texture(Renderer *renderer,
                                               const struct NlTextureKey *key,
                                               const uint8_t *image,
                                               size_t image_length,
                                               const uint8_t *mips,
                                               size_t mips_length);

/**
 * Zero when no texture could be made of the data.
 *
 * # Safety
 * `data`, its levels and their bytes must be readable.
 */
uint64_t nl_render_upload_texture(Renderer *renderer,
                                  const struct NlTextureKey *key,
                                  const struct NlTextureData *data);

/**
 * Makes the texture of a surface from the bytes at its pointers. Zero when
 * that was not possible; `reason` is empty unless the surface is at fault.
 *
 * # Safety
 * The pointers must be readable for their lengths and `reason` writable.
 */
uint64_t nl_render_decode_texture(Renderer *renderer,
                                  const struct NlTextureKey *key,
                                  const NlSurface *surface,
                                  const uint8_t *image,
                                  size_t image_length,
                                  const uint8_t *mips,
                                  size_t mips_length,
                                  NlReason *reason);

/**
 * # Safety
 * `draw` and everything it points to must be valid.
 */
bool nl_render_draw(Renderer *renderer, const struct NlDraw *draw, uint8_t *error, size_t capacity);

/**
 * # Safety
 * The pointers must be valid; `color` holds four floats.
 */
bool nl_render_clear_color(Renderer *renderer,
                           const struct NlImage *image,
                           const float *color,
                           uint8_t *error,
                           size_t capacity);

/**
 * # Safety
 * The pointers must be valid.
 */
bool nl_render_clear_depth(Renderer *renderer,
                           const struct NlImage *image,
                           float depth,
                           uint8_t stencil,
                           bool clear_depth,
                           bool clear_stencil,
                           uint8_t *error,
                           size_t capacity);

/**
 * # Safety
 * The pointers must be valid.
 */
bool nl_render_copy_surface(Renderer *renderer,
                            const struct NlImage *source,
                            const struct NlImage *destination,
                            uint8_t *error,
                            size_t capacity);

/**
 * Screen 0 is the TV, 1 the GamePad; the size is its scan buffer's.
 *
 * # Safety
 * `renderer` must be valid.
 */
bool nl_render_scan_out(Renderer *renderer,
                        uint32_t screen,
                        uint64_t texture,
                        uint32_t width,
                        uint32_t height,
                        uint8_t *error,
                        size_t capacity);

/**
 * Presents both screens and ends the frame.
 *
 * # Safety
 * `renderer` must be valid.
 */
void nl_render_swap(Renderer *renderer);

/**
 * Runs everything recorded and waits for it.
 *
 * # Safety
 * `renderer` must be valid.
 */
void nl_render_finish(Renderer *renderer);

/**
 * # Safety
 * The pointers must be valid.
 */
bool nl_render_screen_size(Renderer *renderer, uint32_t screen, uint32_t *width, uint32_t *height);

/**
 * RGBA rows from the top; `length` is at least width * height * 4.
 *
 * # Safety
 * `out` must be writable for `length` bytes.
 */
bool nl_render_read_screen(Renderer *renderer,
                           uint32_t screen,
                           uint8_t *out,
                           size_t length,
                           uint8_t *error,
                           size_t capacity);

/**
 * The hand-written SDL layouts, for a test to compare with SDL's headers.
 * Returns how many values there are and writes those that fit.
 *
 * # Safety
 * `out` must be writable for `capacity` words.
 */
size_t nl_render_sdl_layout(uint32_t *out, size_t capacity);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
