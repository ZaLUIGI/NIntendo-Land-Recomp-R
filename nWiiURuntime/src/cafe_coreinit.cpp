#include "runtime/cafe_coreinit.h"

#include "nl_coreinit.h"
#include "runtime/cafe_runtime.h"
#include "runtime/machine.h"
#include "runtime/rust_library.h"

#include <algorithm>
#include <array>
#include <limits>
#include <fstream>
#include <stdexcept>
#include <iterator>
#include <string>

namespace nwii::runtime {
namespace {
constexpr uint32_t kErreulaHandle = 0x45525245;
constexpr uint32_t kSwkbdHandle = 0x53574B42;
constexpr uint32_t kErreulaStub = 0xC1000000;
constexpr uint32_t kYaz0Decompress = 0x0275F480;

template <size_t Size>
bool guest_string_equals(GuestMemory& memory, uint32_t address,
                         const char (&expected)[Size], uint32_t pc) {
    for (size_t index = 0; index < Size; ++index) {
        if (memory.read8(address + static_cast<uint32_t>(index), pc) !=
            static_cast<uint8_t>(expected[index])) {
            return false;
        }
    }
    return true;
}

constexpr uint32_t kCalendarTimeSize = 0x28;
constexpr uint32_t kMainCoreId = 1;

template <typename Function>
void with_coreinit(GuestMemory& memory, uint32_t pc, Function function) {
    call_with_console(
        memory, nullptr,
        [&](const NlConsole& console) {
            NlConsole mutable_console = console;
            return function(&mutable_console);
        },
        pc);
}
void wake_thread_callback(void* context, uint32_t thread) {
    static_cast<Machine*>(context)->wake_thread(thread);
}

HleAction apply_sync(const NlSyncResult& result, CPUContext& cpu,
                     Machine& machine) {
    switch (result.outcome) {
    case NL_SYNC_OUTCOME_RETURN:
        if (result.write_r3) {
            cpu.gpr[3] = result.return_value;
        }
        return HleAction::return_to_lr;
    case NL_SYNC_OUTCOME_BLOCK:
        machine.block_current(result.wait_object);
        return HleAction::reschedule;
    case NL_SYNC_OUTCOME_BLOCK_TIMED:
        machine.block_current_until(result.wait_object, result.timeout_ticks);
        return HleAction::reschedule;
    case NL_SYNC_OUTCOME_RESCHEDULE:
        if (result.write_r3) {
            cpu.gpr[3] = result.return_value;
        }
        cpu.pc = cpu.lr;
        return HleAction::reschedule;
    }
    return HleAction::return_to_lr;
}
} // namespace

void CafeCoreinit::HeapsDeleter::operator()(Heaps* heaps) const {
    nl_heaps_free(heaps);
}

void CafeCoreinit::SyncDeleter::operator()(Sync* sync) const {
    nl_sync_free(sync);
}

void CafeCoreinit::seed_mutex_for_test(uint32_t address, uint32_t owner,
                                       uint32_t recursion) {
    nl_sync_seed_mutex(sync_.get(), address, owner, recursion);
}

uint32_t CafeCoreinit::mutex_owner_for_test(uint32_t address) const {
    return nl_sync_mutex_owner(sync_.get(), address);
}

uint32_t CafeCoreinit::mutex_recursion_for_test(uint32_t address) const {
    return nl_sync_mutex_recursion(sync_.get(), address);
}

void CafeCoreinit::seed_message_queue_for_test(uint32_t address) {
    nl_sync_seed_message_queue(sync_.get(), address);
}

CafeCoreinit::CafeCoreinit(
    ExecutionImage& image,
    std::optional<std::filesystem::path> shared_font)
    : image_(image), memory_(image.memory), heaps_(nl_heaps_new()),
      sync_(nl_sync_new()) {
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

    with_coreinit(memory_, 0, [&](NlConsole* console) {
        return nl_heaps_write_base_headers(heaps_.get(), console);
    });
    init_mutex(abi::kGhsMutex, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 0, abi::kBusClockSpeed, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 4, abi::kCoreClockSpeed, 0);
    abi::write_u64(memory_, abi::kOsSystemInfo, 8, 0, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 0x10, 512 * 1024, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 0x14, 2 * 1024 * 1024, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 0x18, 512 * 1024, 0);
    abi::write_u32(memory_, abi::kOsSystemInfo, 0x1C, 5, 0);
    for (const auto& [address, import] : image_.imports) {
        if (import.module == "coreinit" && import.symbol == "_iob") {
            constexpr uint32_t imported_iob_prefix = 0x20;
            // ponytail: startup uses three FILE entries; fully relocate data
            // imports before supporting the complete GHS stream table.
            memory_.map(address + imported_iob_prefix, 0x30,
                        {true, true, false});
            memory_.patch32(address, abi::kGhsIob);
        }
    }
    if (shared_font) {
        std::ifstream input(*shared_font, std::ios::binary);
        if (!input) {
            throw std::invalid_argument("cannot open shared font: " +
                                        shared_font->string());
        }
        shared_font_.assign(std::istreambuf_iterator<char>{input},
                            std::istreambuf_iterator<char>{});
        if (shared_font_.empty() ||
            shared_font_.size() > std::numeric_limits<uint32_t>::max()) {
            throw std::invalid_argument("invalid shared font: " +
                                        shared_font->string());
        }
    }
}

void CafeCoreinit::attach_machine(Machine& machine) { machine_ = &machine; }

[[noreturn]] void CafeCoreinit::fault(const char* reason, uint32_t address,
                                      uint32_t width, uint32_t pc,
                                      MemoryAccess access) const {
    throw GuestFault(reason, address, width, pc, access);
}

bool& CafeCoreinit::interrupt_state(uint32_t pc) {
    if (machine_ == nullptr || machine_->current_core_id() >= 3) {
        fault("interrupt state requires Cafe core", pc, 4, pc);
    }
    return interrupts_enabled_[machine_->current_core_id()];
}

void CafeCoreinit::validate_range(uint32_t address, uint32_t size, uint32_t pc,
                                  MemoryAccess access) const {
    memory_.validate(address, size, pc, access);
}

uint32_t CafeCoreinit::base_heap(uint32_t type, uint32_t pc) const {
    uint32_t handle = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_base_heap(console, type, &handle);
    });
    return handle;
}

uint32_t CafeCoreinit::create_expanded_heap(uint32_t base, uint32_t size,
                                            uint32_t flags, uint32_t pc) {
    uint32_t handle = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_create_expanded(heaps_.get(), console, base, size,
                                        flags, &handle);
    });
    return handle;
}

uint32_t CafeCoreinit::destroy_expanded_heap(uint32_t handle, uint32_t pc) {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_destroy_expanded(heaps_.get(), console, handle, &out);
    });
    return out;
}

uint32_t CafeCoreinit::create_frame_heap(uint32_t base, uint32_t size,
                                         uint32_t flags, uint32_t pc) {
    uint32_t handle = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_create_frame(heaps_.get(), console, base, size, flags,
                                     &handle);
    });
    return handle;
}

uint32_t CafeCoreinit::destroy_frame_heap(uint32_t handle, uint32_t pc) {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_destroy_frame(heaps_.get(), console, handle, &out);
    });
    return out;
}

uint32_t CafeCoreinit::allocate_frame(uint32_t handle, uint32_t size,
                                      int32_t alignment, uint32_t pc) {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_alloc_frame(heaps_.get(), console, handle, size,
                                    alignment, &out);
    });
    return out;
}

uint32_t CafeCoreinit::frame_allocatable(uint32_t handle, int32_t alignment,
                                         uint32_t pc) const {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_frame_allocatable(heaps_.get(), console, handle,
                                          alignment, &out);
    });
    return out;
}

uint32_t CafeCoreinit::allocate_expanded(uint32_t handle, uint32_t size,
                                         int32_t alignment, uint32_t pc) {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_alloc_expanded(heaps_.get(), console, handle, size,
                                       alignment, &out);
    });
    return out;
}

void CafeCoreinit::free_expanded(uint32_t handle, uint32_t address,
                                 uint32_t pc) {
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_free_expanded(heaps_.get(), console, handle, address);
    });
}

uint32_t CafeCoreinit::expanded_allocatable(uint32_t handle,
                                            int32_t alignment,
                                            uint32_t pc) const {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_expanded_allocatable(heaps_.get(), console, handle,
                                             alignment, &out);
    });
    return out;
}

uint32_t CafeCoreinit::expanded_total_free(uint32_t handle,
                                           uint32_t pc) const {
    uint32_t out = 0;
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_heaps_expanded_total_free(heaps_.get(), console, handle,
                                            &out);
    });
    return out;
}

void CafeCoreinit::initialize_thread(uint32_t address, uint16_t id,
                                     int32_t priority, uint32_t stack_start,
                                     uint32_t stack_end) {
    validate_range(address, abi::kOsThreadSize, 0, MemoryAccess::write);
    abi::write_u64(memory_, address, abi::kOsContextTagOffset,
                   abi::kOsContextTag, 0);
    abi::write_u32(memory_, address, abi::kOsThreadTagOffset,
                   abi::kOsThreadTag, 0);
    abi::write_u8(memory_, address, abi::kOsThreadStateOffset,
                  abi::kThreadReady, 0);
    abi::write_u8(memory_, address, abi::kOsThreadAttrOffset, 7, 0);
    abi::write_u16(memory_, address, abi::kOsThreadIdOffset, id, 0);
    abi::write_u32(memory_, address, abi::kOsThreadPriorityOffset,
                   static_cast<uint32_t>(priority + 64), 0);
    abi::write_u32(memory_, address, abi::kOsThreadBasePriorityOffset,
                   static_cast<uint32_t>(priority + 64), 0);
    abi::write_u32(memory_, address, abi::kOsThreadStackStartOffset,
                   stack_start, 0);
    abi::write_u32(memory_, address, abi::kOsThreadStackEndOffset, stack_end,
                   0);
    abi::write_u32(memory_, address, abi::kOsThreadTypeOffset, 2, 0);
}

void CafeCoreinit::set_thread_state(uint32_t address, uint8_t state) {
    abi::write_u8(memory_, address, abi::kOsThreadStateOffset, state, 0);
}

void CafeCoreinit::init_mutex(uint32_t address, uint32_t pc) {
    if ((address & 3) != 0) {
        fault("invalid mutex alignment", address, abi::kOsMutexSize, pc);
    }
    validate_range(address, abi::kOsMutexSize, pc, MemoryAccess::write);
    with_coreinit(memory_, pc, [&](NlConsole* console) {
        return nl_sync_init_mutex(sync_.get(), console, address);
    });
}

HleAction CafeCoreinit::lock_mutex(uint32_t address, CPUContext& cpu) {
    if ((address & 3) != 0) {
        fault("invalid mutex alignment", address, abi::kOsMutexSize, cpu.pc);
    }
    validate_range(address, abi::kOsMutexSize, cpu.pc, MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("mutex requires Cafe scheduler", address, abi::kOsMutexSize,
              cpu.pc);
    }
    NlSyncResult result{};
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_lock_mutex(sync_.get(), console, address,
                                  machine_->current_thread_address(),
                                  machine_->current_thread_priority(),
                                  &result);
    });
    return apply_sync(result, cpu, *machine_);
}

HleAction CafeCoreinit::try_lock_mutex(uint32_t address, CPUContext& cpu) {
    if ((address & 3) != 0) {
        fault("invalid mutex alignment", address, abi::kOsMutexSize, cpu.pc);
    }
    validate_range(address, abi::kOsMutexSize, cpu.pc, MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("mutex requires Cafe scheduler", address, abi::kOsMutexSize,
              cpu.pc);
    }
    validate_range(address, abi::kOsMutexSize, cpu.pc, MemoryAccess::write);
    uint32_t locked = 0;
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_try_lock_mutex(sync_.get(), console, address,
                                      machine_->current_thread_address(),
                                      &locked);
    });
    cpu.gpr[3] = locked;
    return HleAction::return_to_lr;
}

HleAction CafeCoreinit::unlock_mutex(uint32_t address, CPUContext& cpu) {
    if ((address & 3) != 0) {
        fault("invalid mutex alignment", address, abi::kOsMutexSize, cpu.pc);
    }
    validate_range(address, abi::kOsMutexSize, cpu.pc, MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("mutex unlock by non-owner", address, abi::kOsMutexSize,
              cpu.pc);
    }
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_unlock_mutex(sync_.get(), console, address,
                                    machine_->current_thread_address(),
                                    machine_, wake_thread_callback);
    });
    return HleAction::return_to_lr;
}

uint32_t CafeCoreinit::pointer_to_mutex(CPUContext& cpu,
                                        GuestMemory& memory) const {
    const uint32_t pointer = cpu.gpr[3];
    if ((pointer & 3) != 0) {
        fault("invalid GHS mutex pointer alignment", pointer, 4, cpu.pc);
    }
    validate_range(pointer, 4, cpu.pc, MemoryAccess::read);
    return memory.read32(pointer, cpu.pc);
}

HleAction CafeCoreinit::wait_event(CPUContext& cpu, bool timed) {
    validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc, MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("event requires Cafe scheduler", cpu.gpr[3], abi::kOsEventSize,
              cpu.pc);
    }
    validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc, MemoryAccess::write);
    const uint32_t current = machine_->current_thread_address();
    const uint64_t timeout_nanoseconds =
        uint64_t{cpu.gpr[5]} << 32 | cpu.gpr[6];
    const bool timed_out = timed && machine_->take_wait_timeout(current);
    NlSyncResult result{};
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_wait_event(sync_.get(), console, cpu.gpr[3], current,
                                  machine_->current_thread_priority(), timed,
                                  timeout_nanoseconds, timed_out, &result);
    });
    return apply_sync(result, cpu, *machine_);
}

void CafeCoreinit::cancel_timed_wait(uint32_t thread, uint32_t wait_object) {
    with_coreinit(memory_, 0, [&](NlConsole* console) {
        return nl_sync_cancel_timed_wait(sync_.get(), console, thread,
                                         wait_object);
    });
}

HleAction CafeCoreinit::join_thread(CPUContext& cpu) {
    const uint32_t thread = cpu.gpr[3];
    const uint32_t exit_value_out = cpu.gpr[4];
    if (machine_ == nullptr || !machine_->has_thread(thread)) {
        fault("unknown Cafe thread", thread, abi::kOsThreadSize, cpu.pc);
    }
    if (!machine_->thread_has_ended(thread)) {
        if ((abi::read_u8(memory_, thread, abi::kOsThreadAttrOffset,
                          cpu.pc) &
             abi::kOsThreadAttrDetached) != 0) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        }
        machine_->block_current(thread + abi::kOsThreadJoinQueueOffset);
        return HleAction::reschedule;
    }
    if (exit_value_out != 0) {
        memory_.write32(exit_value_out,
                        abi::read_u32(memory_, thread,
                                      abi::kOsThreadExitValueOffset, cpu.pc),
                        cpu.pc);
    }
    cpu.gpr[3] = 1;
    return HleAction::return_to_lr;
}

HleAction CafeCoreinit::signal_event(CPUContext& cpu, bool all) {
    validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc, MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("event requires Cafe scheduler", cpu.gpr[3], abi::kOsEventSize,
              cpu.pc);
    }
    validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc, MemoryAccess::write);
    NlSyncResult result{};
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_signal_event(sync_.get(), console, cpu.gpr[3], all,
                                    machine_, wake_thread_callback, &result);
    });
    return apply_sync(result, cpu, *machine_);
}

HleAction CafeCoreinit::send_message(CPUContext& cpu) {
    validate_range(cpu.gpr[3], abi::kOsMessageQueueSize, cpu.pc,
                   MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("message queue requires Cafe scheduler", cpu.gpr[3],
              abi::kOsMessageQueueSize, cpu.pc);
    }
    validate_range(cpu.gpr[3], abi::kOsMessageQueueSize, cpu.pc,
                   MemoryAccess::write);
    NlSyncResult result{};
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_send_message(sync_.get(), console, cpu.gpr[3],
                                    cpu.gpr[4], cpu.gpr[5],
                                    machine_->current_thread_address(),
                                    machine_->current_thread_priority(),
                                    machine_, wake_thread_callback, &result);
    });
    return apply_sync(result, cpu, *machine_);
}

HleAction CafeCoreinit::receive_message(CPUContext& cpu) {
    validate_range(cpu.gpr[3], abi::kOsMessageQueueSize, cpu.pc,
                   MemoryAccess::read);
    if (machine_ == nullptr) {
        fault("message queue requires Cafe scheduler", cpu.gpr[3],
              abi::kOsMessageQueueSize, cpu.pc);
    }
    validate_range(cpu.gpr[3], abi::kOsMessageQueueSize, cpu.pc,
                   MemoryAccess::write);
    NlSyncResult result{};
    with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_sync_receive_message(
            sync_.get(), console, cpu.gpr[3], cpu.gpr[4], cpu.gpr[5],
            machine_->current_thread_address(),
            machine_->current_thread_priority(), machine_,
            wake_thread_callback, &result);
    });
    return apply_sync(result, cpu, *machine_);
}

void CafeCoreinit::register_handlers(CafeRuntime& runtime) {
    image_.imports.try_emplace(
        kErreulaStub, ImportTarget{"erreula", "unrendered_stub"});
    runtime.register_handler(
        "erreula", "unrendered_stub",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    image_.imports.try_emplace(
        kYaz0Decompress, ImportTarget{"runtime", "Yaz0Decompress"});
    runtime.register_handler(
        "runtime", "Yaz0Decompress",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_yaz0_decompress(console, cpu.gpr[3],
                                                   cpu.gpr[4]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMAllocFromDefaultHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = allocate_expanded(abi::kMem2Heap, cpu.gpr[3], 8,
                                           cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMAllocFromDefaultHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = allocate_expanded(
                abi::kMem2Heap, cpu.gpr[3], static_cast<int32_t>(cpu.gpr[4]),
                cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMFreeToDefaultHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            free_expanded(abi::kMem2Heap, cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMCreateExpHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = create_expanded_heap(cpu.gpr[3], cpu.gpr[4],
                                              cpu.gpr[5], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMDestroyExpHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = destroy_expanded_heap(cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMAllocFromExpHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = allocate_expanded(
                cpu.gpr[3], cpu.gpr[4], static_cast<int32_t>(cpu.gpr[5]),
                cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMFreeToExpHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[4] != 0) {
                free_expanded(cpu.gpr[3], cpu.gpr[4], cpu.pc);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMCreateFrmHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] =
                create_frame_heap(cpu.gpr[3], cpu.gpr[4], cpu.gpr[5], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMDestroyFrmHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = destroy_frame_heap(cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMAllocFromFrmHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = allocate_frame(cpu.gpr[3], cpu.gpr[4],
                                        static_cast<int32_t>(cpu.gpr[5]),
                                        cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMGetAllocatableSizeForExpHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = expanded_allocatable(
                cpu.gpr[3], static_cast<int32_t>(cpu.gpr[4]), cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMGetAllocatableSizeForFrmHeapEx",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = frame_allocatable(
                cpu.gpr[3], static_cast<int32_t>(cpu.gpr[4]), cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMGetBaseHeapHandle",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = base_heap(cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "MEMGetTotalFreeSizeForExpHeap",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = expanded_total_free(cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSBlockMove",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memmove(console, cpu.gpr[3], cpu.gpr[4],
                                           cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSBlockSet",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memset(console, cpu.gpr[3],
                                          static_cast<uint8_t>(cpu.gpr[4]),
                                          cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSMemoryBarrier",
        [](CPUContext&, GuestMemory&) { return HleAction::return_to_lr; });
    runtime.register_handler(
        "coreinit", "DCZeroRange",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memset(console, cpu.gpr[3], 0, cpu.gpr[4]);
            });
            return HleAction::return_to_lr;
        });
    const auto flush_range = [](CPUContext& cpu, GuestMemory& memory) {
        // The host runtime has unified CPU/GPU memory and no emulated data
        // cache, so Cafe cache range operations only preflight their source.
        memory.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                              MemoryAccess::read);
        return HleAction::return_to_lr;
    };
    runtime.register_handler("coreinit", "DCFlushRange", flush_range);
    runtime.register_handler("coreinit", "DCFlushRangeNoSync", flush_range);
    runtime.register_handler("coreinit", "DCStoreRange", flush_range);
    runtime.register_handler("coreinit", "DCStoreRangeNoSync", flush_range);
    runtime.register_handler("coreinit", "DCInvalidateRange", flush_range);
    runtime.register_handler(
        "coreinit", "OSIsAddressRangeDCValid",
        [](CPUContext& cpu, GuestMemory&) {
            constexpr uint32_t kInvalidBegin = 0xE8000000;
            constexpr uint32_t kInvalidEnd = 0xEC000000;
            const uint32_t begin = cpu.gpr[3];
            const uint32_t end = begin + cpu.gpr[4] - 1;
            cpu.gpr[3] = (begin < kInvalidBegin && end < kInvalidBegin) ||
                         (begin > kInvalidEnd && end > kInvalidEnd);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "UCOpen",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "UCClose",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "UCReadSysConfig",
        [](CPUContext& cpu, GuestMemory& memory) {
            constexpr uint32_t setting_size = 0x54;
            constexpr char language_key[] = "cafe.language";
            constexpr char country_key[] = "cafe.cntry_reg";
            constexpr uint32_t language_english = 1;
            constexpr uint32_t country_united_states = 49;
            constexpr char parental_prefix[] = "p_acct1.";
            const uint32_t count = cpu.gpr[4];
            const uint32_t settings = cpu.gpr[5];
            if (cpu.gpr[3] != 1) {
                cpu.gpr[3] = 0xFFFFFFFFu;
                return HleAction::return_to_lr;
            }
            if (count > std::numeric_limits<uint32_t>::max() / setting_size) {
                throw GuestFault("invalid UCReadSysConfig count", settings,
                                 count, cpu.pc, MemoryAccess::read);
            }
            memory.validate_range(settings, count * setting_size, cpu.pc,
                                  MemoryAccess::read);
            memory.validate_range(settings, count * setting_size, cpu.pc,
                                  MemoryAccess::write);
            const auto matches = [&](uint32_t setting, const char* key,
                                     size_t size) {
                for (size_t ch = 0; ch < size; ++ch) {
                    if (memory.read8(setting + static_cast<uint32_t>(ch),
                                     cpu.pc) !=
                        static_cast<uint8_t>(key[ch])) {
                        return false;
                    }
                }
                return true;
            };
            for (uint32_t index = 0; index < count; ++index) {
                const uint32_t setting = settings + index * setting_size;
                const bool is_language =
                    matches(setting, language_key, sizeof(language_key));
                const bool is_parental = matches(
                    setting, parental_prefix, sizeof(parental_prefix) - 1);
                const uint32_t type = memory.read32(setting + 0x44, cpu.pc);
                const uint32_t size = memory.read32(setting + 0x4C, cpu.pc);
                const uint32_t output = memory.read32(setting + 0x50, cpu.pc);
                const bool is_word =
                    is_language ||
                    matches(setting, country_key, sizeof(country_key));
                if ((!is_word || type != 3 || size < 4) &&
                    (!is_parental || type != 1 || size < 1)) {
                    throw GuestFault("unsupported UCReadSysConfig setting",
                                     setting, setting_size, cpu.pc,
                                     MemoryAccess::read);
                }
                memory.validate_range(output, is_word ? 4 : 1, cpu.pc,
                                      MemoryAccess::write);
            }
            for (uint32_t index = 0; index < count; ++index) {
                const uint32_t setting = settings + index * setting_size;
                const bool is_language =
                    matches(setting, language_key, sizeof(language_key));
                const uint32_t output =
                    memory.read32(setting + 0x50, cpu.pc);
                memory.write32(setting + 0x48, 0, cpu.pc);
                if (is_language) {
                    memory.write32(output, language_english, cpu.pc);
                } else if (matches(setting, country_key,
                                   sizeof(country_key))) {
                    memory.write32(output, country_united_states, cpu.pc);
                } else {
                    memory.write8(output, 0, cpu.pc);
                }
            }
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetSharedData",
        [this](CPUContext& cpu, GuestMemory& memory) {
            constexpr uint32_t standard_font = 2;
            if (cpu.gpr[3] != standard_font || shared_font_.empty() ||
                cpu.gpr[5] == 0 || cpu.gpr[6] == 0) {
                cpu.gpr[3] = 0;
                return HleAction::return_to_lr;
            }
            memory.validate(cpu.gpr[5], 4, cpu.pc, MemoryAccess::write);
            memory.validate(cpu.gpr[6], 4, cpu.pc, MemoryAccess::write);
            if (shared_font_address_ == 0) {
                shared_font_address_ = allocate_expanded(
                    abi::kMem2Heap, static_cast<uint32_t>(shared_font_.size()),
                    64, cpu.pc);
                for (size_t index = 0; index < shared_font_.size(); ++index) {
                    memory.write8(
                        shared_font_address_ + static_cast<uint32_t>(index),
                        shared_font_[index], cpu.pc);
                }
            }
            memory.write32(cpu.gpr[5], shared_font_address_, cpu.pc);
            memory.write32(cpu.gpr[6],
                           static_cast<uint32_t>(shared_font_.size()), cpu.pc);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "IMDisableDim",
        [this](CPUContext& cpu, GuestMemory&) {
            dim_enabled_ = false;
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSDynLoad_Acquire",
        [](CPUContext& cpu, GuestMemory& memory) {
            constexpr uint32_t invalid_name_pointer = 0xBAD1000F;
            constexpr uint32_t invalid_name = 0xBAD10010;
            constexpr uint32_t invalid_handle_pointer = 0xBAD10011;
            constexpr uint32_t module_not_found = 0xBAD10023;
            if (cpu.gpr[4] == 0) {
                cpu.gpr[3] = invalid_handle_pointer;
                return HleAction::return_to_lr;
            }
            if (cpu.gpr[3] == 0) {
                cpu.gpr[3] = invalid_name_pointer;
                return HleAction::return_to_lr;
            }
            memory.validate(cpu.gpr[4], 4, cpu.pc, MemoryAccess::write);
            if (memory.read8(cpu.gpr[3], cpu.pc) == 0) {
                cpu.gpr[3] = invalid_name;
                return HleAction::return_to_lr;
            }
            if (guest_string_equals(memory, cpu.gpr[3], "erreula.rpl",
                                    cpu.pc)) {
                memory.write32(cpu.gpr[4], kErreulaHandle, cpu.pc);
                cpu.gpr[3] = 0;
                return HleAction::return_to_lr;
            }
            if (guest_string_equals(memory, cpu.gpr[3], "swkbd.rpl",
                                    cpu.pc)) {
                memory.write32(cpu.gpr[4], kSwkbdHandle, cpu.pc);
                cpu.gpr[3] = 0;
                return HleAction::return_to_lr;
            }
            memory.write32(cpu.gpr[4], 0, cpu.pc);
            cpu.gpr[3] = module_not_found;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSDynLoad_FindExport",
        [](CPUContext& cpu, GuestMemory& memory) {
            constexpr uint32_t invalid_argument = 0xBAD1000F;
            constexpr uint32_t export_not_found = 0xBAD10028;
            if (cpu.gpr[6] == 0) {
                cpu.gpr[3] = invalid_argument;
                return HleAction::return_to_lr;
            }
            memory.validate(cpu.gpr[6], 4, cpu.pc, MemoryAccess::write);
            if ((cpu.gpr[3] != kErreulaHandle &&
                 cpu.gpr[3] != kSwkbdHandle) ||
                cpu.gpr[4] != 0 || cpu.gpr[5] == 0 ||
                memory.read8(cpu.gpr[5], cpu.pc) == 0) {
                memory.write32(cpu.gpr[6], 0, cpu.pc);
                cpu.gpr[3] = export_not_found;
                return HleAction::return_to_lr;
            }
            memory.write32(cpu.gpr[6], kErreulaStub, cpu.pc);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSDynLoad_SetAllocator",
        [this](CPUContext& cpu, GuestMemory&) {
            constexpr uint32_t invalid_allocator = 0xBAD10017;
            if (cpu.gpr[3] == 0 || cpu.gpr[4] == 0) {
                cpu.gpr[3] = invalid_allocator;
                return HleAction::return_to_lr;
            }
            dynload_alloc_ = cpu.gpr[3];
            dynload_free_ = cpu.gpr[4];
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSCreateThread",
        [this](CPUContext& cpu, GuestMemory& memory) {
            if (machine_ == nullptr) {
                fault("thread creation requires Cafe scheduler", cpu.pc, 4,
                      cpu.pc);
            }

            const uint32_t thread = cpu.gpr[3];
            const uint32_t entry = cpu.gpr[4];
            const uint32_t argc = cpu.gpr[5];
            const uint32_t argv = cpu.gpr[6];
            const uint32_t stack = cpu.gpr[7];
            const uint32_t stack_size = cpu.gpr[8];
            const int32_t priority = static_cast<int32_t>(cpu.gpr[9]);
            uint8_t attributes = static_cast<uint8_t>(cpu.gpr[10]);

            if ((thread & 7) != 0) {
                fault("invalid OSThread alignment", thread,
                      abi::kOsThreadSize, cpu.pc, MemoryAccess::write);
            }
            if (entry == 0 || (entry & 3) != 0) {
                fault("invalid thread entry", entry, 4, cpu.pc,
                      MemoryAccess::execute);
            }
            if ((stack & 3) != 0 || stack_size < 8 ||
                (stack_size & 3) != 0 || stack < stack_size) {
                fault("invalid thread stack", stack, stack_size, cpu.pc,
                      MemoryAccess::write);
            }
            if (priority < 0 || priority > 31) {
                fault("thread priority out of range", cpu.gpr[9], 4, cpu.pc);
            }
            if (machine_->has_thread(thread) &&
                !machine_->thread_has_ended(thread)) {
                fault("duplicate OSThread", thread, abi::kOsThreadSize,
                      cpu.pc, MemoryAccess::write);
            }

            const uint32_t stack_end = stack - stack_size;
            const uint32_t aligned_stack = stack & ~uint32_t{7};
            validate_range(thread, abi::kOsThreadSize, cpu.pc,
                           MemoryAccess::write);
            validate_range(stack_end, stack_size, cpu.pc,
                           MemoryAccess::write);
            memory.validate(entry, 4, cpu.pc, MemoryAccess::execute);

            const auto exit_import = std::find_if(
                image_.imports.begin(), image_.imports.end(),
                [](const auto& item) {
                    return item.second.module == "coreinit" &&
                           item.second.symbol == "OSExitThread";
                });
            if (exit_import == image_.imports.end()) {
                fault("missing OSExitThread import", entry, 4, cpu.pc,
                      MemoryAccess::execute);
            }

            if ((attributes & 7) == 0) {
                attributes |= abi::read_u8(
                    memory_, machine_->current_thread_address(),
                    abi::kOsThreadAttrOffset, cpu.pc) & 7;
            }
            const uint8_t affinity = attributes & 7;
            if (affinity == 0) {
                fault("thread has no affinity", thread, abi::kOsThreadSize,
                      cpu.pc);
            }

            CPUContext created;
            created.pc = entry;
            created.lr = exit_import->first;
            created.gpr[1] = aligned_stack - 8;
            created.gpr[2] = cpu.gpr[2];
            created.gpr[3] = argc;
            created.gpr[4] = argv;
            created.gpr[13] = cpu.gpr[13];
            created.fpscr = 4 | (cpu.fpscr & 0xF8);

            for (uint32_t offset = 0; offset < abi::kOsThreadSize; ++offset) {
                memory.write8(thread + offset, 0, cpu.pc);
            }
            abi::write_u64(memory_, thread, abi::kOsContextTagOffset,
                           abi::kOsContextTag, cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGprOffset + 1 * 4,
                           created.gpr[1], cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGprOffset + 2 * 4,
                           created.gpr[2], cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGprOffset + 3 * 4, argc, cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGprOffset + 4 * 4, argv, cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGprOffset + 13 * 4,
                           created.gpr[13], cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsContextLrOffset,
                           created.lr, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsContextSrr0Offset,
                           created.pc, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsContextFpscrOffset,
                           created.fpscr, cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGqrOffset + 2 * 4, 0x40004,
                           cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGqrOffset + 3 * 4, 0x50005,
                           cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGqrOffset + 4 * 4, 0x60006,
                           cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsContextGqrOffset + 5 * 4, 0x70007,
                           cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsContextPirOffset, 1,
                           cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsContextAttrOffset,
                           affinity, cpu.pc);

            abi::write_u32(memory_, thread, abi::kOsThreadTagOffset,
                           abi::kOsThreadTag, cpu.pc);
            abi::write_u8(memory_, thread, abi::kOsThreadStateOffset,
                          abi::kThreadReady, cpu.pc);
            abi::write_u8(memory_, thread, abi::kOsThreadAttrOffset,
                          attributes, cpu.pc);
            abi::write_u16(memory_, thread, abi::kOsThreadIdOffset,
                           next_thread_id_, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadSuspendOffset, 1,
                           cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadPriorityOffset,
                           static_cast<uint32_t>(priority + 64), cpu.pc);
            abi::write_u32(memory_, thread,
                           abi::kOsThreadBasePriorityOffset,
                           static_cast<uint32_t>(priority + 64), cpu.pc);
            abi::write_u32(memory_, thread, 0x334, 0xFFFFFFFF, cpu.pc);
            abi::write_u32(memory_, thread, 0x370, thread, cpu.pc);
            abi::write_u32(memory_, thread, 0x384, thread, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadStackStartOffset,
                           stack, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadStackEndOffset,
                           stack_end, cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadEntryOffset, entry,
                           cpu.pc);
            abi::write_u32(memory_, thread, abi::kOsThreadTypeOffset, 2,
                           cpu.pc);
            abi::write_u32(memory_, thread, 0x5D4, 1, cpu.pc);
            abi::write_u32(memory_, thread, 0x5E0, 0xFFFFFFFF, cpu.pc);
            abi::write_u32(memory_, thread, 0x5EC, thread, cpu.pc);
            abi::write_u64(memory_, thread, 0x620,
                           0x7FFFFFFFFFFFFFFFULL, cpu.pc);

            memory.write32(aligned_stack - 4, 0, cpu.pc);
            memory.write32(aligned_stack - 8, 0, cpu.pc);
            memory.write32(stack_end, 0xDEADBABE, cpu.pc);
            machine_->add_suspended_thread(thread, std::move(created),
                                           priority, affinity);
            ++next_thread_id_;
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSExitThread",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr) {
                fault("thread exit requires Cafe scheduler", cpu.pc, 4,
                      cpu.pc);
            }
            if (!machine_->return_from_callback()) {
                machine_->exit_current(static_cast<int32_t>(cpu.gpr[3]));
            }
            return HleAction::reschedule;
        });
    runtime.register_handler("coreinit", "_Exit",
                             [](CPUContext&, GuestMemory&) {
                                 return HleAction::exit;
                             });
    runtime.register_handler(
        "coreinit", "OSYieldThread",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr) {
                fault("thread yield requires Cafe scheduler", cpu.pc, 4,
                      cpu.pc);
            }
            cpu.pc = cpu.lr;
            return HleAction::reschedule;
        });
    runtime.register_handler(
        "coreinit", "OSGetCoreId",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr) {
                fault("core id requires Cafe scheduler", cpu.pc, 4, cpu.pc);
            }
            cpu.gpr[3] = machine_->current_core_id();
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSDisableInterrupts",
        [this](CPUContext& cpu, GuestMemory&) {
            bool& enabled = interrupt_state(cpu.pc);
            const bool previous = enabled;
            enabled = false;
            cpu.gpr[3] = previous;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSEnableInterrupts",
        [this](CPUContext& cpu, GuestMemory&) {
            bool& enabled = interrupt_state(cpu.pc);
            const bool previous = enabled;
            enabled = true;
            cpu.gpr[3] = previous;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSRestoreInterrupts",
        [this](CPUContext& cpu, GuestMemory&) {
            bool& enabled = interrupt_state(cpu.pc);
            const bool previous = enabled;
            enabled = cpu.gpr[3] != 0;
            cpu.gpr[3] = previous;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSIsInterruptEnabled",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = interrupt_state(cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetMainCoreId",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = kMainCoreId;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetCurrentThread",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr) {
                fault("current thread requires Cafe scheduler", cpu.pc, 4,
                      cpu.pc);
            }
            cpu.gpr[3] = machine_->current_thread_address();
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetSystemInfo",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = abi::kOsSystemInfo;
            return HleAction::return_to_lr;
        });
    const char* const clock_symbols[] = {"OSGetSystemTime", "OSGetTime"};
    for (const char* symbol : clock_symbols) {
        runtime.register_handler(
            "coreinit", symbol,
            [this](CPUContext& cpu, GuestMemory&) {
                const uint64_t time =
                    machine_ == nullptr ? ticks_
                                        : machine_->current_time_ticks();
                cpu.gpr[3] = static_cast<uint32_t>(time >> 32);
                cpu.gpr[4] = static_cast<uint32_t>(time);
                return HleAction::return_to_lr;
            });
    }
    runtime.register_handler(
        "coreinit", "OSTicksToCalendarTime",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t out = cpu.gpr[5];
            validate_range(out, kCalendarTimeSize, cpu.pc,
                           MemoryAccess::write);
            const NlCalendarTime time =
                nl_coreinit_ticks_to_calendar(static_cast<int64_t>(
                    static_cast<uint64_t>(cpu.gpr[3]) << 32 | cpu.gpr[4]));
            const int32_t fields[] = {
                time.second,      time.minute,      time.hour,
                time.day_of_month, time.month,      time.year,
                time.day_of_week, time.day_of_year, time.millisecond,
                time.microsecond};
            uint32_t offset = 0;
            for (const int32_t field : fields) {
                abi::write_u32(memory_, out, offset,
                               static_cast<uint32_t>(field), cpu.pc);
                offset += 4;
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetTick",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint64_t time =
                machine_ == nullptr ? ticks_ : machine_->current_time_ticks();
            cpu.gpr[3] = static_cast<uint32_t>(time);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetThreadSpecific",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr || cpu.gpr[3] >= 16) {
                fault("invalid thread-specific id", cpu.gpr[3], 4, cpu.pc);
            }
            cpu.gpr[3] = abi::read_u32(
                memory_, machine_->current_thread_address(),
                abi::kOsThreadSpecificOffset + cpu.gpr[3] * 4, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSGetThreadPriority",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t thread = cpu.gpr[3];
            validate_range(thread, abi::kOsThreadSize, cpu.pc,
                           MemoryAccess::read);
            const uint32_t base_priority = abi::read_u32(
                memory_, thread, abi::kOsThreadBasePriorityOffset, cpu.pc);
            switch (abi::read_u32(memory_, thread, abi::kOsThreadTypeOffset,
                                  cpu.pc)) {
            case 0:
                cpu.gpr[3] = base_priority;
                break;
            case 1:
                cpu.gpr[3] = base_priority - 32;
                break;
            case 2:
                cpu.gpr[3] = base_priority - 64;
                break;
            default:
                fault("invalid thread type",
                      thread + abi::kOsThreadTypeOffset, 4, cpu.pc);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSResumeThread",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t thread = cpu.gpr[3];
            const uint32_t counter_address =
                thread + abi::kOsThreadSuspendOffset;
            memory_.validate(counter_address, 4, cpu.pc,
                             MemoryAccess::read);
            memory_.validate(counter_address, 4, cpu.pc,
                             MemoryAccess::write);
            if (machine_ == nullptr || !machine_->has_thread(thread)) {
                fault("unknown Cafe thread", thread, abi::kOsThreadSize,
                      cpu.pc);
            }

            const int32_t old = static_cast<int32_t>(
                abi::read_u32(memory_, thread, abi::kOsThreadSuspendOffset,
                              cpu.pc));
            const int32_t counter = old > 0 ? old - 1 : 0;
            abi::write_u32(memory_, thread, abi::kOsThreadSuspendOffset,
                           static_cast<uint32_t>(counter), cpu.pc);
            cpu.gpr[3] = static_cast<uint32_t>(old);
            if (old == 1) {
                machine_->resume_thread(thread);
                cpu.pc = cpu.lr;
                return HleAction::reschedule;
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetThreadAffinity",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t thread = cpu.gpr[3];
            const uint8_t affinity = static_cast<uint8_t>(cpu.gpr[4]);
            memory_.validate(thread + abi::kOsThreadAttrOffset, 1, cpu.pc,
                             MemoryAccess::write);
            const uint8_t attributes =
                abi::read_u8(memory_, thread, abi::kOsThreadAttrOffset,
                             cpu.pc);
            if (machine_ != nullptr && machine_->has_thread(thread)) {
                machine_->set_thread_affinity(thread, affinity);
            }
            abi::write_u8(memory_, thread, abi::kOsThreadAttrOffset,
                          static_cast<uint8_t>((attributes & ~uint8_t{7}) |
                                               affinity),
                          cpu.pc);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetThreadName",
        [this](CPUContext& cpu, GuestMemory&) {
            abi::write_u32(memory_, cpu.gpr[3], abi::kOsThreadNameOffset,
                           cpu.gpr[4], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetThreadSpecific",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr || cpu.gpr[3] >= 16) {
                fault("invalid thread-specific id", cpu.gpr[3], 4, cpu.pc);
            }
            abi::write_u32(
                memory_, machine_->current_thread_address(),
                abi::kOsThreadSpecificOffset + cpu.gpr[3] * 4, cpu.gpr[4],
                cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSInitEvent",
        [this](CPUContext& cpu, GuestMemory&) {
            validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc,
                           MemoryAccess::write);
            with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_sync_init_event(sync_.get(), console, cpu.gpr[3],
                                          cpu.gpr[4] != 0, cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSResetEvent",
        [this](CPUContext& cpu, GuestMemory&) {
            validate_range(cpu.gpr[3], abi::kOsEventSize, cpu.pc,
                           MemoryAccess::read);
            with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_sync_reset_event(sync_.get(), console, cpu.gpr[3]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSignalEvent",
        [this](CPUContext& cpu, GuestMemory&) {
            return signal_event(cpu, false);
        });
    runtime.register_handler(
        "coreinit", "OSSignalEventAll",
        [this](CPUContext& cpu, GuestMemory&) {
            return signal_event(cpu, true);
        });
    runtime.register_handler(
        "coreinit", "OSWaitEvent",
        [this](CPUContext& cpu, GuestMemory&) {
            return wait_event(cpu, false);
        });
    runtime.register_handler(
        "coreinit", "OSWaitEventWithTimeout",
        [this](CPUContext& cpu, GuestMemory&) {
            return wait_event(cpu, true);
        });
    runtime.register_handler(
        "coreinit", "OSJoinThread",
        [this](CPUContext& cpu, GuestMemory&) { return join_thread(cpu); });
    runtime.register_handler(
        "coreinit", "OSInitMutex",
        [this](CPUContext& cpu, GuestMemory&) {
            init_mutex(cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSInitThreadQueue",
        [this](CPUContext& cpu, GuestMemory&) {
            validate_range(
                cpu.gpr[3], abi::kThreadQueueParentOffset + 4, cpu.pc,
                MemoryAccess::write);
            abi::write_u32(memory_, cpu.gpr[3],
                           abi::kThreadQueueHeadOffset, 0, cpu.pc);
            abi::write_u32(memory_, cpu.gpr[3],
                           abi::kThreadQueueTailOffset, 0, cpu.pc);
            abi::write_u32(memory_, cpu.gpr[3],
                           abi::kThreadQueueParentOffset, 0, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSInitRendezvous",
        [this](CPUContext& cpu, GuestMemory&) {
            validate_range(cpu.gpr[3], 0x0C, cpu.pc, MemoryAccess::write);
            for (uint32_t offset = 0; offset < 0x0C; offset += 4) {
                abi::write_u32(memory_, cpu.gpr[3], offset, 0, cpu.pc);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSWaitRendezvous",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t rendezvous = cpu.gpr[3];
            const uint32_t core_mask = cpu.gpr[4];
            if (machine_ == nullptr) {
                fault("rendezvous requires Cafe scheduler", rendezvous, 0x10,
                      cpu.pc);
            }
            validate_range(rendezvous, 0x0C, cpu.pc, MemoryAccess::read);
            validate_range(rendezvous, 0x0C, cpu.pc, MemoryAccess::write);
            abi::write_u32(memory_, rendezvous,
                           machine_->current_core_id() * 4, 1, cpu.pc);
            bool complete = true;
            for (uint32_t core = 0; core < 3; ++core) {
                if ((core_mask & (1u << core)) != 0 &&
                    abi::read_u32(memory_, rendezvous, core * 4, cpu.pc) == 0) {
                    complete = false;
                }
            }
            if (!complete) {
                machine_->block_current(rendezvous);
                return HleAction::reschedule;
            }
            machine_->wake_waiters(rendezvous);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSInitMessageQueue",
        [this](CPUContext& cpu, GuestMemory&) {
            validate_range(cpu.gpr[3], abi::kOsMessageQueueSize, cpu.pc,
                           MemoryAccess::write);
            with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_sync_init_message_queue(sync_.get(), console,
                                                  cpu.gpr[3], cpu.gpr[4],
                                                  cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSendMessage",
        [this](CPUContext& cpu, GuestMemory&) { return send_message(cpu); });
    runtime.register_handler(
        "coreinit", "OSReceiveMessage",
        [this](CPUContext& cpu, GuestMemory&) {
            return receive_message(cpu);
        });
    runtime.register_handler(
        "coreinit", "OSSleepTicks",
        [this](CPUContext& cpu, GuestMemory&) {
            if (machine_ == nullptr) {
                fault("sleep requires Cafe scheduler", cpu.pc, 4, cpu.pc);
            }
            const int64_t ticks = static_cast<int64_t>(
                (uint64_t{cpu.gpr[3]} << 32) | cpu.gpr[4]);
            if (ticks <= 0) {
                return HleAction::return_to_lr;
            }
            machine_->sleep_current(static_cast<uint64_t>(ticks));
            cpu.pc = cpu.lr;
            return HleAction::reschedule;
        });
    runtime.register_handler(
        "coreinit", "OSEnableHomeButtonMenu",
        [this](CPUContext& cpu, GuestMemory&) {
            home_button_menu_enabled_ = cpu.gpr[3] != 0;
            cpu.gpr[3] = 1; // TRUE
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "IMEnableDim", [this](CPUContext& cpu, GuestMemory&) {
            dim_enabled_ = true;
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "IMIsDimEnabled",
        [this](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(cpu.gpr[3], dim_enabled_, cpu.pc);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSIsDebuggerInitialized",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSIsDebuggerPresent",
        [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSLockMutex",
        [this](CPUContext& cpu, GuestMemory&) {
            return lock_mutex(cpu.gpr[3], cpu);
        });
    runtime.register_handler(
        "coreinit", "OSTryLockMutex",
        [this](CPUContext& cpu, GuestMemory&) {
            return try_lock_mutex(cpu.gpr[3], cpu);
        });
    runtime.register_handler(
        "coreinit", "OSSetExceptionCallback",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t type = cpu.gpr[3];
            if (type >= exception_callbacks_.size()) {
                fault("invalid exception type", type, 4, cpu.pc);
            }
            const uint32_t previous = exception_callbacks_[type];
            exception_callbacks_[type] = cpu.gpr[4];
            cpu.gpr[3] = previous;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSUnlockMutex",
        [this](CPUContext& cpu, GuestMemory&) {
            return unlock_mutex(cpu.gpr[3], cpu);
        });
    runtime.register_handler(
        "coreinit", "__gh_set_errno",
        [](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(abi::kGhsErrno, cpu.gpr[3], cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__ghs_flock_destroy",
        [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[3] >= abi::kGhsIobCount) {
                fault("invalid GHS file lock index", cpu.gpr[3], 4, cpu.pc);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__ghs_flock_file",
        [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[3] >= abi::kGhsIobCount) {
                fault("invalid GHS file lock index", cpu.gpr[3], 4, cpu.pc);
            }
            return lock_mutex(abi::kGhsMutex, cpu);
        });
    runtime.register_handler(
        "coreinit", "__ghs_flock_ptr",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t pointer = cpu.gpr[3];
            uint32_t base = abi::kGhsIob;
            const auto in_iob = [pointer](uint32_t candidate) {
                return pointer >= candidate &&
                       pointer <
                           candidate +
                               abi::kGhsIobEntrySize * abi::kGhsIobCount &&
                       (pointer - candidate) % abi::kGhsIobEntrySize == 0;
            };
            if (!in_iob(base)) {
                const auto alias = std::find_if(
                    image_.imports.begin(), image_.imports.end(),
                    [&in_iob](const auto& entry) {
                        return entry.second.module == "coreinit" &&
                               entry.second.symbol == "_iob" &&
                               in_iob(entry.first);
                    });
                if (alias == image_.imports.end()) {
                    fault("invalid GHS file pointer", pointer,
                          abi::kGhsIobEntrySize, cpu.pc);
                }
                base = alias->first;
            }
            const uint32_t index =
                (pointer - base) / abi::kGhsIobEntrySize;
            cpu.gpr[3] = abi::kGhsFlocks + index * sizeof(uint32_t);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__ghs_funlock_file",
        [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[3] >= abi::kGhsIobCount) {
                fault("invalid GHS file lock index", cpu.gpr[3], 4, cpu.pc);
            }
            return unlock_mutex(abi::kGhsMutex, cpu);
        });
    runtime.register_handler(
        "coreinit", "__ghsLock",
        [this](CPUContext& cpu, GuestMemory&) {
            return lock_mutex(abi::kGhsMutex, cpu);
        });
    runtime.register_handler(
        "coreinit", "__ghsUnlock",
        [this](CPUContext& cpu, GuestMemory&) {
            return unlock_mutex(abi::kGhsMutex, cpu);
        });
    runtime.register_handler(
        "coreinit", "__ghs_mtx_dst",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t pointer = cpu.gpr[3];
            const uint32_t address = pointer_to_mutex(cpu, memory);
            with_coreinit(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_sync_erase_mutex(sync_.get(), console, address);
            });
            free_expanded(abi::kMem2Heap, address, cpu.pc);
            validate_range(pointer, 4, cpu.pc, MemoryAccess::write);
            memory.write32(pointer, 0, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__ghs_mtx_init",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t pointer = cpu.gpr[3];
            if ((pointer & 3) != 0) {
                fault("invalid GHS mutex pointer alignment", pointer, 4,
                      cpu.pc);
            }
            validate_range(pointer, 4, cpu.pc, MemoryAccess::write);
            const uint32_t address = allocate_expanded(
                abi::kMem2Heap, abi::kOsMutexSize, 8, cpu.pc);
            if (address == 0) {
                fault("GHS mutex heap exhausted", abi::kMem2Heap, 4,
                      cpu.pc);
            }
            init_mutex(address, cpu.pc);
            memory.write32(pointer, address, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__ghs_mtx_lock",
        [this](CPUContext& cpu, GuestMemory& memory) {
            return lock_mutex(pointer_to_mutex(cpu, memory), cpu);
        });
    runtime.register_handler(
        "coreinit", "__ghs_mtx_unlock",
        [this](CPUContext& cpu, GuestMemory& memory) {
            return unlock_mutex(pointer_to_mutex(cpu, memory), cpu);
        });
    runtime.register_handler(
        "coreinit", "exit", [](CPUContext&, GuestMemory&) {
            return HleAction::exit;
        });
    runtime.register_handler(
        "coreinit", "memmove",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memmove(console, cpu.gpr[3], cpu.gpr[4],
                                           cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "memcpy",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memmove(console, cpu.gpr[3], cpu.gpr[4],
                                           cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "memset",
        [](CPUContext& cpu, GuestMemory& memory) {
            with_coreinit(memory, cpu.pc, [&](NlConsole* console) {
                return nl_coreinit_memset(console, cpu.gpr[3],
                                          static_cast<uint8_t>(cpu.gpr[4]),
                                          cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
