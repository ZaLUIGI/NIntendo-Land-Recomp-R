#pragma once

#include "runtime/cafe_abi.h"

#include <array>
#include <cstdint>
#include <deque>

namespace nwii::runtime {
class CafeRuntime;
class GuestMemory;
class Machine;
struct CPUContext;

// The GamePad camera, seeing only black. Each submitted surface is filled and
// handed to the guest's event handler one frame later, through an alarm kept
// in the work memory the guest gives to CAMInit.
class CafeCamera {
public:
    static constexpr uint32_t kFrameSlots = 8;
    static constexpr uint32_t kWorkMemorySize =
        kFrameSlots * abi::kOsAlarmSize;
    static constexpr uint32_t kFramesPerSecond = 30;
    static constexpr uint32_t kHandle = 1;
    static constexpr int32_t kSuccess = 0;
    static constexpr int32_t kInvalidArgument = -1;
    static constexpr int32_t kQueueFull = -5;
    static constexpr int32_t kInvalidHandle = -8;

    void attach_machine(Machine& machine) { machine_ = &machine; }
    void register_handlers(CafeRuntime& runtime);

private:
    struct Surface {
        uint32_t data;
        uint32_t size;
    };

    int32_t init(CPUContext& cpu, GuestMemory& memory);
    int32_t submit(CPUContext& cpu, GuestMemory& memory);
    void set_open(bool open, GuestMemory& memory, uint32_t pc);
    void schedule(Surface surface, GuestMemory& memory, uint32_t pc);

    Machine* machine_{};
    bool initialized_{};
    bool open_{};
    uint32_t work_memory_{};
    uint32_t handler_{};
    uint32_t next_slot_{};
    uint64_t last_due_{};
    std::array<uint64_t, kFrameSlots> due_{};
    std::deque<Surface> waiting_;
};
} // namespace nwii::runtime
