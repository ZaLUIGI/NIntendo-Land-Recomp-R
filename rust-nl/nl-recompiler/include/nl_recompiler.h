/* Written by cbindgen from nl-recompiler/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

/**
 * The source of a shard, or the reasons why there is none.
 */
typedef struct NlShard NlShard;

/**
 * An address and the word or the address that belongs to it.
 */
typedef struct NlCodeWord {
  uint32_t address;
  uint32_t value;
} NlCodeWord;

typedef struct NlBlock {
  const uint32_t *instructions;
  uintptr_t instruction_count;
  /**
   * Branches that a loader may move, with their targets in this image.
   */
  const struct NlCodeWord *moved_branches;
  uintptr_t moved_branch_count;
  /**
   * Instructions that must be there for the block to run when another
   * program loaded the code.
   */
  const struct NlCodeWord *checked_words;
  uintptr_t checked_word_count;
  uint32_t start;
  /**
   * Whether the profile puts a function of the host in the block's place.
   */
  bool hooked;
} NlBlock;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Free the result with `nl_shard_free`.
 *
 * # Safety
 * `blocks` must point to `count` blocks, whose lists must match their counts.
 */
struct NlShard *nl_shard_new(uintptr_t index, const struct NlBlock *blocks, uintptr_t count);

/**
 * # Safety
 * `shard` must come from `nl_shard_new`.
 */
bool nl_shard_failed(const struct NlShard *shard);

/**
 * The source, or one line for each block that cannot be recompiled. Valid
 * until the shard is freed.
 *
 * # Safety
 * `shard` must come from `nl_shard_new`.
 */
NlText nl_shard_text(const struct NlShard *shard);

/**
 * # Safety
 * `shard` must come from `nl_shard_new` and not be used again.
 */
void nl_shard_free(struct NlShard *shard);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
