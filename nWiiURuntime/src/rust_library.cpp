#include "runtime/rust_library.h"

#include "nl_files.h"
#include "nl_guest.h"
#include "runtime/cafe_runtime.h"
#include "runtime/machine.h"

#include <exception>
#include <span>
#include <string>

namespace nwii::runtime {
namespace {
// A fault waits here until the Rust call has returned.
struct CallContext {
    GuestMemory& memory;
    Machine* machine;
    CPUContext* cpu;
    uint32_t pc;
    HleAction action = HleAction::return_to_lr;
    std::exception_ptr fault;

    template <typename Access> bool attempt(Access access) {
        try {
            access();
            return true;
        } catch (...) {
            fault = std::current_exception();
            return false;
        }
    }
};

MemoryAccess as_access(NlAccess access) {
    switch (access) {
    case NL_ACCESS_WRITE:
        return MemoryAccess::write;
    case NL_ACCESS_EXECUTE:
        return MemoryAccess::execute;
    default:
        return MemoryAccess::read;
    }
}

NlText as_text(std::u8string_view text) {
    return {reinterpret_cast<const uint8_t*>(text.data()), text.size()};
}

std::string as_string(NlText text) {
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}

bool read_memory(void* context, uint32_t address, uint8_t* bytes,
                 uint32_t count) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        call.memory.read_bytes(address, std::span{bytes, count}, call.pc);
    });
}

bool write_memory(void* context, uint32_t address, const uint8_t* bytes,
                  uint32_t count) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        call.memory.write_bytes(address, std::span{bytes, count}, call.pc);
    });
}

bool check_memory(void* context, uint32_t address, uint32_t length,
                  NlAccess access) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        call.memory.validate_range(address, length, call.pc,
                                   as_access(access));
    });
}

void refuse(void* context, NlText reason, uint32_t address, NlAccess access) {
    auto& call = *static_cast<CallContext*>(context);
    call.attempt([&] {
        throw GuestFault(as_string(reason), address, 4, call.pc,
                         as_access(access));
    });
}

uint32_t current_core(void* context) {
    const auto* machine = static_cast<CallContext*>(context)->machine;
    return machine ? machine->current_core_id() : 0;
}

uint32_t current_thread(void* context) {
    const auto* machine = static_cast<CallContext*>(context)->machine;
    return machine ? machine->current_thread_address() : 0;
}

uint64_t current_ticks(void* context) {
    const auto* machine = static_cast<CallContext*>(context)->machine;
    return machine ? machine->current_time_ticks() : 0;
}

void arm_alarm(void* context, uint32_t alarm, uint64_t tick,
               uint64_t period, uint32_t handler) {
    if (auto* machine = static_cast<CallContext*>(context)->machine) {
        machine->arm_alarm(alarm, tick, period, handler);
    }
}

bool disarm_alarm(void* context, uint32_t alarm) {
    auto* machine = static_cast<CallContext*>(context)->machine;
    return machine && machine->disarm_alarm(alarm);
}

void block_current(void* context, uint32_t object) {
    auto& call = *static_cast<CallContext*>(context);
    if (call.machine != nullptr) {
        call.machine->block_current(object);
        call.action = HleAction::reschedule;
    }
}

void wake_waiters(void* context, uint32_t object) {
    if (auto* machine = static_cast<CallContext*>(context)->machine) {
        machine->wake_waiters(object);
    }
}

bool queue_callback(void* context, uint32_t function, uint32_t argument,
                    bool on_caller) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine != nullptr) {
            call.machine->queue_callback(function, argument, !on_caller);
        }
    });
}

bool start_task(void* context, uint32_t function, uint32_t argument) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine != nullptr && call.cpu != nullptr) {
            call.machine->start_task(*call.cpu, function, argument);
            call.action = HleAction::reschedule;
        }
    });
}

bool take_task_result(void* context, uint32_t* out) {
    auto& call = *static_cast<CallContext*>(context);
    if (call.machine == nullptr || out == nullptr) {
        return false;
    }
    return call.machine->take_task_result(*out);
}

bool scheduled(void* context) {
    return static_cast<CallContext*>(context)->machine != nullptr;
}

void sleep_current(void* context, uint64_t ticks) {
    auto& call = *static_cast<CallContext*>(context);
    if (call.machine != nullptr && call.cpu != nullptr) {
        call.machine->sleep_current(ticks);
        call.cpu->pc = call.cpu->lr;
        call.action = HleAction::reschedule;
    }
}

bool pin_core(void* context) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine != nullptr) {
            call.machine->pin_current_core();
        }
    });
}

bool unpin_core(void* context) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine != nullptr) {
            call.machine->unpin_current_core();
        }
    });
}

bool run_hook(void* context, NlHook hook, uint32_t value) {
    return static_cast<CallContext*>(context)->attempt(
        [&] { hook.run(hook.context, value); });
}

NlConsole console_for(CallContext& call) {
    return {.context = &call,
            .read = read_memory,
            .write = write_memory,
            .check = check_memory,
            .refuse = refuse,
            .core = current_core,
            .current_thread = current_thread,
            .ticks = current_ticks,
            .arm_alarm = arm_alarm,
            .disarm_alarm = disarm_alarm,
            .block_current = block_current,
            .wake_waiters = wake_waiters,
            .queue_callback = queue_callback,
            .start_task = start_task,
            .take_task_result = take_task_result,
            .scheduled = scheduled,
            .sleep = sleep_current,
            .pin_core = pin_core,
            .unpin_core = unpin_core,
            .run_hook = run_hook};
}
} // namespace

void call_with_console(GuestMemory& memory, Machine* machine,
                       const std::function<bool(const NlConsole&)>& function,
                       uint32_t pc) {
    CallContext call{memory, machine, nullptr, pc, HleAction::return_to_lr,
                     nullptr};
    if (!function(console_for(call))) {
        std::rethrow_exception(call.fault);
    }
}

void RustLibrary::Free::operator()(NlLibrary* library) const {
    nl_library_free(library);
}

void RustLibrary::register_handlers(CafeRuntime& runtime) {
    NlText module;
    NlText symbol;
    for (size_t index = 0;
         nl_library_name(library_.get(), index, &module, &symbol); ++index) {
        runtime.register_handler(
            as_string(module), as_string(symbol),
            [&runtime, library = library_.get(), index](CPUContext& cpu,
                                                        GuestMemory& memory) {
                CallContext call{memory, runtime.machine(), &cpu, cpu.pc,
                                 HleAction::return_to_lr, nullptr};
                const NlCaller caller{
                    .gpr = cpu.gpr.data(),
                    .fpr = cpu.fpr.front().data(),
                    .lr = cpu.lr,
                    .console = console_for(call)};
                if (!nl_library_call(library, index, &caller)) {
                    std::rethrow_exception(call.fault);
                }
                return call.action;
            });
    }
}

RustLibrary open_files(const std::filesystem::path& title_root,
                       const std::optional<std::filesystem::path>& save_root) {
    const auto title = title_root.u8string();
    const auto save = save_root ? save_root->u8string() : std::u8string{};
    return RustLibrary{
        nl_files_new(as_text(title), save_root ? as_text(save) : NlText{})};
}
} // namespace nwii::runtime
