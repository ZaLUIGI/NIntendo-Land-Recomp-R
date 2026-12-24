#include "runtime/cafe_serial_interface.h"

#include "runtime/cafe_abi.h"
#include "runtime/cpu_context.h"
#include "runtime/machine.h"

#include <string>

namespace nwii::runtime {
namespace {
constexpr uint64_t kTicksPerPoll = abi::kBusClockSpeed / 60;
constexpr uint32_t kOutputBufferMask = 0x00FFFFFF;
constexpr uint32_t kPollEnableShift = 4;
constexpr uint32_t kCommunicationTransferComplete = 1u << 31;
constexpr uint32_t kCommunicationTransferStart = 1;
constexpr uint32_t kStatusChannelStride = 8;
constexpr uint32_t kStatusNoResponseBit = 3;

// Channel 0 is the most significant of the four enable bits.
bool polling_channel(uint32_t poll, uint32_t channel) {
    return ((poll >> (kPollEnableShift + 3 - channel)) & 1) != 0;
}

uint32_t no_response_mask(uint32_t channel) {
    return 1u << (kStatusNoResponseBit + (3 - channel) * kStatusChannelStride);
}
} // namespace

void CafeSerialInterface::unknown(const CPUContext& cpu,
                                  const char* what) const {
    throw GuestFault(std::string{"unmodelled serial interface "} + what +
                         ": interface " + std::to_string(cpu.gpr[3]) +
                         " register " + std::to_string(cpu.gpr[4]),
                     cpu.gpr[4], 4, cpu.pc, MemoryAccess::read);
}

void CafeSerialInterface::poll() {
    if (machine_ == nullptr) {
        return;
    }
    const uint64_t frame = machine_->current_time_ticks() / kTicksPerPoll;
    if (frame == last_poll_frame_) {
        return;
    }
    last_poll_frame_ = frame;
    for (uint32_t channel = 0; channel < kChannelCount; ++channel) {
        no_response_[channel] =
            no_response_[channel] || polling_channel(poll_, channel);
    }
}

void CafeSerialInterface::write_poll(uint32_t value) {
    poll();
    for (uint32_t channel = 0; channel < kChannelCount; ++channel) {
        if (polling_channel(value, channel) &&
            !polling_channel(poll_, channel)) {
            no_response_[channel] = true;
        }
    }
    poll_ = value;
}

void CafeSerialInterface::write_communication(const CPUContext& cpu,
                                              uint32_t value) {
    if ((value & kCommunicationTransferStart) != 0) {
        unknown(cpu, "transfer");
    }
    communication_ = value & ~kCommunicationTransferComplete;
}

uint32_t CafeSerialInterface::status() const {
    uint32_t value = 0;
    for (uint32_t channel = 0; channel < kChannelCount; ++channel) {
        if (no_response_[channel]) {
            value |= no_response_mask(channel);
        }
    }
    return value;
}

void CafeSerialInterface::write_status(uint32_t value) {
    for (uint32_t channel = 0; channel < kChannelCount; ++channel) {
        if ((value & no_response_mask(channel)) != 0) {
            no_response_[channel] = false;
        }
    }
}

uint32_t CafeSerialInterface::read(const CPUContext& cpu) {
    const uint32_t id = cpu.gpr[4];
    if (id < kChannelCount * kChannelRegisterCount) {
        const uint32_t channel = id / kChannelRegisterCount;
        return id % kChannelRegisterCount == 0 ? output_buffers_[channel]
                                               : 0;
    }
    switch (id) {
    case kPollRegister:
        poll();
        return poll_;
    case kCommunicationRegister:
        return communication_;
    case kStatusRegister:
        poll();
        return status();
    default:
        unknown(cpu, "register");
    }
}

void CafeSerialInterface::write(const CPUContext& cpu) {
    const uint32_t id = cpu.gpr[4];
    const uint32_t value = cpu.gpr[5];
    if (id < kChannelCount * kChannelRegisterCount) {
        if (id % kChannelRegisterCount == 0) {
            output_buffers_[id / kChannelRegisterCount] =
                value & kOutputBufferMask;
        }
        return;
    }
    switch (id) {
    case kPollRegister:
        write_poll(value);
        return;
    case kCommunicationRegister:
        write_communication(cpu, value);
        return;
    case kStatusRegister:
        write_status(value);
        return;
    default:
        unknown(cpu, "register");
    }
}
} // namespace nwii::runtime
