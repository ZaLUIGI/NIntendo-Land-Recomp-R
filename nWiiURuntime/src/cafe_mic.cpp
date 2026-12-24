#include "runtime/cafe_mic.h"

#include "runtime/cafe_abi.h"
#include "runtime/cafe_runtime.h"
#include "runtime/machine.h"

#include <algorithm>
#include <utility>

namespace nwii::runtime {
namespace {
constexpr uint32_t kHandle = 0;
constexpr uint64_t kTicksPerSecond = abi::kBusClockSpeed / 4;
// Gains are signed 7.8 fixed point decibels.
constexpr uint32_t kGainMax = 0x200;
constexpr uint32_t kGainStep = 1;
} // namespace

void CafeMic::capture(GuestMemory& memory, uint32_t pc) {
    if (!open_) {
        return;
    }
    const uint64_t elapsed = machine_->current_time_ticks() - open_tick_;
    const uint64_t total =
        elapsed / kTicksPerSecond * kSampleRate +
        elapsed % kTicksPerSecond * kSampleRate / kTicksPerSecond;
    const uint64_t fresh = total - captured_;
    captured_ = total;

    const auto silent =
        static_cast<uint32_t>(std::min<uint64_t>(fresh, capacity_));
    for (uint32_t index = 0; index < silent; ++index) {
        const uint64_t slot = (write_index_ + fresh - silent + index) %
                              capacity_;
        memory.write16(samples_ + static_cast<uint32_t>(slot) * 2, 0, pc);
    }
    const uint32_t unread =
        (capacity_ + write_index_ - read_index_) % capacity_;
    write_index_ = static_cast<uint32_t>((write_index_ + fresh) % capacity_);
    // An overrun drops the oldest samples and keeps one slot free.
    if (unread + fresh >= capacity_) {
        read_index_ = (write_index_ + 1) % capacity_;
    }
}

int32_t CafeMic::init(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t device = cpu.gpr[3];
    const uint32_t ring = cpu.gpr[5];
    if (device != 0) {
        return kNotConnected;
    }
    if (initialized_) {
        return kAlreadyOpen;
    }
    if (ring == 0) {
        return kBadParameter;
    }
    const uint32_t capacity = memory.read32(ring, cpu.pc);
    const uint32_t samples = memory.read32(ring + 4, cpu.pc);
    if (capacity < 2 || capacity > UINT32_MAX / 2 || samples == 0) {
        return kBadParameter;
    }
    memory.validate_range(samples, capacity * 2, cpu.pc, MemoryAccess::write);
    initialized_ = true;
    open_ = false;
    capacity_ = capacity;
    samples_ = samples;
    read_index_ = write_index_ = 0;
    std::fill(std::begin(states_), std::end(states_), 0);
    states_[kStateSampleRate] = kSampleRate;
    states_[kStateGainMax] = kGainMax;
    states_[kStateGainStep] = kGainStep;
    states_[kStateEchoCancellation] = 1;
    states_[kStateAutoSelection] = 1;
    return kSuccess;
}

int32_t CafeMic::call(CPUContext& cpu, GuestMemory& memory,
                      int32_t (CafeMic::*operation)(CPUContext&,
                                                    GuestMemory&)) {
    if (cpu.gpr[3] != kHandle) {
        return kBadParameter;
    }
    if (!initialized_) {
        return kNotInitialized;
    }
    capture(memory, cpu.pc);
    return (this->*operation)(cpu, memory);
}

int32_t CafeMic::open(CPUContext&, GuestMemory&) {
    if (open_) {
        return kAlreadyOpen;
    }
    open_ = true;
    open_tick_ = machine_->current_time_ticks();
    captured_ = 0;
    return kSuccess;
}

int32_t CafeMic::close(CPUContext&, GuestMemory&) {
    if (!open_) {
        return kNotOpen;
    }
    open_ = false;
    return kSuccess;
}

int32_t CafeMic::uninit(CPUContext&, GuestMemory&) {
    initialized_ = open_ = false;
    return kSuccess;
}

int32_t CafeMic::get_status(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t status = cpu.gpr[4];
    if (status == 0) {
        return kBadParameter;
    }
    const uint32_t flags =
        kFlagPcm16 | kFlagConnected | (open_ ? kFlagOpen : 0);
    memory.write32(status, flags, cpu.pc);
    memory.write32(status + 4,
                   (capacity_ + write_index_ - read_index_) % capacity_,
                   cpu.pc);
    memory.write32(status + 8, read_index_, cpu.pc);
    return kSuccess;
}

int32_t CafeMic::get_state(CPUContext& cpu, GuestMemory& memory) {
    if (cpu.gpr[4] >= kStateCount || cpu.gpr[5] == 0) {
        return kBadParameter;
    }
    memory.write32(cpu.gpr[5], states_[cpu.gpr[4]], cpu.pc);
    return kSuccess;
}

int32_t CafeMic::set_state(CPUContext& cpu, GuestMemory&) {
    const uint32_t state = cpu.gpr[4];
    if (state != kStateGain && state != kStateMute &&
        state != kStateEchoCancellation && state != kStateAutoSelection) {
        return kBadParameter;
    }
    states_[state] = cpu.gpr[5];
    return kSuccess;
}

int32_t CafeMic::consume(CPUContext& cpu, GuestMemory&) {
    if (!open_) {
        return kNotOpen;
    }
    const uint32_t unread =
        (capacity_ + write_index_ - read_index_) % capacity_;
    if (cpu.gpr[4] > unread) {
        read_index_ = write_index_;
        return kBadParameter;
    }
    read_index_ = (read_index_ + cpu.gpr[4]) % capacity_;
    return kSuccess;
}

void CafeMic::register_handlers(CafeRuntime& runtime) {
    // MICInit returns the handle, or -1 with the reason written to r6.
    runtime.register_handler(
        "mic", "MICInit", [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t error = cpu.gpr[6];
            const int32_t result = init(cpu, memory);
            if (error != 0) {
                memory.write32(error, static_cast<uint32_t>(result), cpu.pc);
            }
            cpu.gpr[3] = result == kSuccess ? kHandle : UINT32_MAX;
            return HleAction::return_to_lr;
        });
    const std::pair<const char*,
                    int32_t (CafeMic::*)(CPUContext&, GuestMemory&)>
        operations[] = {
            {"MICOpen", &CafeMic::open},
            {"MICClose", &CafeMic::close},
            {"MICUninit", &CafeMic::uninit},
            {"MICGetStatus", &CafeMic::get_status},
            {"MICGetState", &CafeMic::get_state},
            {"MICSetState", &CafeMic::set_state},
            {"MICSetDataConsumed", &CafeMic::consume},
        };
    for (const auto& [symbol, operation] : operations) {
        runtime.register_handler(
            "mic", symbol,
            [this, operation](CPUContext& cpu, GuestMemory& memory) {
                cpu.gpr[3] =
                    static_cast<uint32_t>(call(cpu, memory, operation));
                return HleAction::return_to_lr;
            });
    }
}
} // namespace nwii::runtime
