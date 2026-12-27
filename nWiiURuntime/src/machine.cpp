#include "runtime/machine.h"

#include "nl_kernel.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <stdexcept>
#include <utility>

namespace nwii::runtime {
namespace {
constexpr int32_t kMainThreadPriority = 16;
constexpr uint32_t kCallbackStackGap = 0x100;
constexpr uint32_t kStackAlignment = 16;
} // namespace

Machine::Machine(ExecutionImage& image, std::filesystem::path title_root,
                 std::optional<std::filesystem::path> save_root,
                 std::optional<std::filesystem::path> shared_font,
                 const std::map<uint32_t, std::string>& hle_hooks)
    : image_(image), coreinit_(image, std::move(shared_font)),
      files_(open_files(title_root, save_root)),
      cafe_runtime_(image),
      executor_(image), machine_(nl_machine_new()) {
    for (uint32_t core = 0; core < abi::kLockedCacheCoreCount; ++core) {
        image_.memory.map(abi::kLockedCacheBase +
                              core * abi::kLockedCacheCoreStride,
                          abi::kLockedCacheSize, {true, true, false});
    }
    coreinit_.attach_machine(*this);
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
    add(main_thread, main, kMainThreadPriority, NL_MAIN_THREAD_AFFINITY);
    nl_machine_resume(machine_.get(), main_thread);
    coreinit_.initialize_thread(main_thread, 1, kMainThreadPriority,
                                image_.stack_top, image_.stack_base);
    // Its structure now says what the scheduler already knows.
    apply_changes();
    abi::write_u8(image_.memory, coreinit_.main_thread_address(),
                  abi::kOsThreadAttrOffset, NL_MAIN_THREAD_AFFINITY, 0);
}

CPUContext& Machine::main_context() { return context(main_thread_address()); }

uint32_t Machine::main_thread_address() const {
    return coreinit_.main_thread_address();
}

uint32_t Machine::add_thread(CPUContext context, int32_t priority) {
    if (priority < 0 || priority > 31) {
        throw std::invalid_argument("thread priority must be 0..31");
    }
    if (contexts_.size() != 1) {
        throw std::runtime_error("Cafe runtime thread metadata exhausted");
    }
    const uint32_t address = abi::kSecondThread;
    const uint32_t stack = context.gpr[1];
    add(address, std::move(context), priority, 7);
    nl_machine_resume(machine_.get(), address);
    coreinit_.initialize_thread(address, 2, priority, stack, 0);
    apply_changes();
    return address;
}
void Machine::add_suspended_thread(uint32_t address, CPUContext context,
                                   int32_t priority, uint8_t affinity) {
    if (priority < 0 || priority > 31) {
        throw std::invalid_argument("thread priority must be 0..31");
    }
    if (affinity == 0 || (affinity & ~uint8_t{7}) != 0) {
        throw std::invalid_argument("thread affinity must select a Cafe core");
    }
    add(address, std::move(context), priority, affinity);
}

void Machine::add(uint32_t address, CPUContext context, int32_t priority,
                  uint8_t affinity) {
    if (!nl_machine_add(machine_.get(), address, priority, affinity)) {
        throw std::invalid_argument("duplicate Cafe thread");
    }
    contexts_.insert_or_assign(address, std::move(context));
}

bool Machine::has_thread(uint32_t address) const {
    return contexts_.contains(address);
}

void Machine::set_thread_affinity(uint32_t thread_address, uint8_t affinity) {
    if (!nl_machine_set_affinity(machine_.get(), thread_address, affinity)) {
        throw std::invalid_argument("unknown Cafe thread");
    }
}

void Machine::resume_thread(uint32_t thread_address) {
    if (!nl_machine_resume(machine_.get(), thread_address)) {
        throw std::invalid_argument("unknown Cafe thread");
    }
    apply_changes();
}

void Machine::FreeMachine::operator()(NlMachine* machine) const {
    nl_machine_free(machine);
}

void Machine::dump_threads(std::ostream& output) const {
    NlThread item;
    for (size_t index = 0;
         nl_machine_thread_at(machine_.get(), index, &item); ++index) {
        const auto& cpu = context(item.address);
        output << "THREAD address=0x" << std::hex << item.address
               << " pc=0x" << cpu.pc << " lr=0x" << cpu.lr << " entry=0x"
               << image_.memory.read32(item.address + abi::kOsThreadEntryOffset,
                                       cpu.pc)
               << " priority=" << std::dec << item.priority
               << " affinity=" << unsigned(item.affinity)
               << " state=" << unsigned(item.state)
               << " wait=0x" << std::hex << item.wait_object
               << " sleeping=" << item.sleeping << '\n';
    }
}

NlThread Machine::thread(uint32_t address) const {
    NlThread found;
    if (!nl_machine_thread(machine_.get(), address, &found)) {
        throw std::invalid_argument("unknown Cafe thread");
    }
    return found;
}

NlThread Machine::current_thread() const {
    NlThread found;
    if (!nl_machine_current(machine_.get(), &found)) {
        throw std::logic_error("no current Cafe thread");
    }
    return found;
}

CPUContext& Machine::context(uint32_t thread_address) {
    return contexts_.at(thread(thread_address).address);
}

const CPUContext& Machine::context(uint32_t thread_address) const {
    return contexts_.at(thread(thread_address).address);
}

Machine::~Machine() = default;

void Machine::apply_changes() {
    NlChange change;
    while (nl_machine_take_change(machine_.get(), &change)) {
        switch (change.kind) {
        case NL_CHANGE_KIND_STATE:
            coreinit_.set_thread_state(change.address,
                                       static_cast<uint8_t>(change.value));
            break;
        case NL_CHANGE_KIND_TIMED_OUT:
            coreinit_.cancel_timed_wait(change.address,
                                        static_cast<uint32_t>(change.value));
            break;
        case NL_CHANGE_KIND_ALARM_FIRED:
            if (change.value != 0) {
                image_.memory.write64(
                    change.address + abi::kAlarmNextFireOffset, change.value,
                    0);
            } else {
                image_.memory.write32(change.address + abi::kAlarmStateOffset,
                                      0, 0);
            }
            break;
        }
    }
}

uint32_t Machine::callback_return_address() {
    if (callback_return_address_ == 0) {
        const auto found = std::find_if(
            image_.imports.begin(), image_.imports.end(),
            [](const auto& item) {
                return item.second.module == "coreinit" &&
                       item.second.symbol == "OSExitThread";
            });
        if (found == image_.imports.end()) {
            throw std::logic_error("guest callback requires OSExitThread");
        }
        callback_return_address_ = found->first;
    }
    return callback_return_address_;
}

void Machine::queue_callback(uint32_t function, uint32_t argument,
                             bool external) {
    if (function != 0) {
        callback_return_address();
    }
    nl_machine_queue_callback(machine_.get(), function, argument, !external);
}

void Machine::start_task(CPUContext& cpu, uint32_t function,
                         uint32_t argument) {
    const uint32_t address = current_thread().address;
    task_frames_[address].push_back(cpu);
    cpu.pc = function;
    cpu.lr = callback_return_address();
    cpu.gpr[1] = (cpu.gpr[1] - kCallbackStackGap) & ~(kStackAlignment - 1);
    cpu.gpr[3] = argument;
}

bool Machine::take_task_result(uint32_t& out) {
    const uint32_t address = current_thread().address;
    const auto found = task_results_.find(address);
    if (found == task_results_.end()) {
        return false;
    }
    out = found->second;
    task_results_.erase(found);
    return true;
}

void Machine::begin_callback(CPUContext& cpu, uint32_t thread_address,
                             const NlCallback& callback) {
    if (!callback.alarm) {
        cafe_runtime_.prepare_audio_frame(callback.argument);
    }
    if (std::getenv("NWIIU_CALLBACK_TRACE") != nullptr) {
        std::fprintf(stderr,
                     "CALLBACK begin function=%08X thread=%08X saved_pc=%08X "
                     "sp=%08X r3=%08X\n",
                     callback.function, thread_address, cpu.pc, cpu.gpr[1],
                     cpu.gpr[3]);
    }
    callback_saved_context_ = cpu;
    cpu.pc = callback.function;
    cpu.lr = callback_return_address();
    // The interrupted code may be about to use its own frame, or the space
    // just below it, so the callback gets a frame clear of both.
    cpu.gpr[1] = (cpu.gpr[1] - kCallbackStackGap) & ~(kStackAlignment - 1);
    cpu.gpr[3] = callback.argument;
    if (callback.alarm) {
        cpu.gpr[4] = thread_address;
    }
}

void Machine::clear_active_callback() {
    nl_machine_clear_callbacks(machine_.get());
    callback_saved_context_.reset();
}

bool Machine::return_from_callback() {
    NlCallback callback;
    if (!nl_machine_callback(machine_.get(), &callback)) {
        const uint32_t address = current_thread().address;
        const auto found = task_frames_.find(address);
        if (found == task_frames_.end() || found->second.empty()) {
            return false;
        }
        auto& cpu = contexts_.at(address);
        const uint32_t result = cpu.gpr[3];
        const uint64_t instruction_count = cpu.instruction_count;
        cpu = std::move(found->second.back());
        found->second.pop_back();
        if (found->second.empty()) {
            task_frames_.erase(found);
        }
        cpu.instruction_count = instruction_count;
        task_results_[address] = result;
        return true;
    }
    const uint32_t address = current_thread().address;
    auto& cpu = contexts_.at(address);
    if (std::getenv("NWIIU_CALLBACK_TRACE") != nullptr) {
        std::fprintf(stderr,
                     "CALLBACK return thread=%08X callback_pc=%08X "
                     "restore_pc=%08X sp=%08X r3=%08X\n",
                     address, cpu.pc, callback_saved_context_->pc,
                     callback_saved_context_->gpr[1],
                     callback_saved_context_->gpr[3]);
    }
    if (!callback.alarm) {
        cafe_runtime_.capture_audio_frame(callback.argument);
    }
    const uint64_t instruction_count = cpu.instruction_count;
    cpu = std::move(*callback_saved_context_);
    cpu.instruction_count = instruction_count;
    callback_saved_context_.reset();
    nl_machine_end_callback(machine_.get());
    apply_changes();
    return true;
}

ExecutionStop Machine::scheduler_stop(StopCategory category, const char* reason,
                                      uint64_t instruction_count) const {
    ExecutionStop stop;
    stop.category = category;
    stop.reason = reason;
    stop.instruction_count = instruction_count;
    const auto& cpu = context(last_active_thread_ == 0
                                  ? main_thread_address()
                                  : last_active_thread_);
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
    executor_.snapshot_trace(stop, last_active_thread_);
    return stop;
}

ExecutionStop Machine::run(uint64_t global_instruction_budget,
                           uint64_t quantum) {
    if (quantum == 0) {
        throw std::invalid_argument("scheduler quantum must be positive");
    }
    uint64_t executed = 0;
    if (global_instruction_budget == 0) {
        return scheduler_stop(StopCategory::instruction_budget,
                              "global instruction budget exhausted", 0);
    }

    while (executed < global_instruction_budget) {
        const uint64_t ticks = coreinit_.ticks();
        uint64_t now = ticks;
        nl_machine_set_sound_gates(machine_.get(),
                                   cafe_runtime_.sound_protected(),
                                   coreinit_.disabled_interrupts_mask());
        NlTurn turn;
        const bool found = nl_machine_start_turn(machine_.get(), &now, &turn);
        coreinit_.advance_ticks(now - ticks);
        apply_changes();
        if (!found) {
            return scheduler_stop(StopCategory::deadlock,
                                  "Cafe scheduler deadlock", executed);
        }
        auto& cpu = contexts_.at(turn.thread);
        if (turn.callback.function != 0) {
            begin_callback(cpu, turn.thread, turn.callback);
        }
        last_active_thread_ = turn.thread;

        const uint64_t remaining = global_instruction_budget - executed;
        const uint64_t allowance = std::min(quantum, remaining);
        const uint64_t before = cpu.instruction_count;
        slice_start_instruction_count_ = before;
        const uint64_t endpoint =
            before > std::numeric_limits<uint64_t>::max() - allowance
                ? std::numeric_limits<uint64_t>::max()
                : before + allowance;
        auto slice = executor_.run_slice(cpu, endpoint, turn.thread);
        while (slice.category == SliceCategory::quantum &&
               !nl_machine_may_end_turn(machine_.get(), cpu.pc, cpu.lr)) {
            slice = executor_.run_slice(cpu, cpu.instruction_count + 1,
                                        turn.thread);
        }
        const uint64_t delta = cpu.instruction_count - before;
        executed += delta;
        coreinit_.advance_ticks(delta);

        const bool terminal = slice.category == SliceCategory::terminal;
        if (terminal && slice.terminal->category == StopCategory::guest_exit) {
            nl_machine_exit(machine_.get());
        }
        nl_machine_end_turn(machine_.get(), !terminal);
        apply_changes();
        if (terminal) {
            slice.terminal->instruction_count = executed;
            return *slice.terminal;
        }
    }

    return scheduler_stop(StopCategory::instruction_budget,
                          "global instruction budget exhausted", executed);
}

uint32_t Machine::current_thread_address() const {
    return current_thread().address;
}

uint32_t Machine::current_core_id() const {
    current_thread();
    return nl_machine_core(machine_.get());
}

void Machine::pin_current_core() {
    current_thread();
    if (!nl_machine_pin(machine_.get())) {
        throw std::logic_error("Cafe core already pinned");
    }
}

void Machine::unpin_current_core() {
    if (!nl_machine_unpin(machine_.get())) {
        throw std::logic_error("Cafe thread is not pinned to this core");
    }
}

int32_t Machine::current_thread_priority() const {
    return current_thread().priority;
}

uint64_t Machine::current_time_ticks() const {
    NlThread current;
    if (!nl_machine_current(machine_.get(), &current)) {
        return coreinit_.ticks();
    }
    return coreinit_.ticks() + (contexts_.at(current.address).instruction_count -
                                slice_start_instruction_count_);
}

void Machine::block_current(uint32_t wait_object) {
    block_thread(current_thread_address(), wait_object);
}

void Machine::exit_current(int32_t value) {
    const uint32_t address = current_thread_address();
    image_.memory.write32(address + abi::kOsThreadExitValueOffset,
                          static_cast<uint32_t>(value),
                          contexts_.at(address).pc);
    nl_machine_exit(machine_.get());
    wake_waiters(address + abi::kOsThreadJoinQueueOffset);
}

void Machine::block_thread(uint32_t thread_address, uint32_t wait_object) {
    thread(thread_address);
    if (!nl_machine_block(machine_.get(), thread_address, wait_object)) {
        throw std::invalid_argument("cannot block moribund Cafe thread");
    }
    apply_changes();
}

void Machine::wake_thread(uint32_t thread_address) {
    thread(thread_address);
    if (!nl_machine_wake(machine_.get(), thread_address)) {
        throw std::invalid_argument("Cafe thread is not waiting");
    }
    apply_changes();
}

void Machine::wake_waiters(uint32_t wait_object) {
    nl_machine_wake_waiters(machine_.get(), wait_object);
    apply_changes();
}

void Machine::keep_whole(uint32_t start, uint32_t end) {
    nl_machine_keep_whole(machine_.get(), start, end);
}

void Machine::sleep_current(uint64_t delta_ticks) {
    block_current_until(0, delta_ticks);
}

void Machine::block_current_until(uint32_t wait_object,
                                  uint64_t delta_ticks) {
    current_thread();
    nl_machine_block_until(machine_.get(), wait_object,
                           current_time_ticks() + delta_ticks);
    apply_changes();
}

bool Machine::take_wait_timeout(uint32_t thread_address) {
    thread(thread_address);
    return nl_machine_take_timeout(machine_.get(), thread_address);
}

bool Machine::thread_has_ended(uint32_t thread_address) const {
    return thread(thread_address).state == NL_THREAD_STATE_MORIBUND;
}

void Machine::arm_alarm(uint32_t alarm, uint64_t fire_tick, uint64_t period,
                        uint32_t callback) {
    nl_machine_arm_alarm(machine_.get(), alarm, fire_tick, period, callback);
}

bool Machine::disarm_alarm(uint32_t alarm) {
    return nl_machine_disarm_alarm(machine_.get(), alarm);
}
} // namespace nwii::runtime
