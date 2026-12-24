#include "runtime/cafe_driver_registry.h"
#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <cstdint>
#include <string>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::CafeDriverRegistry;
using nwii::runtime::CafeRuntime;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kRegister = 0xC0004000;
constexpr uint32_t kInterface = 0x10000000;
constexpr uint32_t kPriority = 250;
constexpr uint32_t kDriverId = 1;

ExecutionImage make_image() {
    ExecutionImage image;
    const uint8_t blr[4] = {0x4E, 0x80, 0x00, 0x20};
    image.memory.map(kReturn, 4, {true, false, true}, blr);
    image.memory.map(kInterface, 0x100, {true, true, false});
    for (uint32_t index = 0; index < 5; ++index) {
        image.memory.write32(kInterface + index * 4, 0x03000000 + index * 0x10,
                             0);
    }
    image.imports.emplace(
        kRegister,
        nwii::runtime::ImportTarget{"coreinit", "OSDriver_Register"});
    return image;
}

nwii::runtime::ExecutionStop register_driver(Executor& executor,
                                             CPUContext& cpu,
                                             uint32_t module_handle,
                                             uint32_t driver_id) {
    cpu.pc = kRegister;
    cpu.lr = kReturn;
    cpu.gpr[3] = module_handle;
    cpu.gpr[4] = kPriority;
    cpu.gpr[5] = kInterface;
    cpu.gpr[6] = driver_id;
    return executor.run(cpu, cpu.instruction_count + 1);
}

void test_registered_driver_is_kept_as_passed() {
    auto image = make_image();
    CafeRuntime cafe(image);
    CafeDriverRegistry drivers;
    drivers.register_handlers(cafe);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    const auto stop = register_driver(executor, cpu, 0, kDriverId);
    test::require(stop.category == StopCategory::instruction_budget &&
                      cpu.gpr[3] == 0,
                  "registering a driver returns success");
    const auto* driver = drivers.find(0, kDriverId);
    test::require(driver != nullptr && driver->priority == kPriority &&
                      driver->interface_address == kInterface &&
                      driver->callbacks[0] == 0x03000000 &&
                      driver->callbacks[4] == 0x03000040,
                  "the registry keeps the interface table as passed");
    test::require(drivers.find(0, 2) == nullptr &&
                      drivers.find(1, kDriverId) == nullptr,
                  "other drivers are not registered");
}

void test_same_driver_twice_faults() {
    auto image = make_image();
    CafeRuntime cafe(image);
    CafeDriverRegistry drivers;
    drivers.register_handlers(cafe);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    register_driver(executor, cpu, 0, kDriverId);
    const auto stop = register_driver(executor, cpu, 0, kDriverId);
    test::require(stop.category == StopCategory::guest_fault &&
                      std::string{stop.reason}.find("driver 1") !=
                          std::string::npos,
                  "a second registration of the same driver faults");
    test::require(register_driver(executor, cpu, 7, kDriverId).category ==
                      StopCategory::instruction_budget,
                  "the same id under another module is a different driver");
}
} // namespace

int main() {
    test_registered_driver_is_kept_as_passed();
    test_same_driver_twice_faults();
}
