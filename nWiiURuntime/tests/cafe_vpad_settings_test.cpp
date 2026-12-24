#include "runtime/cafe_runtime.h"
#include "runtime/cafe_vpad_settings.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <array>
#include <bit>
#include <cstdint>
#include <string>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::CafeRuntime;
using nwii::runtime::CafeVpadSettings;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kImportBase = 0xC0008000;
struct Symbol {
    const char* module;
    const char* name;
};
constexpr std::array<Symbol, 10> kSymbols{{
    {"vpad", "VPADEnableGyroDirRevise"},
    {"vpad", "VPADDisableGyroDirRevise"},
    {"vpad", "VPADSetGyroDirReviseBase"},
    {"vpad", "VPADSetGyroDirReviseParam"},
    {"vpad", "VPADSetGyroDirection"},
    {"vpad", "VPADSetGyroZeroDriftMode"},
    {"vpad", "VPADGetGyroZeroDriftMode"},
    {"vpad", "VPADControlMotor"},
    {"vpad", "VPADStopMotor"},
    {"vpadbase", "VPADBASEGetHeadphoneStatus"},
}};

uint32_t import_address(const std::string& name) {
    for (uint32_t index = 0; index < kSymbols.size(); ++index) {
        if (name == kSymbols[index].name) {
            return kImportBase + index * 4;
        }
    }
    test::require(false, "unknown symbol " + name);
    return 0;
}

ExecutionImage make_image() {
    ExecutionImage image;
    const uint8_t blr[4] = {0x4E, 0x80, 0x00, 0x20};
    image.memory.map(kReturn, 4, {true, false, true}, blr);
    image.memory.map(kData, 0x100, {true, true, false});
    for (uint32_t index = 0; index < kSymbols.size(); ++index) {
        image.imports.emplace(
            kImportBase + index * 4,
            nwii::runtime::ImportTarget{kSymbols[index].module,
                                        kSymbols[index].name});
    }
    return image;
}

struct Fixture {
    ExecutionImage image{make_image()};
    CafeRuntime cafe{image};
    CafeVpadSettings settings;
    Executor executor{image};
    CPUContext cpu;

    Fixture() {
        settings.register_handlers(cafe);
        cafe.register_imports(executor);
    }

    void call(const std::string& name) {
        cpu.pc = import_address(name);
        cpu.lr = kReturn;
        const auto stop = executor.run(cpu, cpu.instruction_count + 1);
        test::require(stop.category == StopCategory::instruction_budget &&
                          cpu.pc == kReturn,
                      name + " returns");
    }

    void write_floats(uint32_t address, uint32_t first, uint32_t count) {
        for (uint32_t index = 0; index < count; ++index) {
            image.memory.write32(address + index * 4,
                                 std::bit_cast<uint32_t>(float(first + index)),
                                 0);
        }
    }
};

void test_gyro_direction_starts_as_identity_and_is_read_from_one_pointer() {
    Fixture fixture;
    const auto& direction = fixture.settings.gyro_direction(1);
    test::require(direction[0][0] == 1.0f && direction[1][1] == 1.0f &&
                      direction[2][2] == 1.0f && direction[0][1] == 0.0f,
                  "the direction starts as the identity");
    fixture.write_floats(kData, 1, 9);
    fixture.cpu.gpr[3] = 1;
    fixture.cpu.gpr[4] = kData;
    fixture.call("VPADSetGyroDirection");
    test::require(direction[0][0] == 1.0f && direction[1][0] == 4.0f &&
                      direction[2][2] == 9.0f,
                  "the channel keeps the x, y and z axes");
    test::require(fixture.settings.gyro_direction(0)[1][0] == 0.0f,
                  "the other channel is untouched");
}

void test_gyro_revise_settings_are_kept_per_channel() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 1;
    fixture.call("VPADEnableGyroDirRevise");
    test::require(fixture.settings.gyro_dir_revise(1) &&
                      !fixture.settings.gyro_dir_revise(0),
                  "only the named channel is enabled");
    fixture.cpu.gpr[3] = 1;
    fixture.call("VPADDisableGyroDirRevise");
    test::require(!fixture.settings.gyro_dir_revise(1),
                  "the channel is disabled again");
    fixture.write_floats(kData, 21, 9);
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.call("VPADSetGyroDirReviseBase");
    test::require(fixture.settings.gyro_dir_revise_base(0)[2][2] == 29.0f,
                  "the channel keeps the base direction");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.fpr[1][0] = std::bit_cast<uint64_t>(0.5);
    fixture.call("VPADSetGyroDirReviseParam");
    test::require(fixture.settings.gyro_dir_revise_param(0) == 0.5f &&
                      fixture.settings.gyro_dir_revise_param(1) == 0.0f,
                  "the channel keeps the power");
    fixture.cpu.gpr[3] = 5;
    fixture.call("VPADSetGyroDirReviseBase");
}

void test_gyro_zero_drift_mode_is_written_through_the_pointer() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.call("VPADGetGyroZeroDriftMode");
    test::require(fixture.cpu.gpr[3] == 0 &&
                      fixture.image.memory.read32(kData, 0) ==
                          CafeVpadSettings::kZeroDriftStandard,
                  "a channel starts in the standard mode");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = CafeVpadSettings::kZeroDriftTight;
    fixture.call("VPADSetGyroZeroDriftMode");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData + 4;
    fixture.call("VPADGetGyroZeroDriftMode");
    test::require(fixture.image.memory.read32(kData + 4, 0) ==
                      CafeVpadSettings::kZeroDriftTight,
                  "the channel reads back its mode");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = 9;
    fixture.call("VPADSetGyroZeroDriftMode");
    test::require(fixture.settings.gyro_zero_drift_mode(0) ==
                      CafeVpadSettings::kZeroDriftTight,
                  "an unknown mode is ignored");
    fixture.cpu.gpr[3] = 7;
    fixture.cpu.gpr[4] = kData + 8;
    fixture.call("VPADGetGyroZeroDriftMode");
    test::require(fixture.image.memory.read32(kData + 8, 0) ==
                      CafeVpadSettings::kZeroDriftNone,
                  "an unknown channel reports no correction");
}

void test_motor_pattern_is_kept_until_stopped() {
    Fixture fixture;
    const uint8_t pattern[3] = {0xAA, 0x55, 0xFF};
    fixture.image.memory.write_bytes(kData, pattern, 0);
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.cpu.gpr[5] = 20;
    fixture.call("VPADControlMotor");
    test::require(fixture.cpu.gpr[3] == 0, "the call reports success");
    const auto& kept = fixture.settings.motor_pattern(0);
    test::require(kept.size() == 3 && kept[0] == 0xAA && kept[2] == 0xFF &&
                      fixture.settings.motor_pattern_bits(0) == 20,
                  "the channel keeps the pattern bytes");
    test::require(fixture.settings.motor_pattern(1).empty(),
                  "the other channel stays still");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.cpu.gpr[5] = 0;
    fixture.call("VPADControlMotor");
    test::require(fixture.settings.motor_pattern(0).empty(),
                  "a zero length stops the motor");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.cpu.gpr[5] = 200;
    fixture.call("VPADControlMotor");
    test::require(fixture.settings.motor_pattern_bits(0) ==
                          CafeVpadSettings::kMotorPatternBitsMax &&
                      fixture.settings.motor_pattern(0).size() == 15,
                  "a long pattern is cut to 120 bits");
    fixture.cpu.gpr[3] = 0;
    fixture.call("VPADStopMotor");
    test::require(fixture.cpu.gpr[3] == 0 &&
                      fixture.settings.motor_pattern(0).empty() &&
                      fixture.settings.motor_pattern_bits(0) == 0,
                  "stopping clears the pattern");
}

void test_no_headphones_are_plugged_in() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 1;
    fixture.call("VPADBASEGetHeadphoneStatus");
    test::require(fixture.cpu.gpr[3] == 0, "the GamePad has no headphones");
}
} // namespace

int main() {
    test_gyro_direction_starts_as_identity_and_is_read_from_one_pointer();
    test_gyro_revise_settings_are_kept_per_channel();
    test_gyro_zero_drift_mode_is_written_through_the_pointer();
    test_motor_pattern_is_kept_until_stopped();
    test_no_headphones_are_plugged_in();
}
