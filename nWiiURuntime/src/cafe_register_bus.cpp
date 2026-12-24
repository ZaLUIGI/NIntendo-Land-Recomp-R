#include "runtime/cafe_register_bus.h"

#include "runtime/cafe_runtime.h"
#include "runtime/cafe_serial_interface.h"
#include "runtime/cafe_video_interface.h"
#include "runtime/cpu_context.h"
#include "runtime/memory.h"

#include <string>

namespace nwii::runtime {
namespace {
[[noreturn]] void unknown_interface(const CPUContext& cpu,
                                    uint32_t interface) {
    throw GuestFault("unmodelled register interface " +
                         std::to_string(interface),
                     cpu.gpr[4], 4, cpu.pc, MemoryAccess::read);
}
} // namespace

void CafeRegisterBus::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "__OSReadRegister32Ex",
        [this](CPUContext& cpu, GuestMemory&) {
            switch (cpu.gpr[3]) {
            case CafeSerialInterface::kInterfaceId:
                cpu.gpr[3] = serial_.read(cpu);
                break;
            case CafeVideoInterface::kWindowInterfaceId:
                cpu.gpr[3] = video_.read_window(cpu);
                break;
            default:
                unknown_interface(cpu, cpu.gpr[3]);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "__OSWriteRegister32Ex",
        [this](CPUContext& cpu, GuestMemory&) {
            switch (cpu.gpr[3]) {
            case CafeSerialInterface::kInterfaceId:
                serial_.write(cpu);
                break;
            case CafeVideoInterface::kWindowInterfaceId:
                video_.write_window(cpu);
                break;
            default:
                unknown_interface(cpu, cpu.gpr[3]);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler("coreinit", "OSReadRegister16",
                             [this](CPUContext& cpu, GuestMemory&) {
                                 cpu.gpr[3] = video_.read_direct(cpu);
                                 return HleAction::return_to_lr;
                             });
    runtime.register_handler("coreinit", "OSWriteRegister16",
                             [this](CPUContext& cpu, GuestMemory&) {
                                 video_.write_direct(cpu);
                                 return HleAction::return_to_lr;
                             });
    runtime.register_handler("coreinit", "OSEnforceInorderIO",
                             [](CPUContext&, GuestMemory&) {
                                 return HleAction::return_to_lr;
                             });
}
} // namespace nwii::runtime
