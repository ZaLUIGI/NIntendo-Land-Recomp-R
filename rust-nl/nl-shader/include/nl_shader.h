/* Written by cbindgen from nl-shader/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

enum NlSamplerKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint8_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  NlSamplerKind_Plain2D,
  NlSamplerKind_DepthCompare2D,
  NlSamplerKind_Cube,
  NlSamplerKind_CubeArray,
  NlSamplerKind_Volume,
  NlSamplerKind_Array2D,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlSamplerKind NlSamplerKind;
#else
typedef uint8_t NlSamplerKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

typedef struct NlCompiledShader NlCompiledShader;

/**
 * A loaded shader pack.
 */
typedef struct NlShaderPack NlShaderPack;

/**
 * The shaders of a pack being written, and its bytes once they are made.
 */
typedef struct NlShaderPackWriter NlShaderPackWriter;

/**
 * What became of a combined translation.
 */
typedef struct NlTranslatedPair NlTranslatedPair;

/**
 * What became of one stage's translation.
 */
typedef struct NlTranslatedStage NlTranslatedStage;

/**
 * A vertex attribute register of the one-stage vertex shader.
 */
typedef struct NlVertexSlot {
  /**
   * Index in the semantic table, and the GLSL location.
   */
  uint32_t slot;
  /**
   * Semantic id held in that table entry.
   */
  uint32_t semantic;
} NlVertexSlot;

/**
 * A pixel shader input; input i lands in register i.
 */
typedef struct NlPixelInput {
  /**
   * The GLSL location.
   */
  uint32_t semantic;
  /**
   * Which constant stands in when no vertex output feeds the input.
   */
  uint32_t default_value;
  bool flat;
  /**
   * Interpolated without perspective.
   */
  bool linear;
  bool centroid;
  /**
   * The fragment position, not a vertex output.
   */
  bool position;
} NlPixelInput;

/**
 * A texture unit seen through one sampler and kind; a unit sampled in two ways
 * has two entries. The binding is the entry's index in the stage's list.
 */
typedef struct NlSamplerEntry {
  uint32_t unit;
  /**
   * The slot of the sampler, nearly always the unit's own.
   */
  uint32_t sampler;
  NlSamplerKind kind;
} NlSamplerEntry;

/**
 * Everything in a one-stage result. The pointers last as long as the result.
 * When `ok` is false only `reason` and `place` are filled.
 */
typedef struct NlStageView {
  bool ok;
  NlText reason;
  NlText place;
  NlText glsl;
  /**
   * Vertex stage only.
   */
  const struct NlVertexSlot *input_slots;
  size_t input_slot_count;
  /**
   * Pixel stage only.
   */
  const struct NlPixelInput *pixel_inputs;
  size_t pixel_input_count;
  /**
   * Semantics of a vertex stage, colour targets of a pixel stage.
   */
  const uint32_t *outputs;
  size_t output_count;
  const struct NlSamplerEntry *samplers;
  size_t sampler_count;
  const uint32_t *uniform_blocks;
  size_t uniform_block_count;
  bool computed_block_index;
} NlStageView;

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

/**
 * One vector of a uniform block that the combined shaders read.
 */
typedef struct NlUniformBlockRef {
  uint32_t block;
  uint32_t vector;
} NlUniformBlockRef;

/**
 * Everything in a combined result. The pointers last as long as the result.
 * When `ok` is false only `reason` and `place` are filled.
 */
typedef struct NlPairView {
  bool ok;
  NlText reason;
  NlText place;
  NlText vertex_glsl;
  NlText fragment_glsl;
  const struct NlVertexInput *vertex_inputs;
  size_t vertex_input_count;
  const uint32_t *ps_sampler_slots;
  size_t ps_sampler_slot_count;
  const struct NlUniformBlockRef *vertex_uniform_blocks;
  size_t vertex_uniform_block_count;
  const struct NlUniformBlockRef *fragment_uniform_blocks;
  size_t fragment_uniform_block_count;
} NlPairView;

/**
 * A shader of a pack. Pointers into a loaded pack last as long as the pack.
 */
typedef struct NlPackedShader {
  const uint32_t *spirv;
  size_t spirv_count;
  /**
   * Vertex stage only.
   */
  const struct NlVertexSlot *input_slots;
  size_t input_slot_count;
  /**
   * Pixel stage only.
   */
  const struct NlPixelInput *pixel_inputs;
  size_t pixel_input_count;
  /**
   * Semantics of a vertex stage, colour targets of a pixel stage.
   */
  const uint32_t *outputs;
  size_t output_count;
  const struct NlSamplerEntry *samplers;
  size_t sampler_count;
  const uint32_t *uniform_blocks;
  size_t uniform_block_count;
} NlPackedShader;

typedef struct NlCompiledView {
  bool ok;
  const uint32_t *words;
  size_t word_count;
  /**
   * Where the compile failed, with the message and the source.
   */
  NlText place;
} NlCompiledView;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Translates a vertex shader on its own. Free the result with
 * `nl_translated_stage_free`.
 *
 * # Safety
 * `regs` must have `count` readable words and `program` `length` readable
 * bytes.
 */
struct NlTranslatedStage *nl_translate_vertex_shader(const uint32_t *regs,
                                                     size_t count,
                                                     const uint8_t *program,
                                                     size_t length);

/**
 * Translates a pixel shader on its own. Free the result with
 * `nl_translated_stage_free`.
 *
 * # Safety
 * `regs` must have `count` readable words and `program` `length` readable
 * bytes.
 */
struct NlTranslatedStage *nl_translate_pixel_shader(const uint32_t *regs,
                                                    size_t count,
                                                    const uint8_t *program,
                                                    size_t length);

/**
 * # Safety
 * `shader` must come from one of the one-stage translations and `view` must
 * be writable.
 */
void nl_translated_stage_view(const struct NlTranslatedStage *shader, struct NlStageView *view);

/**
 * # Safety
 * `shader` must be null or come from one of the one-stage translations, and
 * not have been freed.
 */
void nl_translated_stage_free(struct NlTranslatedStage *shader);

/**
 * Translates a vertex shader, its fetch shader and a pixel shader together.
 * Free the result with `nl_translated_pair_free`.
 *
 * # Safety
 * `vs_regs` must have `vs_count` readable words and each program as many
 * readable bytes as its length says.
 */
struct NlTranslatedPair *nl_translate_shader_pair(const uint32_t *vs_regs,
                                                  size_t vs_count,
                                                  const uint8_t *vs_program,
                                                  size_t vs_length,
                                                  const uint8_t *ps_program,
                                                  size_t ps_length,
                                                  const uint8_t *fetch_program,
                                                  size_t fetch_length);

/**
 * # Safety
 * `shader` must come from `nl_translate_shader_pair` and `view` must be
 * writable.
 */
void nl_translated_pair_view(const struct NlTranslatedPair *shader, struct NlPairView *view);

/**
 * # Safety
 * `shader` must be null or come from `nl_translate_shader_pair`, and not have
 * been freed.
 */
void nl_translated_pair_free(struct NlTranslatedPair *shader);

/**
 * Writes the 16 bytes of a program's id.
 *
 * # Safety
 * `regs` and `program` must have as many readable bytes as their lengths say,
 * and `id` must be writable for 16 bytes.
 */
void nl_shader_program_id(uint8_t stage,
                          const uint8_t *regs,
                          size_t regs_length,
                          const uint8_t *program,
                          size_t program_length,
                          uint8_t *id);

/**
 * Reads a pack from memory. Null, with the reason, if it is damaged. Free it
 * with `nl_shader_pack_free`.
 *
 * # Safety
 * `bytes` must have `length` readable bytes and `reason` must be writable.
 */
struct NlShaderPack *nl_shader_pack_parse(const uint8_t *bytes, size_t length, NlReason *reason);

/**
 * Reads a pack from a file with a UTF-8 path, otherwise like
 * `nl_shader_pack_parse`.
 *
 * # Safety
 * `path` must have `length` readable bytes and `reason` must be writable.
 */
struct NlShaderPack *nl_shader_pack_load(const uint8_t *path, size_t length, NlReason *reason);

/**
 * # Safety
 * `pack` must be null or come from this module, and not have been freed.
 */
void nl_shader_pack_free(struct NlShaderPack *pack);

/**
 * # Safety
 * `pack` must be a loaded pack.
 */
size_t nl_shader_pack_size(const struct NlShaderPack *pack);

/**
 * Whether the pack has this shader; fills `shader` if so.
 *
 * # Safety
 * `pack` must be a loaded pack, `id` must point at 16 bytes and `shader` must
 * be writable.
 */
bool nl_shader_pack_find(const struct NlShaderPack *pack,
                         const uint8_t *id,
                         uint8_t stage,
                         struct NlPackedShader *shader);

/**
 * Free the writer with `nl_shader_pack_writer_free`.
 */
struct NlShaderPackWriter *nl_shader_pack_writer_create(void);

/**
 * # Safety
 * `writer` must be null or a writer that has not been freed.
 */
void nl_shader_pack_writer_free(struct NlShaderPackWriter *writer);

/**
 * Copies a shader into the writer.
 *
 * # Safety
 * `writer` must be a writer, `id` must point at 16 bytes and each list of
 * `shader` must have as many readable items as its count says.
 */
void nl_shader_pack_writer_add(struct NlShaderPackWriter *writer,
                               const uint8_t *id,
                               uint8_t stage,
                               const struct NlPackedShader *shader);

/**
 * Makes the pack and returns its first byte; null, with the reason, if two
 * shaders share an id. The bytes last until the writer is used again.
 *
 * # Safety
 * `writer` must be a writer; `length` and `reason` must be writable.
 */
const uint8_t *nl_shader_pack_writer_bytes(struct NlShaderPackWriter *writer,
                                           size_t *length,
                                           NlReason *reason);

extern void *shaderc_compiler_initialize(void);

extern void shaderc_compiler_release(void *compiler);

extern void *shaderc_compile_options_initialize(void);

extern void shaderc_compile_options_release(void *options);

extern void shaderc_compile_options_set_target_env(void *options, int target, uint32_t version);

extern void shaderc_compile_options_set_target_spirv(void *options, int version);

extern void shaderc_compile_options_set_warnings_as_errors(void *options);

extern void shaderc_compile_options_set_optimization_level(void *options, int level);

extern void *shaderc_compile_into_spv(void *compiler,
                                      const char *source,
                                      size_t length,
                                      int kind,
                                      const char *file_name,
                                      const char *entry_point,
                                      const void *options);

extern void shaderc_result_release(void *result);

extern int shaderc_result_get_compilation_status(const void *result);

extern const char *shaderc_result_get_error_message(const void *result);

extern const char *shaderc_result_get_bytes(const void *result);

extern size_t shaderc_result_get_length(const void *result);

/**
 * Compiles the GLSL of a translated vertex or pixel shader. Must be given
 * back to `nl_compiled_shader_free`.
 *
 * # Safety
 * `source` must be readable for its length.
 */
struct NlCompiledShader *nl_compile_latte_shader(NlText source, bool pixel, bool optimize);

/**
 * The pointers of the view last until the shader is freed.
 *
 * # Safety
 * `shader` must come from `nl_compile_latte_shader`, and `view` be writable.
 */
void nl_compiled_shader_view(const struct NlCompiledShader *shader, struct NlCompiledView *view);

/**
 * # Safety
 * `shader` must come from `nl_compile_latte_shader` and not be used again.
 */
void nl_compiled_shader_free(struct NlCompiledShader *shader);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
