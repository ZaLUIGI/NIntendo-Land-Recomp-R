#include "runtime/cafe_kpad_settings.h"
#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <array>
#include <bit>
#include <cstdint>
#include <string>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::CafeKpadSettings;
using nwii::runtime::CafeRuntime;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kImportBase = 0xC0008000;
constexpr std::array<const char*, 15> kSymbols{
    "KPADSetPosParam",         "KPADEnableStickCrossClamp",
    "KPADGetMplsZeroDriftMode", "KPADSetMplsZeroDriftMode",
    "KPADSetMplsDirection",     "KPADEnableMplsDirRevise",
    "KPADDisableMplsDirRevise", "KPADSetMplsDirReviseBase",
    "KPADSetMplsDirReviseParam", "KPADSetMplsDpdReviseParam",
    "KPADEnableMpls",           "KPADDisableMpls",
    "KPADEnableMplsDpdRevise",  "KPADDisableMplsDpdRevise",
    "KPADIsEnableMplsDpdRevise"};

uint32_t import_address(const std::string& symbol) {
    for (uint32_t index = 0; index < kSymbols.size(); ++index) {
        if (symbol == kSymbols[index]) {
            return kImportBase + index * 4;
        }
    }
    test::require(false, "unknown symbol " + symbol);
    return 0;
}

ExecutionImage make_image() {
    ExecutionImage image;
    const uint8_t blr[4] = {0x4E, 0x80, 0x00, 0x20};
    image.memory.map(kReturn, 4, {true, false, true}, blr);
    image.memory.map(kData, 0x100, {true, true, false});
    for (uint32_t index = 0; index < kSymbols.size(); ++index) {
        image.imports.emplace(kImportBase + index * 4,
                              nwii::runtime::ImportTarget{"padscore",
                                                          kSymbols[index]});
    }
    return image;
}

struct Fixture {
    ExecutionImage image{make_image()};
    CafeRuntime cafe{image};
    CafeKpadSettings settings;
    Executor executor{image};
    CPUContext cpu;

    Fixture() {
        settings.register_handlers(cafe);
        cafe.register_imports(executor);
    }

    void call(const std::string& symbol) {
        cpu.pc = import_address(symbol);
        cpu.lr = kReturn;
        const auto stop = executor.run(cpu, cpu.instruction_count + 1);
        test::require(stop.category == StopCategory::instruction_budget &&
                          cpu.pc == kReturn,
                      symbol + " returns");
    }

    void write_floats(uint32_t address, uint32_t first, uint32_t count) {
        for (uint32_t index = 0; index < count; ++index) {
            image.memory.write32(address + index * 4,
                                 std::bit_cast<uint32_t>(float(first + index)),
                                 0);
        }
    }
};

void set_float(CPUContext& cpu, uint32_t reg, double value) {
    cpu.fpr[reg][0] = std::bit_cast<uint64_t>(value);
}

void test_position_params_are_kept_per_channel() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 2;
    set_float(fixture.cpu, 1, 0.5);
    set_float(fixture.cpu, 2, 1.25);
    fixture.call("KPADSetPosParam");
    const auto& settings = fixture.settings;
    test::require(settings.position_params(2).play_radius == 0.5f &&
                      settings.position_params(2).sensitivity == 1.25f,
                  "the channel keeps the radius and sensitivity");
    test::require(settings.position_params(0).play_radius == 0.0f &&
                      settings.position_params(3).sensitivity == 0.0f,
                  "other channels are untouched");
    fixture.cpu.gpr[3] = 4;
    fixture.call("KPADSetPosParam");
}

void test_stick_cross_clamp_is_enabled_by_the_call() {
    Fixture fixture;
    test::require(!fixture.settings.stick_cross_clamp(),
                  "stick clamping starts off");
    fixture.call("KPADEnableStickCrossClamp");
    test::require(fixture.settings.stick_cross_clamp(),
                  "the call turns stick clamping on");
}

void test_zero_drift_mode_is_written_through_the_pointer() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 1;
    fixture.cpu.gpr[4] = kData;
    fixture.cpu.gpr[5] = 0x77777777;
    fixture.call("KPADGetMplsZeroDriftMode");
    test::require(fixture.image.memory.read32(kData, 0) ==
                      CafeKpadSettings::kZeroDriftStandard,
                  "a channel starts in the standard mode");
    fixture.cpu.gpr[3] = 1;
    fixture.cpu.gpr[4] = 2;
    fixture.call("KPADSetMplsZeroDriftMode");
    fixture.cpu.gpr[3] = 1;
    fixture.cpu.gpr[4] = kData + 4;
    fixture.call("KPADGetMplsZeroDriftMode");
    test::require(fixture.image.memory.read32(kData + 4, 0) == 2,
                  "the channel reads back its mode");
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData + 8;
    fixture.call("KPADGetMplsZeroDriftMode");
    test::require(fixture.image.memory.read32(kData + 8, 0) ==
                      CafeKpadSettings::kZeroDriftStandard,
                  "another channel keeps the standard mode");
    fixture.cpu.gpr[3] = 9;
    fixture.cpu.gpr[4] = kData + 12;
    fixture.call("KPADGetMplsZeroDriftMode");
    test::require(fixture.image.memory.read32(kData + 12, 0) ==
                      CafeKpadSettings::kZeroDriftStandard,
                  "an unknown channel reports the standard mode");
}

void test_direction_is_read_from_one_pointer() {
    Fixture fixture;
    fixture.write_floats(kData, 1, 9);
    fixture.cpu.gpr[3] = 3;
    fixture.cpu.gpr[4] = kData;
    fixture.call("KPADSetMplsDirection");
    const auto& axes = fixture.settings.mpls_direction(3);
    test::require(axes[0][0] == 1.0f && axes[0][2] == 3.0f &&
                      axes[1][1] == 5.0f && axes[2][2] == 9.0f,
                  "the channel keeps the x, y and z axes");
    test::require(fixture.settings.mpls_direction(0)[0][0] == 0.0f,
                  "other channels are untouched");
}

void test_direction_revise_base_is_kept_per_channel() {
    Fixture fixture;
    fixture.write_floats(kData, 11, 9);
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = kData;
    fixture.call("KPADSetMplsDirReviseBase");
    const auto& base = fixture.settings.mpls_dir_revise_base(0);
    test::require(base[0][0] == 11.0f && base[2][2] == 19.0f,
                  "the channel keeps the base direction");
    test::require(fixture.settings.mpls_direction(0)[0][0] == 0.0f,
                  "the direction itself is untouched");
    fixture.cpu.gpr[3] = 4;
    fixture.call("KPADSetMplsDirReviseBase");
}

void test_revise_parameters_are_kept_per_channel() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 2;
    set_float(fixture.cpu, 1, 0.75);
    fixture.call("KPADSetMplsDirReviseParam");
    set_float(fixture.cpu, 1, 0.25);
    fixture.call("KPADSetMplsDpdReviseParam");
    test::require(fixture.settings.mpls_dir_revise_param(2) == 0.75f &&
                      fixture.settings.mpls_dpd_revise_param(2) == 0.25f,
                  "the channel keeps both powers");
    test::require(fixture.settings.mpls_dir_revise_param(1) == 0.0f,
                  "other channels are untouched");
}

void test_direction_revise_is_switched_per_channel() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 1;
    fixture.call("KPADEnableMplsDirRevise");
    test::require(fixture.settings.mpls_dir_revise(1) &&
                      !fixture.settings.mpls_dir_revise(0),
                  "only the named channel is enabled");
    fixture.cpu.gpr[3] = 1;
    fixture.call("KPADDisableMplsDirRevise");
    test::require(!fixture.settings.mpls_dir_revise(1),
                  "the channel is disabled again");
}

void test_motion_plus_is_enabled_with_its_mode() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 0;
    fixture.cpu.gpr[4] = 5;
    fixture.call("KPADEnableMpls");
    test::require(fixture.settings.mpls_enabled(0) &&
                      fixture.settings.mpls_mode(0) == 5 &&
                      !fixture.settings.mpls_enabled(1),
                  "the channel is enabled with its mode");
    fixture.cpu.gpr[3] = 0;
    fixture.call("KPADDisableMpls");
    test::require(!fixture.settings.mpls_enabled(0),
                  "the channel is disabled again");
    fixture.cpu.gpr[3] = 7;
    fixture.call("KPADDisableMpls");
}

void test_dpd_revise_reports_the_correction_applied() {
    Fixture fixture;
    fixture.cpu.gpr[3] = 3;
    fixture.call("KPADIsEnableMplsDpdRevise");
    test::require(std::bit_cast<double>(fixture.cpu.fpr[1][0]) == -1.0,
                  "a disabled correction reports -1");
    fixture.cpu.gpr[3] = 3;
    fixture.call("KPADEnableMplsDpdRevise");
    test::require(fixture.settings.mpls_dpd_revise(3),
                  "the channel is enabled");
    fixture.cpu.gpr[3] = 3;
    fixture.call("KPADIsEnableMplsDpdRevise");
    test::require(std::bit_cast<double>(fixture.cpu.fpr[1][0]) == 0.0,
                  "an enabled correction applies nothing without a remote");
    fixture.cpu.gpr[3] = 3;
    fixture.call("KPADDisableMplsDpdRevise");
    fixture.cpu.gpr[3] = 3;
    fixture.call("KPADIsEnableMplsDpdRevise");
    test::require(std::bit_cast<double>(fixture.cpu.fpr[1][0]) == -1.0,
                  "the correction is disabled again");
}
} // namespace

int main() {
    test_direction_revise_is_switched_per_channel();
    test_direction_is_read_from_one_pointer();
    test_direction_revise_base_is_kept_per_channel();
    test_revise_parameters_are_kept_per_channel();
    test_motion_plus_is_enabled_with_its_mode();
    test_dpd_revise_reports_the_correction_applied();
    test_zero_drift_mode_is_written_through_the_pointer();
    test_position_params_are_kept_per_channel();
    test_stick_cross_clamp_is_enabled_by_the_call();
}
