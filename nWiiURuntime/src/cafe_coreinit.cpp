#include "runtime/cafe_coreinit.h"

#include "nl_coreinit.h"
#include "runtime/cafe_runtime.h"

#include <algorithm>
#include <array>
#include <stdexcept>
#include <string>

namespace nwii::runtime {
namespace {
constexpr uint32_t kErreulaStub = 0xC1000000;
constexpr uint32_t kYaz0Decompress = 0x0275F480;

template <typename Function>
void with_console(GuestMemory& memory, uint32_t pc, Function function) {
    call_with_console(
        memory, nullptr,
        [&](const NlConsole& console) { return function(&console); }, pc);
}

uint32_t heap(GuestMemory& memory, const NlCoreinit* state, NlHeapCall call,
              std::array<uint32_t, 3> arguments, uint32_t pc) {
    uint32_t result = 0;
    with_console(memory, pc, [&](const NlConsole* console) {
        return nl_coreinit_heap(state, console, call, arguments.data(),
                                &result);
    });
    return result;
}

// The lowest address the title imported `symbol` of coreinit at, or zero.
uint32_t import_address(const ExecutionImage& image, const char* symbol) {
    const auto found = std::find_if(
        image.imports.begin(), image.imports.end(), [&](const auto& item) {
            return item.second.module == "coreinit" &&
                   item.second.symbol == symbol;
        });
    return found == image.imports.end() ? 0 : found->first;
}
} // namespace

void CafeCoreinit::Free::operator()(NlCoreinit* state) const {
    nl_coreinit_free(state);
}

CafeCoreinit::CafeCoreinit(
    ExecutionImage& image,
    std::optional<std::filesystem::path> shared_font)
    : image_(image), memory_(image.memory), state_(nl_coreinit_new()),
      library_(nl_coreinit_library(state_.get())),
      dynload_alloc_(nl_coreinit_dynload(state_.get())->alloc),
      dynload_free_(nl_coreinit_dynload(state_.get())->free) {
    constexpr std::array ranges{
        std::pair{abi::kCafeSystemStart, abi::kCafeSystemEnd},
        std::pair{abi::kMem2Heap, abi::kMem2End},
        std::pair{abi::kFgHeap, abi::kFgEnd},
        std::pair{abi::kMem1Heap, abi::kMem1End},
    };
    try {
        for (const auto& [start, end] : ranges) {
            memory_.map(start, end - start, {true, true, false});
        }
    } catch (const std::runtime_error& error) {
        throw std::runtime_error(std::string{"Cafe memory collision: "} +
                                 error.what());
    }

    with_console(memory_, 0, [&](const NlConsole* console) {
        return nl_coreinit_start(state_.get(), console);
    });
    for (const auto& [address, import] : image_.imports) {
        if (import.module == "coreinit" && import.symbol == "_iob") {
            constexpr uint32_t imported_iob_prefix = 0x20;
            // Startup uses three FILE entries; the whole GHS stream table
            // needs the data imports relocated.
            memory_.map(address + imported_iob_prefix, 0x30,
                        {true, true, false});
            memory_.patch32(address, abi::kGhsIob);
        }
    }
    if (shared_font) {
        const auto path = shared_font->u8string();
        switch (nl_coreinit_load_font(
            state_.get(),
            {reinterpret_cast<const uint8_t*>(path.data()), path.size()})) {
        case NL_FONT_STATUS_LOADED:
            break;
        case NL_FONT_STATUS_UNOPENABLE:
            throw std::invalid_argument("cannot open shared font: " +
                                        shared_font->string());
        case NL_FONT_STATUS_INVALID:
            throw std::invalid_argument("invalid shared font: " +
                                        shared_font->string());
        }
    }
}

void CafeCoreinit::register_handlers(CafeRuntime& runtime) {
    image_.imports.try_emplace(
        kErreulaStub, ImportTarget{"erreula", "unrendered_stub"});
    image_.imports.try_emplace(
        kYaz0Decompress, ImportTarget{"runtime", "Yaz0Decompress"});
    nl_coreinit_set_imports(state_.get(),
                            import_address(image_, "OSExitThread"),
                            import_address(image_, "_iob"));
    library_.register_handlers(runtime);
}

uint32_t CafeCoreinit::base_heap(uint32_t type, uint32_t pc) const {
    return heap(memory_, state_.get(), NL_HEAP_CALL_BASE_HEAP, {type}, pc);
}

uint32_t CafeCoreinit::create_expanded_heap(uint32_t base, uint32_t size,
                                            uint32_t flags, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_CREATE_EXPANDED,
                {base, size, flags}, pc);
}

uint32_t CafeCoreinit::destroy_expanded_heap(uint32_t handle, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_DESTROY_EXPANDED,
                {handle}, pc);
}

uint32_t CafeCoreinit::create_frame_heap(uint32_t base, uint32_t size,
                                         uint32_t flags, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_CREATE_FRAME,
                {base, size, flags}, pc);
}

uint32_t CafeCoreinit::destroy_frame_heap(uint32_t handle, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_DESTROY_FRAME, {handle},
                pc);
}

uint32_t CafeCoreinit::allocate_frame(uint32_t handle, uint32_t size,
                                      int32_t alignment, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_ALLOC_FRAME,
                {handle, size, static_cast<uint32_t>(alignment)}, pc);
}

uint32_t CafeCoreinit::frame_allocatable(uint32_t handle, int32_t alignment,
                                         uint32_t pc) const {
    return heap(memory_, state_.get(), NL_HEAP_CALL_FRAME_ALLOCATABLE,
                {handle, static_cast<uint32_t>(alignment)}, pc);
}

uint32_t CafeCoreinit::allocate_expanded(uint32_t handle, uint32_t size,
                                         int32_t alignment, uint32_t pc) {
    return heap(memory_, state_.get(), NL_HEAP_CALL_ALLOC_EXPANDED,
                {handle, size, static_cast<uint32_t>(alignment)}, pc);
}

void CafeCoreinit::free_expanded(uint32_t handle, uint32_t address,
                                 uint32_t pc) {
    heap(memory_, state_.get(), NL_HEAP_CALL_FREE_EXPANDED, {handle, address},
         pc);
}

uint32_t CafeCoreinit::expanded_allocatable(uint32_t handle,
                                            int32_t alignment,
                                            uint32_t pc) const {
    return heap(memory_, state_.get(), NL_HEAP_CALL_EXPANDED_ALLOCATABLE,
                {handle, static_cast<uint32_t>(alignment)}, pc);
}

uint32_t CafeCoreinit::expanded_total_free(uint32_t handle,
                                           uint32_t pc) const {
    return heap(memory_, state_.get(), NL_HEAP_CALL_EXPANDED_TOTAL_FREE,
                {handle}, pc);
}

void CafeCoreinit::init_mutex(uint32_t address, uint32_t pc) {
    with_console(memory_, pc, [&](const NlConsole* console) {
        return nl_coreinit_init_mutex(state_.get(), console, address);
    });
}

void CafeCoreinit::initialize_thread(uint32_t address, uint16_t id,
                                     int32_t priority, uint32_t stack_start,
                                     uint32_t stack_end) {
    memory_.validate(address, abi::kOsThreadSize, 0, MemoryAccess::write);
    with_console(memory_, 0, [&](const NlConsole* console) {
        return nl_coreinit_init_boot_thread(console, address, id, priority,
                                            stack_start, stack_end);
    });
}

void CafeCoreinit::set_thread_state(uint32_t address, uint8_t state) {
    abi::write_u8(memory_, address, abi::kOsThreadStateOffset, state, 0);
}

void CafeCoreinit::cancel_timed_wait(uint32_t thread, uint32_t wait_object) {
    with_console(memory_, 0, [&](const NlConsole* console) {
        return nl_coreinit_cancel_timed_wait(state_.get(), console, thread,
                                             wait_object);
    });
}

uint64_t CafeCoreinit::ticks() const {
    return nl_coreinit_ticks(state_.get());
}

void CafeCoreinit::advance_ticks(uint64_t delta) {
    nl_coreinit_advance_ticks(state_.get(), delta);
}

bool CafeCoreinit::home_button_menu_enabled() const {
    return nl_coreinit_home_button_menu_enabled(state_.get());
}

uint8_t CafeCoreinit::disabled_interrupts_mask() const {
    return nl_coreinit_disabled_interrupts_mask(state_.get());
}

void CafeCoreinit::seed_mutex_for_test(uint32_t address, uint32_t owner,
                                       uint32_t recursion) {
    nl_coreinit_seed_mutex(state_.get(), address, owner, recursion);
}

uint32_t CafeCoreinit::mutex_owner_for_test(uint32_t address) const {
    return nl_coreinit_mutex_owner(state_.get(), address);
}

uint32_t CafeCoreinit::mutex_recursion_for_test(uint32_t address) const {
    return nl_coreinit_mutex_recursion(state_.get(), address);
}

void CafeCoreinit::seed_message_queue_for_test(uint32_t address) {
    nl_coreinit_seed_message_queue(state_.get(), address);
}
} // namespace nwii::runtime
