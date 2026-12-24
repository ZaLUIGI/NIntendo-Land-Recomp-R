/* Written by cbindgen from nl-files/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#define OK 0

#define NOT_FOUND -6

#define STORAGE_FULL -12

#define FATAL -1024

/**
 * The files and saves of one title.
 */
typedef struct NlFiles NlFiles;

/**
 * Text that is not zero-terminated.
 */
typedef struct NlText {
  const uint8_t *bytes;
  uintptr_t length;
} NlText;

/**
 * The thread that made a call: its registers, and the game's memory through
 * two callbacks that return false for an address the game does not have.
 */
typedef struct NlFileGuest {
  uint32_t *gpr;
  void *memory;
  bool (*read)(void*, uint32_t, uint8_t*, uint32_t);
  bool (*write)(void*, uint32_t, const uint8_t*, uint32_t);
} NlFileGuest;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Opens a title's folder. `save` is null for a title without saves.
 *
 * # Safety
 * Both texts must be null or readable for their length.
 */
struct NlFiles *nl_files_new(struct NlText title, struct NlText save);

/**
 * # Safety
 * `files` must come from `nl_files_new` and not be used again.
 */
void nl_files_free(struct NlFiles *files);

/**
 * How many calls there are to bind.
 */
uintptr_t nl_files_call_count(void);

/**
 * The library that call `index` belongs to. `index` must be below the count.
 */
struct NlText nl_files_call_module(uintptr_t index);

/**
 * The name of call `index`. `index` must be below the count.
 */
struct NlText nl_files_call_symbol(uintptr_t index);

/**
 * Makes call `index` and leaves its result in register 3. Returns false if
 * the game passed an address it does not have.
 *
 * # Safety
 * `files` must come from `nl_files_new`, `guest.gpr` must point to 32
 * registers, and the callbacks must accept `guest.memory`.
 */
bool nl_files_call(struct NlFiles *files, uintptr_t index, struct NlFileGuest *guest);

/**
 * Copies the host path of a content file to `output` and returns its length,
 * or 0 if the file does not exist or the path does not fit.
 *
 * # Safety
 * `files` must come from `nl_files_new`, `path` must be readable for its
 * length and `output` writable for `capacity` bytes.
 */
uintptr_t nl_files_content_path(const struct NlFiles *files,
                                struct NlText path,
                                uint8_t *output,
                                uintptr_t capacity);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
