#include "runtime/cafe_coreinit.h"

#include "runtime/cafe_report.h"
#include "runtime/cafe_runtime.h"

#include <string>
#include <utility>

namespace nwii::runtime {
void CafeCoreinit::register_process_handlers(CafeRuntime& runtime) {
    register_report_handlers(runtime);
    for (const char* symbol : {"OSBlockThreadsOnExit",
                               "OSSavesDone_ReadyToRelease"}) {
        runtime.register_handler(
            "coreinit", symbol, [](CPUContext&, GuestMemory&) {
                return HleAction::return_to_lr;
            });
    }
    // No variable is set, so every value reads as empty.
    runtime.register_handler(
        "coreinit", "ENVGetEnvironmentVariable",
        [](CPUContext& cpu, GuestMemory& memory) {
            if (cpu.gpr[4] != 0 && cpu.gpr[5] != 0) {
                memory.write8(cpu.gpr[4], 0, cpu.pc);
            }
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSSetScreenCapturePermission",
        [this](CPUContext& cpu, GuestMemory&) {
            const bool allowed = cpu.gpr[3] != 0;
            cpu.gpr[3] = std::exchange(screen_capture_allowed_, allowed);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSPanic",
        [](CPUContext& cpu, GuestMemory& memory) -> HleAction {
            throw GuestFault("guest called OSPanic: " +
                                 format_guest_text(cpu, memory, 2) + " (" +
                                 guest_text(memory, cpu.gpr[3]) + ":" +
                                 std::to_string(cpu.gpr[4]) + "), called by" +
                                 guest_call_chain(cpu, memory),
                             cpu.gpr[3], 1, cpu.lr, MemoryAccess::execute);
        });
    runtime.register_handler(
        "coreinit", "_Exit", [](CPUContext&, GuestMemory&) {
            return HleAction::exit;
        });
}
} // namespace nwii::runtime
