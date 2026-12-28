/* Written by cbindgen from nl-machine/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

typedef enum NlHleResult {
  NL_HLE_RESULT_RETURN,
  NL_HLE_RESULT_RESCHEDULE,
  NL_HLE_RESULT_EXIT,
  NL_HLE_RESULT_THREW,
} NlHleResult;

typedef enum NlSliceEnd {
  /**
   * The instruction endpoint is reached.
   */
  NL_SLICE_END_QUANTUM,
  NL_SLICE_END_RESCHEDULE,
  NL_SLICE_END_EXIT,
  NL_SLICE_END_MISSING_IMPORT,
  /**
   * The interpreter refused; the fault is filled in.
   */
  NL_SLICE_END_FAULT,
  /**
   * The runtime caught something and keeps it.
   */
  NL_SLICE_END_THREW,
} NlSliceEnd;

enum NlErrorKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  NL_ERROR_KIND_NONE,
  NL_ERROR_KIND_RUNTIME,
  NL_ERROR_KIND_LOGIC,
  NL_ERROR_KIND_INVALID_ARGUMENT,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum NlErrorKind NlErrorKind;
#else
typedef uint32_t NlErrorKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

typedef struct ExecutorState ExecutorState;

/**
 * Methods that only touch the bytes take `&self`: like the console's memory,
 * it does not order what different threads do to it. Pages that are not flat
 * yet belong to one thread.
 */
typedef struct MemoryState MemoryState;

/**
 * The first field of the runtime's `Executor`.
 */
typedef struct NlExecutor {
  struct ExecutorState *state;
} NlExecutor;

typedef struct NlImport {
  NlText module;
  NlText symbol;
  bool handled;
} NlImport;

/**
 * Runs native code from the current program counter on.
 */
typedef void (*NlThunk)(void*, void*);

/**
 * Something to run where the runtime catches what it throws.
 */
typedef void (*NlWork)(void*);

/**
 * What the executor needs from the runtime. `executor` is the runtime's
 * `Executor`. Nothing here lets an exception through; the functions that
 * return `false` or `Threw` have kept it.
 */
typedef struct NlExecutorHost {
  bool (*import)(struct NlExecutor*, uint32_t, struct NlImport*);
  bool (*branch_override)(struct NlExecutor*, uint32_t, uint32_t*);
  /**
   * Runs the block, then the ones that follow while `NlDispatch` has them,
   * and leaves the address of the last one in `entry`.
   */
  bool (*call_blocks)(struct NlExecutor*, NlThunk, void*, void*, uint64_t, uint32_t*);
  enum NlHleResult (*call_hle)(struct NlExecutor*, void*);
  bool (*guard)(struct NlExecutor*, NlWork, void*);
} NlExecutorHost;

typedef struct NlHleCall {
  uint32_t address;
  uint32_t thread_id;
  NlText module;
  NlText symbol;
  bool returned;
} NlHleCall;

/**
 * What is registered for one instruction address.
 */
typedef struct NlBlockSlot {
  /**
   * The instructions the block stands for, or 0 for no block.
   */
  uint64_t count;
  void (*thunk)(void*, void*);
} NlBlockSlot;

/**
 * What the runtime reads by itself to go from block to block.
 */
typedef struct NlDispatch {
  /**
   * One table per 64 KiB of code, or null. The list itself never moves.
   */
  const struct NlBlockSlot *const *pages;
  /**
   * Blocks run so far.
   */
  uint64_t dispatched;
} NlDispatch;

/**
 * The first fields of the runtime's `GuestMemory`. Recompiled code reads
 * `flat_base` itself.
 */
typedef struct NlMemory {
  const uint8_t *flat_base;
  struct MemoryState *state;
} NlMemory;

/**
 * What the runtime turns into its `GuestFault`.
 */
typedef struct NlFault {
  /**
   * Zero-terminated and never freed.
   */
  const char *reason;
  uint32_t address;
  uint32_t width;
  uint32_t pc;
  /**
   * 0 read, 1 write, 2 execute.
   */
  uint32_t access;
} NlFault;

typedef struct NlError {
  NlErrorKind kind;
  const char *message;
} NlError;

/**
 * The layout of the runtime's `GuestMemoryCallbacks`.
 */
typedef struct NlMemoryCallbacks {
  void *context;
  uint8_t (*read8)(void*, uint32_t);
  uint16_t (*read16)(void*, uint32_t);
  uint32_t (*read32)(void*, uint32_t);
  uint64_t (*read64)(void*, uint32_t);
  void (*write8)(void*, uint32_t, uint8_t);
  void (*write16)(void*, uint32_t, uint16_t);
  void (*write32)(void*, uint32_t, uint32_t);
  void (*write64)(void*, uint32_t, uint64_t);
  void (*read_bytes)(void*, uint32_t, uint8_t*, uint32_t);
  void (*write_bytes)(void*, uint32_t, const uint8_t*, uint32_t);
  /**
   * A big-endian mapping of the guest space, or null.
   */
  const uint8_t *flat_base;
  uint64_t flat_size;
} NlMemoryCallbacks;

/**
 * Throws the runtime's exception for a fault.
 */
typedef void (*NlThrow)(const struct NlFault*);

typedef struct NlPermissions {
  bool readable;
  bool writable;
  bool executable;
} NlPermissions;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

bool nl_ppc_has_patch(const struct NlExecutor *executor, uint32_t start, uint32_t end);

/**
 * # Safety
 * `executor` must be writable.
 */
void nl_executor_new(struct NlExecutor *executor, const struct NlExecutorHost *host);

/**
 * # Safety
 * `executor` must be live or empty.
 */
void nl_executor_free(struct NlExecutor *executor);

/**
 * # Safety
 * See the module.
 */
void nl_executor_register_native(struct NlExecutor *executor,
                                 uint32_t address,
                                 uint64_t count,
                                 NlThunk thunk);

/**
 * Returns why the patch is refused, or null.
 *
 * # Safety
 * See the module.
 */
const char *nl_executor_register_patch(struct NlExecutor *executor,
                                       uint32_t address,
                                       NlThunk thunk);

/**
 * # Safety
 * See the module.
 */
bool nl_executor_is_patched(const struct NlExecutor *executor, uint32_t address);

/**
 * # Safety
 * See the module.
 */
uint64_t nl_executor_dispatch_count(const struct NlExecutor *executor);

/**
 * # Safety
 * See the module.
 */
uint64_t nl_executor_fallback_count(const struct NlExecutor *executor);

/**
 * # Safety
 * See the module.
 */
void nl_executor_set_trace(struct NlExecutor *executor, bool enabled);

/**
 * Copies the traced calls, the oldest first, and returns their number.
 *
 * # Safety
 * `calls` must have room for 32 and `truncated` be writable.
 */
size_t nl_executor_trace(const struct NlExecutor *executor,
                         struct NlHleCall *calls,
                         bool *truncated);

/**
 * Good as long as the executor.
 *
 * # Safety
 * See the module.
 */
struct NlDispatch *nl_executor_dispatch(struct NlExecutor *executor);

/**
 * # Safety
 * See the module. `fault` must be writable.
 */
bool nl_executor_step(struct NlExecutor *executor,
                      void *cpu,
                      struct NlMemory *memory,
                      struct NlFault *fault);

/**
 * # Safety
 * See the module. `fault` must be writable.
 */
enum NlSliceEnd nl_executor_run_slice(struct NlExecutor *executor,
                                      void *cpu,
                                      struct NlMemory *memory,
                                      uint64_t endpoint,
                                      uint32_t thread,
                                      struct NlFault *fault);

/**
 * Fills in `memory`, with the callbacks' memory if there are any. `throw` is
 * how faults leave recompiled code.
 *
 * # Safety
 * `memory` must be writable and `callbacks` null or readable.
 */
struct NlError nl_memory_new(struct NlMemory *memory,
                             const struct NlMemoryCallbacks *callbacks,
                             NlThrow throw_);

/**
 * # Safety
 * `memory` must be a live `NlMemory` or an empty one.
 */
void nl_memory_free(struct NlMemory *memory);

/**
 * # Safety
 * `initial` must point to `length` bytes.
 */
struct NlError nl_memory_map(struct NlMemory *memory,
                             uint32_t address,
                             uint32_t size,
                             struct NlPermissions permissions,
                             const uint8_t *initial,
                             size_t length);

/**
 * # Safety
 * No other thread may use the memory during the call.
 */
struct NlError nl_memory_use_flat_space(struct NlMemory *memory);

/**
 * # Safety
 * See the module.
 */
uint64_t nl_memory_mapped_bytes(const struct NlMemory *memory);

/**
 * # Safety
 * See the module.
 */
uint64_t nl_memory_resident_bytes(const struct NlMemory *memory);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_read8(const struct NlMemory *memory,
                     uint32_t address,
                     uint32_t pc,
                     uint8_t *value,
                     struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_write8(struct NlMemory *memory,
                      uint32_t address,
                      uint8_t value,
                      uint32_t pc,
                      struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_read16(const struct NlMemory *memory,
                      uint32_t address,
                      uint32_t pc,
                      uint16_t *value,
                      struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_write16(struct NlMemory *memory,
                       uint32_t address,
                       uint16_t value,
                       uint32_t pc,
                       struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_read32(const struct NlMemory *memory,
                      uint32_t address,
                      uint32_t pc,
                      uint32_t *value,
                      struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_write32(struct NlMemory *memory,
                       uint32_t address,
                       uint32_t value,
                       uint32_t pc,
                       struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_read64(const struct NlMemory *memory,
                      uint32_t address,
                      uint32_t pc,
                      uint64_t *value,
                      struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_write64(struct NlMemory *memory,
                       uint32_t address,
                       uint64_t value,
                       uint32_t pc,
                       struct NlFault *fault);

/**
 * # Safety
 * `output` must have room for `length` bytes.
 */
bool nl_memory_read_bytes(const struct NlMemory *memory,
                          uint32_t address,
                          uint8_t *output,
                          size_t length,
                          uint32_t pc,
                          struct NlFault *fault);

/**
 * # Safety
 * `input` must point to `length` bytes.
 */
bool nl_memory_write_bytes(struct NlMemory *memory,
                           uint32_t address,
                           const uint8_t *input,
                           size_t length,
                           uint32_t pc,
                           struct NlFault *fault);

/**
 * # Safety
 * `pattern` must point to `length` bytes.
 */
bool nl_memory_fill(struct NlMemory *memory,
                    uint32_t address,
                    uint32_t size,
                    const uint8_t *pattern,
                    size_t length,
                    uint32_t pc,
                    struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_validate(const struct NlMemory *memory,
                        uint32_t address,
                        uint32_t width,
                        uint32_t pc,
                        uint32_t access,
                        struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_validate_range(const struct NlMemory *memory,
                              uint32_t address,
                              uint32_t size,
                              uint32_t pc,
                              uint32_t access,
                              struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_fetch32(const struct NlMemory *memory,
                       uint32_t address,
                       uint32_t *value,
                       struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_patch16(struct NlMemory *memory,
                       uint32_t address,
                       uint16_t value,
                       struct NlFault *fault);

/**
 * # Safety
 * See the module.
 */
bool nl_memory_patch32(struct NlMemory *memory,
                       uint32_t address,
                       uint32_t value,
                       struct NlFault *fault);

/**
 * # Safety
 * `cpu` must be the runtime's `CPUContext` and `memory` its `GuestMemory`,
 * neither in other use, and `fault` writable.
 */
bool nl_native_yaz0_decode(void *cpu, struct NlMemory *memory, struct NlFault *fault);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
