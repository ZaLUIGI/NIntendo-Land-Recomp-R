/* Written by cbindgen from nl-files/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

#define OK 0

#define NOT_FOUND -6

#define STORAGE_FULL -12

#define FATAL -1024

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Opens a title's folder. `save` is null for a title without saves.
 *
 * # Safety
 * Both texts must be null or readable for their length.
 */
NlLibrary *nl_files_new(NlText title, NlText save);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
