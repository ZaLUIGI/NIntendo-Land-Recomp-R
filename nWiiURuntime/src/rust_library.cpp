#include "runtime/rust_library.h"

#include "guest_fault.h"
#include "nl_files.h"
#include "nl_guest.h"
#include "nl_machine.h"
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
    // From a callback that cannot report it, so it is thrown after the call.
    std::exception_ptr scheduler_fault{};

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

bool check_whole(void* context, uint32_t address, uint32_t length,
                 NlAccess access) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        call.memory.validate(address, length, call.pc, as_access(access));
    });
}

void refuse_sized(void* context, NlText reason, uint32_t address,
                  uint32_t width, NlAccess access) {
    auto& call = *static_cast<CallContext*>(context);
    call.attempt([&] {
        throw GuestFault(as_string(reason), address, width, call.pc,
                         as_access(access));
    });
}

uint32_t call_pc(void* context) {
    return static_cast<CallContext*>(context)->pc;
}

bool running_thread(void* context, NlRunning* out) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine != nullptr) {
            *out = {call.machine->current_thread_address(),
                    call.machine->current_core_id(),
                    call.machine->current_thread_priority()};
        }
    });
}

uint32_t float_control(void* context) {
    const auto* cpu = static_cast<CallContext*>(context)->cpu;
    return cpu ? cpu->fpscr : 0;
}

NlThreadStatus thread_state(void* context, uint32_t thread) {
    auto& call = *static_cast<CallContext*>(context);
    NlThreadStatus status = NL_THREAD_STATUS_UNKNOWN;
    call.attempt([&] {
        if (call.machine != nullptr && call.machine->has_thread(thread)) {
            status = call.machine->thread_has_ended(thread)
                         ? NL_THREAD_STATUS_ENDED
                         : NL_THREAD_STATUS_LIVE;
        }
    });
    return status;
}

bool add_suspended_thread(void* context, const NlNewThread* thread) {
    auto& call = *static_cast<CallContext*>(context);
    return call.attempt([&] {
        if (call.machine == nullptr) {
            return;
        }
        CPUContext created;
        created.pc = thread->entry;
        created.lr = thread->lr;
        created.gpr[1] = thread->sp;
        created.gpr[2] = thread->r2;
        created.gpr[3] = thread->argc;
        created.gpr[4] = thread->argv;
        created.gpr[13] = thread->r13;
        created.fpscr = thread->fpscr;
        call.machine->add_suspended_thread(thread->thread, std::move(created),
                                           thread->priority, thread->affinity);
    });
}

// Runs something on the scheduler, if there is one.
template <typename Action> void schedule(void* context, Action action) {
    auto& call = *static_cast<CallContext*>(context);
    if (call.machine != nullptr) {
        try {
            action(call, *call.machine);
        } catch (...) {
            call.scheduler_fault = std::current_exception();
        }
    }
}

void block_current(void* context, uint32_t object) {
    schedule(context, [&](CallContext& call, Machine& machine) {
        machine.block_current(object);
        call.action = HleAction::reschedule;
    });
}

void sleep_current(void* context, uint64_t ticks) {
    schedule(context, [&](CallContext& call, Machine& machine) {
        if (call.cpu != nullptr) {
            machine.sleep_current(ticks);
            call.cpu->pc = call.cpu->lr;
            call.action = HleAction::reschedule;
        }
    });
}

void resume_thread(void* context, uint32_t thread) {
    schedule(context, [&](CallContext&, Machine& machine) {
        machine.resume_thread(thread);
    });
}

void set_affinity(void* context, uint32_t thread, uint8_t affinity) {
    schedule(context, [&](CallContext&, Machine& machine) {
        machine.set_thread_affinity(thread, affinity);
    });
}

void wake_waiters(void* context, uint32_t object) {
    schedule(context, [&](CallContext&, Machine& machine) {
        machine.wake_waiters(object);
    });
}

void block_current_timed(void* context, uint32_t object, uint64_t ticks) {
    schedule(context, [&](CallContext& call, Machine& machine) {
        machine.block_current_until(object, ticks);
        call.action = HleAction::reschedule;
    });
}

bool take_wait_timeout(void* context, uint32_t thread) {
    bool timed_out = false;
    schedule(context, [&](CallContext&, Machine& machine) {
        timed_out = machine.take_wait_timeout(thread);
    });
    return timed_out;
}

void wake_thread(void* context, uint32_t thread) {
    schedule(context, [&](CallContext&, Machine& machine) {
        machine.wake_thread(thread);
    });
}

void leave_thread(void* context, int32_t value) {
    schedule(context, [&](CallContext& call, Machine& machine) {
        if (!machine.return_from_callback()) {
            machine.exit_current(value);
        }
        call.action = HleAction::reschedule;
    });
}

void reschedule(void* context) {
    auto& call = *static_cast<CallContext*>(context);
    if (call.cpu != nullptr) {
        call.cpu->pc = call.cpu->lr;
        call.action = HleAction::reschedule;
    }
}

void stop_title(void* context) {
    static_cast<CallContext*>(context)->action = HleAction::exit;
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
            .run_hook = run_hook,
            .check_whole = check_whole,
            .refuse_sized = refuse_sized,
            .pc = call_pc,
            .running = running_thread,
            .float_control = float_control,
            .thread_state = thread_state,
            .add_suspended_thread = add_suspended_thread,
            .resume_thread = resume_thread,
            .set_affinity = set_affinity,
            .block_current_timed = block_current_timed,
            .take_wait_timeout = take_wait_timeout,
            .wake_thread = wake_thread,
            .leave_thread = leave_thread,
            .reschedule = reschedule,
            .stop_title = stop_title};
}
} // namespace

void call_with_console(GuestMemory& memory, Machine* machine,
                       const std::function<bool(const NlConsole&)>& function,
                       uint32_t pc) {
    CallContext call{memory, machine, nullptr, pc, HleAction::return_to_lr,
                     nullptr};
    const bool made = function(console_for(call));
    if (call.scheduler_fault) {
        std::rethrow_exception(call.scheduler_fault);
    }
    if (!made) {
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
                const bool made = nl_library_call(library, index, &caller);
                if (call.scheduler_fault) {
                    std::rethrow_exception(call.scheduler_fault);
                }
                if (!made) {
                    std::rethrow_exception(call.fault);
                }
                return call.action;
            });
    }
}

void yaz0_decode(CPUContext& cpu, GuestMemory& memory) {
    NlFault fault;
    if (!nl_native_yaz0_decode(&cpu, reinterpret_cast<NlMemory*>(&memory),
                               &fault)) {
        throw guest_fault(fault);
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
