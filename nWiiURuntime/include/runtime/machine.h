#pragma once

#include "runtime/cafe_coreinit.h"
#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "runtime/rust_library.h"
#include "runtime/native_hooks.h"

#include <cstdint>
#include <filesystem>
#include <map>
#include <memory>
#include <optional>
#include <ostream>
#include <string>
#include <vector>

struct NlMachine;
struct NlThread;
struct NlCallback;

namespace nwii::runtime {
inline constexpr uint64_t kSchedulerQuantum = 10000;

class Machine {
public:
    // `hle_hooks` maps a guest address to the name of a native replacement
    // (see native_hooks.h). It defaults to the WWHD set so that call sites
    // predating game profiles behave unchanged; an unknown name throws here
    // rather than quietly never firing.
    explicit Machine(
        ExecutionImage& image, std::filesystem::path title_root = {},
        std::optional<std::filesystem::path> save_root = std::nullopt,
        std::optional<std::filesystem::path> shared_font = std::nullopt,
        const std::map<uint32_t, std::string>& hle_hooks =
            default_hle_hooks());
    ~Machine();
    Machine(const Machine&) = delete;
    Machine& operator=(const Machine&) = delete;
    Machine(Machine&&) = delete;
    Machine& operator=(Machine&&) = delete;

    CPUContext& main_context();
    uint32_t main_thread_address() const;
    uint32_t add_thread(CPUContext context, int32_t priority);
    void add_suspended_thread(uint32_t address, CPUContext context,
                              int32_t priority, uint8_t affinity);
    bool has_thread(uint32_t address) const;
    // No turn ends in the code from `start` up to `end`, nor in a function it
    // calls directly, unless the thread has to wait.
    void keep_whole(uint32_t start, uint32_t end);
    void set_thread_affinity(uint32_t thread_address, uint8_t affinity);
    void resume_thread(uint32_t thread_address);
    CPUContext& context(uint32_t thread_address);
    const CPUContext& context(uint32_t thread_address) const;

    ExecutionStop run(uint64_t global_instruction_budget,
                      uint64_t quantum);

    CafeCoreinit& coreinit() { return coreinit_; }
    const CafeCoreinit& coreinit() const { return coreinit_; }
    CafeRuntime& cafe_runtime() { return cafe_runtime_; }
    const CafeRuntime& cafe_runtime() const { return cafe_runtime_; }
    Executor& executor() { return executor_; }

    uint32_t current_thread_address() const;
    uint32_t current_core_id() const;
    void pin_current_core();
    void unpin_current_core();
    int32_t current_thread_priority() const;
    uint64_t current_time_ticks() const;
    void queue_callback(uint32_t function, uint32_t argument,
                        bool external = false);
    void start_task(CPUContext& cpu, uint32_t function, uint32_t argument);
    bool take_task_result(uint32_t& out);
    bool return_from_callback();
    void clear_active_callback();
    void block_current(uint32_t wait_object);
    void exit_current(int32_t value);
    void block_thread(uint32_t thread_address, uint32_t wait_object);
    void wake_thread(uint32_t thread_address);
    void wake_waiters(uint32_t wait_object);
    void sleep_current(uint64_t delta_ticks);
    // Waits on `wait_object` like block_current, but wakes the thread by
    // itself once `delta_ticks` have passed.
    void block_current_until(uint32_t wait_object, uint64_t delta_ticks);
    // True once, after the thread's timed wait ended at its deadline.
    bool take_wait_timeout(uint32_t thread_address);
    bool thread_has_ended(uint32_t thread_address) const;
    // Arming an alarm that is already armed replaces its time.
    void arm_alarm(uint32_t alarm, uint64_t fire_tick, uint64_t period,
                   uint32_t callback);
    bool disarm_alarm(uint32_t alarm);
    void dump_threads(std::ostream& output) const;

private:
    NlThread thread(uint32_t address) const;
    NlThread current_thread() const;
    void add(uint32_t address, CPUContext context, int32_t priority,
             uint8_t affinity);
    // Writes what the scheduler changed to the title's memory.
    void apply_changes();
    void begin_callback(CPUContext& cpu, uint32_t thread_address,
                        const NlCallback& callback);
    uint32_t callback_return_address();
    ExecutionStop scheduler_stop(StopCategory category, const char* reason,
                                 uint64_t instruction_count) const;

    struct FreeMachine {
        void operator()(NlMachine* machine) const;
    };

    ExecutionImage& image_;
    CafeCoreinit coreinit_;
    RustLibrary files_;
    CafeRuntime cafe_runtime_;
    Executor executor_;
    std::unique_ptr<NlMachine, FreeMachine> machine_;
    // A running thread keeps a reference to its context while others are added.
    std::map<uint32_t, CPUContext> contexts_;
    uint64_t slice_start_instruction_count_{};
    uint32_t last_active_thread_{};
    std::optional<CPUContext> callback_saved_context_;
    std::map<uint32_t, std::vector<CPUContext>> task_frames_;
    std::map<uint32_t, uint32_t> task_results_;
    uint32_t callback_return_address_{};
};
} // namespace nwii::runtime
