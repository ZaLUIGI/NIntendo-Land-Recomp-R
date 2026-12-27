#pragma once

#include "runtime/execution_image.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <exception>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

struct ExecutorState;
struct ExecutorHost;
struct NlFault;

namespace nwii::runtime {
enum class StopCategory {
    input_error,
    guest_fault,
    missing_hle,
    instruction_budget,
    guest_exit,
    deadlock,
};

inline constexpr size_t kHleTraceCapacity = 32;

struct HleCallTrace {
    uint32_t address{};
    uint32_t thread_id{};
    std::string_view module;
    std::string_view symbol;
    bool returned{};
};

struct ExecutionStop {
    StopCategory category{};
    std::string reason;
    uint32_t pc{};
    uint32_t lr{};
    uint64_t instruction_count{};
    std::array<uint32_t, 32> history{};
    size_t history_size{};
    uint32_t fault_address{};
    uint32_t fault_width{};
    MemoryAccess fault_access{};
    std::optional<uint32_t> raw_instruction;
    std::string module;
    std::string symbol;
    std::array<uint32_t, 8> argument_gprs{};
    uint32_t active_thread{};
    std::array<HleCallTrace, kHleTraceCapacity> hle_calls{};
    size_t hle_call_count{};
    bool hle_trace_truncated{};
};

enum class HleAction { return_to_lr, reschedule, exit };
enum class SliceCategory { quantum, reschedule, terminal };

struct ExecutionSlice {
    SliceCategory category{};
    std::optional<ExecutionStop> terminal;
};

using NativeThunk = void (*)(CPUContext&, GuestMemory&);
using HleHandler = std::function<HleAction(CPUContext&, GuestMemory&)>;

// Recompiled code is handed the executor and finds its state here.
struct ExecutorHandle {
    ::ExecutorState* state{};
};

class Executor : private ExecutorHandle {
public:
    explicit Executor(ExecutionImage& image);
    ~Executor();
    Executor(const Executor&) = delete;
    Executor& operator=(const Executor&) = delete;
    void register_native(uint32_t address, uint64_t instruction_count,
                         NativeThunk thunk);
    void register_patch(uint32_t address, NativeThunk thunk);
    bool is_patched(uint32_t address) const;
    uint64_t native_dispatch_count() const;
    uint64_t native_fallback_count() const;
    void register_hle(uint32_t address, HleHandler handler);
    void set_trace_enabled(bool enabled);
    void snapshot_trace(ExecutionStop& stop, uint32_t active_thread) const;
    void step(CPUContext& cpu);
    ExecutionStop run(CPUContext& cpu, uint64_t max_instructions);
    ExecutionSlice run_slice(CPUContext& cpu,
                             uint64_t absolute_instruction_endpoint);
    ExecutionSlice run_slice(CPUContext& cpu,
                             uint64_t absolute_instruction_endpoint,
                             uint32_t active_thread);
    // Makes the slice out of what nl-machine says ended it.
    ExecutionSlice end_slice(CPUContext& cpu, uint32_t end,
                             const NlFault& fault, uint32_t active_thread);
    ExecutorHandle* rust_handle() { return this; }

private:
    friend struct ::ExecutorHost;

    ExecutionStop with_faulting_word(ExecutionStop stop) const;

    ExecutionImage& image_;
    std::map<uint32_t, HleHandler> hle_handlers_;
    // What a handler or native code threw, until the Rust code has returned.
    std::exception_ptr thrown_;
};
} // namespace nwii::runtime
