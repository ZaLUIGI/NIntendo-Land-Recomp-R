#include "runtime/cafe_nn_boss.h"

#include "runtime/cafe_runtime.h"

#include <cstdint>

namespace nwii::runtime {
namespace {
constexpr uint32_t kResultNotConnected = 0xA0223A00;

void answer(CafeRuntime& runtime, const char* symbol, uint32_t value) {
    runtime.register_handler(
        "nn_boss", symbol, [value](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = value;
            return HleAction::return_to_lr;
        });
}

// The task queries count the runs of the task through an optional pointer.
void clear_execution_count(CPUContext& cpu, GuestMemory& memory) {
    if (cpu.gpr[4] != 0) {
        memory.write32(cpu.gpr[4], 0, cpu.pc);
    }
}
} // namespace

void register_nn_boss_handlers(CafeRuntime& runtime) {
    for (const char* symbol :
         {"Initialize__Q2_2nn4bossFv", "Finalize__Q2_2nn4bossFv",
          "Initialize__Q3_2nn4boss17PlayReportSettingFPvUi",
          "Initialize__Q3_2nn4boss4TaskFPCcUi",
          "Register__Q3_2nn4boss4TaskFRQ3_2nn4boss11TaskSetting",
          "Set__Q3_2nn4boss17PlayReportSettingFUiT1",
          "StartScheduling__Q3_2nn4boss4TaskFb",
          "Unregister__Q3_2nn4boss4TaskFv",
          "IsRegistered__Q3_2nn4boss4TaskCFv",
          "Wait__Q3_2nn4boss4TaskFUiQ3_2nn4boss13TaskWaitState"}) {
        answer(runtime, symbol, 0);
    }
    answer(runtime, "IsInitialized__Q2_2nn4bossFv", 1);
    answer(runtime, "Run__Q3_2nn4boss4TaskFb", kResultNotConnected);
    for (const char* symbol :
         {"__ct__Q3_2nn4boss17PlayReportSettingFv",
          "__ct__Q3_2nn4boss4TaskFv",
          "__dt__Q3_2nn4boss17PlayReportSettingFv",
          "__dt__Q3_2nn4boss4TaskFv"}) {
        runtime.register_handler(
            "nn_boss", symbol, [](CPUContext&, GuestMemory&) {
                return HleAction::return_to_lr;
            });
    }
    for (const char* symbol : {"GetTurnState__Q3_2nn4boss4TaskCFPUi",
                               "GetHttpStatusCode__Q3_2nn4boss4TaskCFPUi"}) {
        runtime.register_handler(
            "nn_boss", symbol,
            [](CPUContext& cpu, GuestMemory& memory) {
                clear_execution_count(cpu, memory);
                cpu.gpr[3] = 0;
                return HleAction::return_to_lr;
            });
    }
    runtime.register_handler(
        "nn_boss", "__ct__Q3_2nn4boss10TaskResultFQ2_2nn6Result",
        [](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(cpu.gpr[3], memory.read32(cpu.gpr[4], cpu.pc),
                           cpu.pc);
            return HleAction::return_to_lr;
        });
    // 64-bit lengths come back in r3 and r4.
    for (const char* symbol :
         {"GetContentLength__Q3_2nn4boss4TaskCFPUi",
          "GetProcessedLength__Q3_2nn4boss4TaskCFPUi"}) {
        runtime.register_handler(
            "nn_boss", symbol,
            [](CPUContext& cpu, GuestMemory& memory) {
                clear_execution_count(cpu, memory);
                cpu.gpr[3] = 0;
                cpu.gpr[4] = 0;
                return HleAction::return_to_lr;
            });
    }
}
} // namespace nwii::runtime
