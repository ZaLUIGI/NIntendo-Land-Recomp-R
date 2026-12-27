#include "runtime/machine.h"

#include "scheduler_call.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
constexpr int32_t kMainThreadPriority = 16;

bool find_exit_thread(void* host, uint32_t* address) {
    const auto& imports = static_cast<const ExecutionImage*>(host)->imports;
    const auto found =
        std::find_if(imports.begin(), imports.end(), [](const auto& item) {
            return item.second.module == "coreinit" &&
                   item.second.symbol == "OSExitThread";
        });
    if (found == imports.end()) {
        return false;
    }
    *address = found->first;
    return true;
}
} // namespace

Machine::Machine(ExecutionImage& image, std::filesystem::path title_root,
                 std::optional<std::filesystem::path> save_root,
                 std::optional<std::filesystem::path> shared_font,
                 const std::map<uint32_t, std::string>& hle_hooks)
    : image_(image), coreinit_(image, std::move(shared_font)),
      files_(open_files(title_root, save_root)), cafe_runtime_(image),
      executor_(image),
      scheduler_(nl_scheduler_new(
          {coreinit_.rust_state(), cafe_runtime_.rust_sound(),
           reinterpret_cast<NlExecutor*>(executor_.rust_handle()),
           reinterpret_cast<NlMemory*>(&image.memory), &image,
           find_exit_thread})) {
    for (uint32_t core = 0; core < abi::kLockedCacheCoreCount; ++core) {
        image_.memory.map(abi::kLockedCacheBase +
                              core * abi::kLockedCacheCoreStride,
                          abi::kLockedCacheSize, {true, true, false});
    }
    cafe_runtime_.attach_machine(*this);
    coreinit_.register_handlers(cafe_runtime_);
    files_.register_handlers(cafe_runtime_);
    cafe_runtime_.register_imports(executor_);
    for (const auto& [address, name] : hle_hooks) {
        const NativeThunk thunk = find_native_hook(name);
        if (thunk == nullptr) {
            throw std::runtime_error("unknown HLE hook '" + name + "'");
        }
        executor_.register_patch(address, thunk);
    }

    CPUContext main;
    initialize_cpu(image_, main);
    const uint32_t main_thread = coreinit_.main_thread_address();
    ask(nl_scheduler_add_ready, scheduler_.get(), main_thread, &main,
        kMainThreadPriority, NL_MAIN_THREAD_AFFINITY);
    coreinit_.initialize_thread(main_thread, 1, kMainThreadPriority,
                                image_.stack_top, image_.stack_base);
    // Its structure now says what the scheduler already knows.
    ask(nl_scheduler_apply_changes, scheduler_.get());
    abi::write_u8(image_.memory, main_thread, abi::kOsThreadAttrOffset,
                  NL_MAIN_THREAD_AFFINITY, 0);
}

Machine::~Machine() = default;

void Machine::FreeScheduler::operator()(NlScheduler* scheduler) const {
    nl_scheduler_free(scheduler);
}

CPUContext& Machine::main_context() { return context(main_thread_address()); }

uint32_t Machine::main_thread_address() const {
    return coreinit_.main_thread_address();
}

void Machine::keep_whole(uint32_t start, uint32_t end) {
    nl_scheduler_keep_whole(scheduler_.get(), start, end);
}

ExecutionStop Machine::scheduler_stop(StopCategory category, const char* reason,
                                      uint64_t instruction_count) const {
    ExecutionStop stop;
    stop.category = category;
    stop.reason = reason;
    stop.instruction_count = instruction_count;
    const uint32_t last = nl_scheduler_last_thread(scheduler_.get());
    const auto& cpu = context(last == 0 ? main_thread_address() : last);
    stop.pc = cpu.pc;
    stop.lr = cpu.lr;
    stop.history_size = cpu.history_size;
    const size_t oldest =
        (cpu.history_cursor + cpu.pc_history.size() - cpu.history_size) %
        cpu.pc_history.size();
    for (size_t index = 0; index < cpu.history_size; ++index) {
        stop.history[index] =
            cpu.pc_history[(oldest + index) % cpu.pc_history.size()];
    }
    executor_.snapshot_trace(stop, last);
    return stop;
}

ExecutionStop Machine::run(uint64_t global_instruction_budget,
                           uint64_t quantum) {
    const NlRunEnd end =
        nl_scheduler_run(scheduler_.get(), global_instruction_budget, quantum);
    switch (end.kind) {
    case NL_RUN_END_KIND_BUDGET:
        return scheduler_stop(StopCategory::instruction_budget,
                              "global instruction budget exhausted",
                              end.executed);
    case NL_RUN_END_KIND_DEADLOCK:
        return scheduler_stop(StopCategory::deadlock, "Cafe scheduler deadlock",
                              end.executed);
    case NL_RUN_END_KIND_FAILED:
        check(scheduler_.get(), end.status);
        break;
    default:
        break;
    }
    // Anything but a stop leaves here as an exception, with the turn open.
    auto slice = executor_.end_slice(*static_cast<CPUContext*>(end.cpu),
                                     end.slice, end.fault, end.thread);
    uint64_t executed = 0;
    ask(nl_scheduler_finish_turn, scheduler_.get(), &executed);
    slice.terminal->instruction_count = executed;
    return *slice.terminal;
}

uint64_t Machine::current_time_ticks() const {
    return nl_scheduler_ticks(scheduler_.get());
}

void Machine::queue_callback(uint32_t function, uint32_t argument,
                             bool external) {
    ask(nl_scheduler_queue_callback, scheduler_.get(), function, argument,
        external);
}

void Machine::start_task(CPUContext& cpu, uint32_t function,
                         uint32_t argument) {
    ask(nl_scheduler_start_task, scheduler_.get(), &cpu, function, argument);
}

bool Machine::take_task_result(uint32_t& out) {
    bool found = false;
    ask(nl_scheduler_take_task_result, scheduler_.get(), &out, &found);
    return found;
}

bool Machine::return_from_callback() {
    bool ended = false;
    ask(nl_scheduler_return_from_callback, scheduler_.get(), &ended);
    return ended;
}

void Machine::clear_active_callback() {
    nl_scheduler_clear_callbacks(scheduler_.get());
}

void Machine::arm_alarm(uint32_t alarm, uint64_t fire_tick, uint64_t period,
                        uint32_t callback) {
    nl_scheduler_arm_alarm(scheduler_.get(), alarm, fire_tick, period,
                           callback);
}

bool Machine::disarm_alarm(uint32_t alarm) {
    return nl_scheduler_disarm_alarm(scheduler_.get(), alarm);
}
} // namespace nwii::runtime
