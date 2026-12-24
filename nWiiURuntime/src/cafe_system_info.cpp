#include "runtime/cafe_system_info.h"

#include "runtime/cafe_abi.h"
#include "runtime/cafe_runtime.h"

namespace nwii::runtime {
void CafeSystemInfo::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "bspGetHardwareVersion",
        [](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(cpu.gpr[3], abi::kHardwareVersion, cpu.pc);
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
