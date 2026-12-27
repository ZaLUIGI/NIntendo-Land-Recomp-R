// The C++ face of the executor in nl-machine: the handlers for imports, what
// the Rust code asks of them, and the stop reports.
#include "runtime/executor.h"

#include "guest_fault.h"

#include <algorithm>
#include <bit>
#include <stdexcept>
#include <utility>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::Executor;
using nwii::runtime::ExecutorHandle;
using nwii::runtime::GuestMemory;
using nwii::runtime::HleAction;
using nwii::runtime::NativeThunk;

NlExecutor* handle(const ExecutorHandle* executor) {
    return reinterpret_cast<NlExecutor*>(
        const_cast<ExecutorHandle*>(executor));
}

NlMemory* handle(GuestMemory& memory) {
    return reinterpret_cast<NlMemory*>(&memory);
}

NlText text(const std::string& value) {
    return {reinterpret_cast<const uint8_t*>(value.data()), value.size()};
}

std::string_view view(NlText value) {
    return {reinterpret_cast<const char*>(value.bytes), value.length};
}
} // namespace

// What the Rust code calls. Nothing is allowed to unwind into its run loop.
struct ExecutorHost {
    static Executor& of(NlExecutor* executor) {
        return static_cast<Executor&>(
            *reinterpret_cast<ExecutorHandle*>(executor));
    }

    static bool import(NlExecutor* executor, uint32_t address,
                       NlImport* found) {
        const auto& self = of(executor);
        const auto import = self.image_.imports.find(address);
        if (import == self.image_.imports.end()) {
            return false;
        }
        *found = {text(import->second.module), text(import->second.symbol),
                  self.hle_handlers_.contains(address)};
        return true;
    }

    static bool branch_override(NlExecutor* executor, uint32_t address,
                                uint32_t* target) {
        const auto& overrides = of(executor).image_.branch_overrides;
        const auto found = overrides.find(address);
        if (found == overrides.end()) {
            return false;
        }
        *target = found->second;
        return true;
    }

    // The block that follows the one at `entry`, or null where the Rust run
    // loop has to decide. It reads the table itself because a call for every
    // block costs as much as a short block does.
    static NlThunk next_block(NlExecutor* executor, NlDispatch& dispatch,
                              CPUContext& context, uint64_t endpoint,
                              uint32_t entry) {
        if (!context.running || context.instruction_count >= endpoint ||
            (context.pc & 3) != 0 ||
            (context.pc == entry &&
             nl_executor_is_patched(executor, entry))) {
            return nullptr;
        }
        const NlBlockSlot* page = dispatch.pages[context.pc >> 16];
        if (page == nullptr) {
            return nullptr;
        }
        const NlBlockSlot& slot = page[(context.pc & 0xFFFF) >> 2];
        if (slot.count == 0 ||
            slot.count > endpoint - context.instruction_count) {
            return nullptr;
        }
        ++dispatch.dispatched;
        context.current_instruction.reset();
        context.native_instruction_endpoint = endpoint;
        return slot.thunk;
    }

    static bool call_blocks(NlExecutor* executor, NlThunk thunk, void* cpu,
                            void* memory, uint64_t endpoint,
                            uint32_t* last_entry) {
        auto& self = of(executor);
        auto& context = *static_cast<CPUContext*>(cpu);
        auto& guest = *static_cast<GuestMemory*>(memory);
        NlDispatch& dispatch = *nl_executor_dispatch(executor);
        try {
            uint32_t entry;
            do {
                entry = context.pc;
                *last_entry = entry;
                context.native_executor = &self;
                std::bit_cast<NativeThunk>(thunk)(context, guest);
                thunk =
                    next_block(executor, dispatch, context, endpoint, entry);
            } while (thunk != nullptr);
            return true;
        } catch (...) {
            self.thrown_ = std::current_exception();
            return false;
        }
    }

    static NlHleResult call_hle(NlExecutor* executor, void* cpu) {
        auto& self = of(executor);
        auto& context = *static_cast<CPUContext*>(cpu);
        try {
            switch (self.hle_handlers_.at(context.pc)(context,
                                                      self.image_.memory)) {
            case HleAction::reschedule:
                return NL_HLE_RESULT_RESCHEDULE;
            case HleAction::exit:
                return NL_HLE_RESULT_EXIT;
            default:
                return NL_HLE_RESULT_RETURN;
            }
        } catch (...) {
            self.thrown_ = std::current_exception();
            return NL_HLE_RESULT_THREW;
        }
    }

    static bool guard(NlExecutor* executor, NlWork work, void* argument) {
        try {
            work(argument);
            return true;
        } catch (...) {
            of(executor).thrown_ = std::current_exception();
            return false;
        }
    }

    static constexpr NlExecutorHost kFunctions{
        import, branch_override, call_blocks, call_hle, guard};
};

namespace nwii::runtime {
namespace {
ExecutionStop make_stop(StopCategory category, const char* reason,
                        const CPUContext& cpu) {
    ExecutionStop stop;
    stop.category = category;
    stop.reason = reason;
    stop.pc = cpu.pc;
    stop.lr = cpu.lr;
    stop.instruction_count = cpu.instruction_count;
    stop.history_size = cpu.history_size;
    const size_t oldest =
        (cpu.history_cursor + cpu.pc_history.size() - cpu.history_size) %
        cpu.pc_history.size();
    for (size_t index = 0; index < cpu.history_size; ++index) {
        stop.history[index] =
            cpu.pc_history[(oldest + index) % cpu.pc_history.size()];
    }
    return stop;
}

ExecutionStop make_guest_fault_stop(const GuestFault& fault,
                                    const CPUContext& cpu) {
    auto stop = make_stop(StopCategory::guest_fault, fault.what(), cpu);
    stop.pc = fault.pc;
    stop.fault_address = fault.address;
    stop.fault_width = fault.width;
    stop.fault_access = fault.access;
    stop.raw_instruction = cpu.current_instruction;
    return stop;
}
} // namespace

// Recompiled blocks do not record the raw instruction word on the hot path:
// that cost a store on every guest instruction for a field only a fault report
// reads. Recover it from the image at the faulting PC instead.
ExecutionStop Executor::with_faulting_word(ExecutionStop stop) const {
    // A failed fetch has no instruction context by definition: the word could
    // not be read, which is the fault. Only data faults get the word back.
    if (!stop.raw_instruction.has_value() &&
        stop.fault_access != MemoryAccess::execute) {
        try {
            stop.raw_instruction = image_.memory.read32(stop.pc, stop.pc);
        } catch (const GuestFault&) {
            // leave it absent rather than reporting a second fault
        }
    }
    return stop;
}

Executor::Executor(ExecutionImage& image) : image_(image) {
    nl_executor_new(handle(this), &ExecutorHost::kFunctions);
}

Executor::~Executor() { nl_executor_free(handle(this)); }

void Executor::register_native(uint32_t address, uint64_t instruction_count,
                               NativeThunk thunk) {
    if (instruction_count == 0) {
        throw std::invalid_argument(
            "native thunk instruction count must be positive");
    }
    nl_executor_register_native(handle(this), address, instruction_count,
                                std::bit_cast<NlThunk>(thunk));
}

void Executor::register_patch(uint32_t address, NativeThunk thunk) {
    const char* refused = nl_executor_register_patch(
        handle(this), address, std::bit_cast<NlThunk>(thunk));
    if (refused != nullptr) {
        throw std::invalid_argument(refused);
    }
}

bool Executor::is_patched(uint32_t address) const {
    return nl_executor_is_patched(handle(this), address);
}

uint64_t Executor::native_dispatch_count() const {
    return nl_executor_dispatch_count(handle(this));
}

uint64_t Executor::native_fallback_count() const {
    return nl_executor_fallback_count(handle(this));
}

void Executor::register_hle(uint32_t address, HleHandler handler) {
    if (!hle_handlers_.emplace(address, std::move(handler)).second) {
        throw std::invalid_argument("HLE address already registered");
    }
}

void Executor::set_trace_enabled(bool enabled) {
    nl_executor_set_trace(handle(this), enabled);
}

void Executor::snapshot_trace(ExecutionStop& stop,
                              uint32_t active_thread) const {
    stop.active_thread = active_thread;
    static_assert(kHleTraceCapacity == 32, "as many as nl-machine writes");
    NlHleCall calls[kHleTraceCapacity];
    bool truncated = false;
    const size_t count = nl_executor_trace(handle(this), calls, &truncated);
    stop.hle_call_count = count;
    stop.hle_trace_truncated = truncated;
    std::transform(calls, calls + count, stop.hle_calls.begin(),
                   [](const NlHleCall& call) {
                       return HleCallTrace{call.address, call.thread_id,
                                           view(call.module),
                                           view(call.symbol), call.returned};
                   });
}

void Executor::step(CPUContext& cpu) {
    NlFault fault;
    if (!nl_executor_step(handle(this), &cpu, ::handle(image_.memory),
                          &fault)) {
        throw guest_fault(fault);
    }
}

ExecutionStop Executor::run(CPUContext& cpu, uint64_t max_instructions) {
    const auto slice = run_slice(cpu, max_instructions);
    if (slice.terminal) {
        return *slice.terminal;
    }
    auto stop = make_stop(
        StopCategory::instruction_budget,
        slice.category == SliceCategory::quantum
            ? "instruction budget exhausted"
            : "execution rescheduled without scheduler",
        cpu);
    snapshot_trace(stop, 0);
    return stop;
}

ExecutionSlice Executor::run_slice(
    CPUContext& cpu, uint64_t absolute_instruction_endpoint) {
    return run_slice(cpu, absolute_instruction_endpoint, 0);
}

ExecutionSlice Executor::run_slice(
    CPUContext& cpu, uint64_t absolute_instruction_endpoint,
    uint32_t active_thread) {
    NlFault fault;
    const auto end = nl_executor_run_slice(handle(this), &cpu,
                                           ::handle(image_.memory),
                                           absolute_instruction_endpoint,
                                           active_thread, &fault);
    return end_slice(cpu, end, fault, active_thread);
}

ExecutionSlice Executor::end_slice(CPUContext& cpu, uint32_t end,
                                   const NlFault& fault,
                                   uint32_t active_thread) {
    const auto terminal = [this, active_thread](ExecutionStop stop) {
        snapshot_trace(stop, active_thread);
        return ExecutionSlice{SliceCategory::terminal, std::move(stop)};
    };
    const auto faulted = [&](const GuestFault& fault) {
        return terminal(with_faulting_word(make_guest_fault_stop(fault, cpu)));
    };
    switch (end) {
    case NL_SLICE_END_QUANTUM:
        return {SliceCategory::quantum, std::nullopt};
    case NL_SLICE_END_RESCHEDULE:
        return {SliceCategory::reschedule, std::nullopt};
    case NL_SLICE_END_EXIT:
        return terminal(make_stop(StopCategory::guest_exit,
                                  "guest requested exit", cpu));
    case NL_SLICE_END_MISSING_IMPORT: {
        auto stop = make_stop(StopCategory::missing_hle,
                              "unimplemented Cafe import", cpu);
        const auto& import = image_.imports.at(cpu.pc);
        stop.module = import.module;
        stop.symbol = import.symbol;
        std::copy_n(cpu.gpr.begin() + 3, stop.argument_gprs.size(),
                    stop.argument_gprs.begin());
        return terminal(std::move(stop));
    }
    case NL_SLICE_END_FAULT:
        return faulted(guest_fault(fault));
    default:
        try {
            std::rethrow_exception(std::exchange(thrown_, nullptr));
        } catch (const GuestFault& thrown) {
            return faulted(thrown);
        }
    }
}
} // namespace nwii::runtime
