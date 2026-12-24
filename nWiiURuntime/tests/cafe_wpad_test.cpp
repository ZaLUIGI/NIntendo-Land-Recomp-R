#include "runtime/cafe_runtime.h"
#include "runtime/cafe_wpad.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <cstdint>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::CafeRuntime;
using nwii::runtime::CafeWpad;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kControlMotor = 0xC0008000;

ExecutionImage make_image() {
    ExecutionImage image;
    const uint8_t blr[4] = {0x4E, 0x80, 0x00, 0x20};
    image.memory.map(kReturn, 4, {true, false, true}, blr);
    image.imports.emplace(kControlMotor, nwii::runtime::ImportTarget{
                                             "padscore", "WPADControlMotor"});
    return image;
}

void invoke(Executor& executor, CPUContext& cpu, uint32_t import,
            const char* what) {
    cpu.pc = import;
    cpu.lr = kReturn;
    const auto stop = executor.run(cpu, cpu.instruction_count + 1);
    test::require(stop.category == StopCategory::instruction_budget &&
                      cpu.pc == kReturn,
                  what);
}

void test_motor_command_without_a_remote_does_nothing() {
    auto image = make_image();
    CafeRuntime cafe(image);
    CafeWpad wpad;
    wpad.register_handlers(cafe);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    cpu.gpr[3] = 0;
    cpu.gpr[4] = 1;
    invoke(executor, cpu, kControlMotor, "WPADControlMotor returns");
}
void test_no_channel_has_a_remote() {
    auto image = make_image();
    constexpr uint32_t kProbe = kControlMotor + 4;
    constexpr uint32_t kType = 0x10000000;
    image.imports.emplace(
        kProbe, nwii::runtime::ImportTarget{"padscore", "WPADProbe"});
    image.memory.map(kType, 0x100, {true, true, false});
    CafeRuntime cafe(image);
    CafeWpad wpad;
    wpad.register_handlers(cafe);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    cpu.gpr[3] = 0;
    cpu.gpr[4] = kType;
    invoke(executor, cpu, kProbe, "WPADProbe returns");
    test::require(static_cast<int32_t>(cpu.gpr[3]) ==
                          CafeWpad::kErrorNoController &&
                      image.memory.read32(kType, 0) ==
                          CafeWpad::kDeviceNotFound,
                  "WPADProbe finds no device");
}
} // namespace

int main() {
    test_motor_command_without_a_remote_does_nothing();
    test_no_channel_has_a_remote();
}
