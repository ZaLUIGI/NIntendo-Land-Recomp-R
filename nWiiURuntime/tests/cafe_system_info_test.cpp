#include "runtime/cafe_abi.h"
#include "runtime/machine.h"
#include "test_support.h"

#include <cstdint>

namespace {
using nwii::runtime::ExecutionImage;
using nwii::runtime::ExecutionStop;
using nwii::runtime::Machine;
using nwii::runtime::StopCategory;
namespace abi = nwii::runtime::abi;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kGetHardwareVersion = 0xC0001000;

ExecutionImage make_image() {
    ExecutionImage image;
    image.stack_base = 0x4FF00000;
    image.stack_top = 0x50000000;
    image.memory.map(kReturn, 0x20, {true, false, true},
                     {reinterpret_cast<const uint8_t*>(
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"),
                      0x20});
    image.memory.map(kData, 0x1000, {true, true, false});
    image.imports.emplace(kGetHardwareVersion,
                          nwii::runtime::ImportTarget{
                              "coreinit", "bspGetHardwareVersion"});
    return image;
}

ExecutionStop call(Machine& machine, uint32_t address, uint32_t r3 = 0,
                   uint32_t r4 = 0) {
    auto& cpu = machine.main_context();
    cpu.running = true;
    cpu.pc = address;
    cpu.lr = kReturn;
    cpu.gpr[3] = r3;
    cpu.gpr[4] = r4;
    return machine.run(1, 1);
}

void test_hardware_version_reports_the_latte_generation() {
    auto image = make_image();
    Machine machine(image);
    call(machine, kGetHardwareVersion, kData);
    test::require(machine.main_context().gpr[3] == 1,
                  "the hardware version query succeeds");
    test::require(image.memory.read32(kData, 0) == abi::kHardwareVersion,
                  "the version is stored at the pointer");
}
} // namespace

int main() { test_hardware_version_reports_the_latte_generation(); }
