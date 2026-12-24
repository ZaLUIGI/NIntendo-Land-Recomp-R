#include "runtime/cafe_driver_registry.h"

#include "runtime/cafe_runtime.h"

#include <string>

namespace nwii::runtime {
const CafeDriverRegistry::Driver*
CafeDriverRegistry::find(uint32_t module_handle, int32_t driver_id) const {
    const auto found = drivers_.find({module_handle, driver_id});
    return found == drivers_.end() ? nullptr : &found->second;
}

void CafeDriverRegistry::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "OSDriver_Register",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t module_handle = cpu.gpr[3];
            const auto priority = static_cast<int32_t>(cpu.gpr[4]);
            const uint32_t interface_address = cpu.gpr[5];
            const auto driver_id = static_cast<int32_t>(cpu.gpr[6]);
            if (find(module_handle, driver_id) != nullptr) {
                throw GuestFault("driver " + std::to_string(driver_id) +
                                     " is already registered",
                                 interface_address, 4, cpu.pc,
                                 MemoryAccess::read);
            }
            Driver driver{priority, interface_address, {}};
            for (uint32_t index = 0; index < kCallbackCount; ++index) {
                driver.callbacks[index] =
                    memory.read32(interface_address + index * 4, cpu.pc);
            }
            drivers_.emplace(std::make_pair(module_handle, driver_id),
                             driver);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
