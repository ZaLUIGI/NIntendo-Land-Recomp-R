/* Written by cbindgen from nl-ppc/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Replaces the list of changed instructions.
 *
 * # Safety
 * `addresses` must point to `count` addresses, or `count` must be 0.
 */
void nl_ppc_set_patches(const uint32_t *addresses, uint32_t count);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
