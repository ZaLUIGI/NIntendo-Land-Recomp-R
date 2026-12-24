#include "runtime/cafe_camera.h"

#include "runtime/cafe_runtime.h"
#include "runtime/machine.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
constexpr uint64_t kFramePeriod =
    abi::kBusClockSpeed / 4 / CafeCamera::kFramesPerSecond;
constexpr uint32_t kInitWorkSize = 0x0C;
constexpr uint32_t kInitWorkMemory = 0x10;
constexpr uint32_t kInitHandler = 0x14;
constexpr uint32_t kEventFrameDecoded = 0;
// Black in NV12: the luma plane, then the half-size chroma plane.
constexpr uint8_t kBlackLuma = 0x10;
constexpr uint8_t kNeutralChroma = 0x80;
} // namespace

int32_t CafeCamera::init(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t info = cpu.gpr[4];
    if (info == 0 || initialized_) {
        return kInvalidArgument;
    }
    const uint32_t size = memory.read32(info + kInitWorkSize, cpu.pc);
    const uint32_t work = memory.read32(info + kInitWorkMemory, cpu.pc);
    const uint32_t handler = memory.read32(info + kInitHandler, cpu.pc);
    if (work == 0 || size < kWorkMemorySize || handler == 0) {
        return kInvalidArgument;
    }
    memory.validate_range(work, kWorkMemorySize, cpu.pc, MemoryAccess::write);
    initialized_ = true;
    work_memory_ = work;
    handler_ = handler;
    due_.fill(0);
    last_due_ = 0;
    next_slot_ = 0;
    return kSuccess;
}

void CafeCamera::schedule(Surface surface, GuestMemory& memory, uint32_t pc) {
    const uint32_t event = work_memory_ + next_slot_ * abi::kOsAlarmSize;
    last_due_ =
        std::max(last_due_, machine_->current_time_ticks()) + kFramePeriod;
    due_[next_slot_] = last_due_;
    next_slot_ = (next_slot_ + 1) % kFrameSlots;

    const uint32_t luma = surface.size / 3 * 2;
    for (uint32_t offset = 0; offset < surface.size; ++offset) {
        memory.write8(surface.data + offset,
                      offset < luma ? kBlackLuma : kNeutralChroma, pc);
    }
    // The handler receives the alarm's address, so the event sits at its start.
    memory.write32(event, kEventFrameDecoded, pc);
    memory.write32(event + 4, surface.data, pc);
    memory.write32(event + 8, surface.size, pc);
    memory.write32(event + 12, 0, pc);
    machine_->arm_alarm(event, last_due_, 0, handler_);
}

int32_t CafeCamera::submit(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t target = cpu.gpr[4];
    if (target == 0) {
        return kInvalidArgument;
    }
    const Surface surface{memory.read32(target + 4, cpu.pc),
                          memory.read32(target, cpu.pc)};
    memory.validate_range(surface.data, surface.size, cpu.pc,
                          MemoryAccess::write);
    if (!open_) {
        if (waiting_.size() == kFrameSlots) {
            return kQueueFull;
        }
        waiting_.push_back(surface);
        return kSuccess;
    }
    if (due_[next_slot_] > machine_->current_time_ticks()) {
        return kQueueFull;
    }
    schedule(surface, memory, cpu.pc);
    return kSuccess;
}

void CafeCamera::set_open(bool open, GuestMemory& memory, uint32_t pc) {
    open_ = open;
    if (open) {
        for (const Surface& surface : waiting_) {
            schedule(surface, memory, pc);
        }
    } else if (initialized_) {
        for (uint32_t slot = 0; slot < kFrameSlots; ++slot) {
            machine_->disarm_alarm(work_memory_ + slot * abi::kOsAlarmSize);
        }
        due_.fill(0);
    }
    waiting_.clear();
}

void CafeCamera::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "camera", "CAMGetMemReq", [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = kWorkMemorySize;
            return HleAction::return_to_lr;
        });
    // CAMInit returns the handle, or -1 with the reason written to r5.
    runtime.register_handler(
        "camera", "CAMInit", [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t error = cpu.gpr[5];
            const int32_t result = init(cpu, memory);
            if (error != 0) {
                memory.write32(error, static_cast<uint32_t>(result), cpu.pc);
            }
            cpu.gpr[3] = result == kSuccess ? kHandle : UINT32_MAX;
            return HleAction::return_to_lr;
        });
    const auto with_handle = [this, &runtime](const char* symbol,
                                              auto operation) {
        runtime.register_handler(
            "camera", symbol,
            [this, operation](CPUContext& cpu, GuestMemory& memory) {
                const int32_t result =
                    initialized_ && cpu.gpr[3] == kHandle
                        ? operation(cpu, memory)
                        : kInvalidHandle;
                cpu.gpr[3] = static_cast<uint32_t>(result);
                return HleAction::return_to_lr;
            });
    };
    with_handle("CAMOpen", [this](CPUContext& cpu, GuestMemory& memory) {
        if (!open_) {
            set_open(true, memory, cpu.pc);
        }
        return kSuccess;
    });
    with_handle("CAMClose", [this](CPUContext& cpu, GuestMemory& memory) {
        set_open(false, memory, cpu.pc);
        return kSuccess;
    });
    with_handle("CAMExit", [this](CPUContext& cpu, GuestMemory& memory) {
        set_open(false, memory, cpu.pc);
        initialized_ = false;
        return kSuccess;
    });
    with_handle("CAMSubmitTargetSurface",
                [this](CPUContext& cpu, GuestMemory& memory) {
                    return submit(cpu, memory);
                });
}
} // namespace nwii::runtime
