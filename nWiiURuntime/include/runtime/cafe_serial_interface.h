#pragma once

#include "runtime/memory.h"

#include <array>
#include <cstdint>

namespace nwii::runtime {
class Machine;
struct CPUContext;

// Serial bus registers with no device attached, so polled channels never respond.
class CafeSerialInterface {
public:
    CafeSerialInterface() = default;
    CafeSerialInterface(const CafeSerialInterface&) = delete;
    CafeSerialInterface& operator=(const CafeSerialInterface&) = delete;
    CafeSerialInterface(CafeSerialInterface&&) = delete;
    CafeSerialInterface& operator=(CafeSerialInterface&&) = delete;

    void attach_machine(Machine& machine) { machine_ = &machine; }
    uint32_t read(const CPUContext& cpu);
    void write(const CPUContext& cpu);

    static constexpr uint32_t kInterfaceId = 6;

private:
    static constexpr uint32_t kChannelCount = 4;
    static constexpr uint32_t kChannelRegisterCount = 3;
    static constexpr uint32_t kPollRegister = 12;
    static constexpr uint32_t kCommunicationRegister = 13;
    static constexpr uint32_t kStatusRegister = 14;

    [[noreturn]] void unknown(const CPUContext& cpu, const char* what) const;
    void poll();
    void write_poll(uint32_t value);
    void write_communication(const CPUContext& cpu, uint32_t value);
    uint32_t status() const;
    void write_status(uint32_t value);

    Machine* machine_{};
    std::array<uint32_t, kChannelCount> output_buffers_{};
    uint32_t poll_{};
    uint32_t communication_{};
    std::array<bool, kChannelCount> no_response_{};
    uint64_t last_poll_frame_{};
};
} // namespace nwii::runtime
