#include "runtime/cafe_wpad.h"

#include "runtime/cafe_runtime.h"

#include <utility>

namespace nwii::runtime {
void CafeWpad::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "padscore", "WPADControlMotor",
        [](CPUContext&, GuestMemory&) { return HleAction::return_to_lr; });
    runtime.register_handler(
        "padscore", "WPADProbe", [](CPUContext& cpu, GuestMemory& memory) {
            if (cpu.gpr[4] != 0) {
                memory.write32(cpu.gpr[4], kDeviceNotFound, cpu.pc);
            }
            cpu.gpr[3] = static_cast<uint32_t>(kErrorNoController);
            return HleAction::return_to_lr;
        });
    const std::pair<const char*, uint32_t> answers[] = {
        {"WPADIsMplsAttached", 0},
        {"WPADControlSpeaker", static_cast<uint32_t>(kErrorNoController)},
        {"WPADCanSendStreamData", 0},
        {"WPADSendStreamData", static_cast<uint32_t>(kErrorNoController)},
        {"WPADGetBatteryLevel", 0},
        {"WPADIsMotorEnabled", 1},
        {"WPADGetSpeakerVolume", kSpeakerVolume},
    };
    for (const auto& [symbol, answer] : answers) {
        runtime.register_handler(
            "padscore", symbol,
            [answer](CPUContext& cpu, GuestMemory&) {
                cpu.gpr[3] = answer;
                return HleAction::return_to_lr;
            });
    }
}
} // namespace nwii::runtime
