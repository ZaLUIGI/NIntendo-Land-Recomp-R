#pragma once

#include "runtime/cafe_abi.h"
#include "runtime/execution_image.h"
#include "runtime/rust_library.h"

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>

struct NlCoreinit;

namespace nwii::runtime {
class CafeRuntime;

// The coreinit library, written in Rust (rust-nl/nl-coreinit), and what the
// runtime itself asks of it.
class CafeCoreinit {
public:
    explicit CafeCoreinit(
        ExecutionImage& image,
        std::optional<std::filesystem::path> shared_font = std::nullopt);
    CafeCoreinit(const CafeCoreinit&) = delete;
    CafeCoreinit& operator=(const CafeCoreinit&) = delete;
    CafeCoreinit(CafeCoreinit&&) = delete;
    CafeCoreinit& operator=(CafeCoreinit&&) = delete;

    void register_handlers(CafeRuntime& runtime);

    uint32_t base_heap(uint32_t type, uint32_t pc = 0) const;
    uint32_t create_expanded_heap(uint32_t base, uint32_t size,
                                  uint32_t flags, uint32_t pc);
    uint32_t destroy_expanded_heap(uint32_t handle, uint32_t pc);
    uint32_t create_frame_heap(uint32_t base, uint32_t size, uint32_t flags,
                               uint32_t pc);
    uint32_t destroy_frame_heap(uint32_t handle, uint32_t pc);
    uint32_t allocate_frame(uint32_t handle, uint32_t size,
                            int32_t alignment, uint32_t pc);
    uint32_t frame_allocatable(uint32_t handle, int32_t alignment,
                               uint32_t pc) const;
    uint32_t allocate_expanded(uint32_t handle, uint32_t size,
                               int32_t alignment, uint32_t pc);
    void free_expanded(uint32_t handle, uint32_t address, uint32_t pc);
    uint32_t expanded_allocatable(uint32_t handle, int32_t alignment,
                                  uint32_t pc) const;
    uint32_t expanded_total_free(uint32_t handle, uint32_t pc) const;

    void init_mutex(uint32_t address, uint32_t pc);
    void initialize_thread(uint32_t address, uint16_t id, int32_t priority,
                           uint32_t stack_start, uint32_t stack_end);
    void set_thread_state(uint32_t address, uint8_t state);
    // Takes a thread off the waiters of an object whose timed wait ran out.
    void cancel_timed_wait(uint32_t thread, uint32_t wait_object);

    uint32_t main_thread_address() const { return abi::kMainThread; }
    uint64_t ticks() const;
    void advance_ticks(uint64_t delta);
    bool home_button_menu_enabled() const;
    uint8_t disabled_interrupts_mask() const;

    friend struct CafeCoreinitTestAccess;

private:
    struct Free {
        void operator()(NlCoreinit* state) const;
    };

    void seed_mutex_for_test(uint32_t address, uint32_t owner,
                             uint32_t recursion);
    uint32_t mutex_owner_for_test(uint32_t address) const;
    uint32_t mutex_recursion_for_test(uint32_t address) const;
    void seed_message_queue_for_test(uint32_t address);

    ExecutionImage& image_;
    GuestMemory& memory_;
    std::unique_ptr<NlCoreinit, Free> state_;
    RustLibrary library_;
    const uint32_t& dynload_alloc_;
    const uint32_t& dynload_free_;
};
} // namespace nwii::runtime
