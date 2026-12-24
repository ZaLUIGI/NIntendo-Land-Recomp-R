#pragma once

#include <cstdint>

namespace nwii::runtime {
class CafeRuntime;
class GuestMemory;
class Machine;
struct CPUContext;

// The GamePad microphone, open to a silent room: while it is open the guest's
// ring buffer fills with zero samples at the microphone's rate.
class CafeMic {
public:
    static constexpr uint32_t kSampleRate = 32000;
    static constexpr int32_t kSuccess = 0;
    static constexpr int32_t kBadParameter = -2;
    static constexpr int32_t kAlreadyOpen = -5;
    static constexpr int32_t kNotOpen = -6;
    static constexpr int32_t kNotInitialized = -7;
    static constexpr int32_t kNotConnected = -8;
    static constexpr uint32_t kFlagPcm16 = 1;
    static constexpr uint32_t kFlagOpen = 2;
    static constexpr uint32_t kFlagConnected = 4;

    void attach_machine(Machine& machine) { machine_ = &machine; }
    void register_handlers(CafeRuntime& runtime);

private:
    enum State : uint32_t {
        kStateSampleRate = 0,
        kStateGain = 1,
        kStateGainMin = 2,
        kStateGainMax = 3,
        kStateGainStep = 4,
        kStateMute = 5,
        kStateEchoCancellation = 7,
        kStateAutoSelection = 8,
        kStateCount = 9,
    };

    int32_t init(CPUContext& cpu, GuestMemory& memory);
    int32_t call(CPUContext& cpu, GuestMemory& memory,
                 int32_t (CafeMic::*operation)(CPUContext&, GuestMemory&));
    int32_t open(CPUContext& cpu, GuestMemory& memory);
    int32_t close(CPUContext& cpu, GuestMemory& memory);
    int32_t uninit(CPUContext& cpu, GuestMemory& memory);
    int32_t get_status(CPUContext& cpu, GuestMemory& memory);
    int32_t get_state(CPUContext& cpu, GuestMemory& memory);
    int32_t set_state(CPUContext& cpu, GuestMemory& memory);
    int32_t consume(CPUContext& cpu, GuestMemory& memory);
    void capture(GuestMemory& memory, uint32_t pc);

    Machine* machine_{};
    bool initialized_{};
    bool open_{};
    uint32_t samples_{};
    uint32_t capacity_{};
    uint32_t read_index_{};
    uint32_t write_index_{};
    uint64_t open_tick_{};
    uint64_t captured_{};
    uint32_t states_[kStateCount]{};
};
} // namespace nwii::runtime
