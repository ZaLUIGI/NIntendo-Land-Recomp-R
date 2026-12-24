#include "runtime/cafe_kpad_settings.h"

#include "runtime/cafe_runtime.h"

namespace nwii::runtime {
namespace {
constexpr float kDpdReviseDisabled = -1.0f;
// No remote is connected, so no correction is ever applied.
constexpr float kDpdReviseApplied = 0.0f;
} // namespace

void CafeKpadSettings::register_handlers(CafeRuntime& runtime) {
    // Registers a handler that runs only for a valid channel in r3.
    const auto per_channel = [&runtime](const char* name, auto apply) {
        runtime.register_handler(
            "padscore", name,
            [apply](CPUContext& cpu, GuestMemory& memory) {
                if (cpu.gpr[3] < kChannelCount) {
                    apply(cpu, memory, cpu.gpr[3]);
                }
                return HleAction::return_to_lr;
            });
    };
    runtime.register_handler(
        "padscore", "KPADSetPosParam", [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[3] < kChannelCount) {
                position_params_[cpu.gpr[3]] = {float_argument(cpu, 1),
                                                float_argument(cpu, 2)};
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "padscore", "KPADEnableStickCrossClamp",
        [this](CPUContext&, GuestMemory&) {
            stick_cross_clamp_ = true;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "padscore", "KPADGetMplsZeroDriftMode",
        [this](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(cpu.gpr[4], zero_drift_mode(cpu.gpr[3]), cpu.pc);
            return HleAction::return_to_lr;
        });
    per_channel("KPADSetMplsZeroDriftMode",
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    zero_drift_modes_[channel] = cpu.gpr[4];
                });
    per_channel("KPADSetMplsDirection",
                [this](CPUContext& cpu, GuestMemory& memory, uint32_t channel) {
                    mpls_directions_[channel] =
                        read_direction(memory, cpu.gpr[4], cpu.pc);
                });
    per_channel("KPADSetMplsDirReviseBase",
                [this](CPUContext& cpu, GuestMemory& memory, uint32_t channel) {
                    mpls_dir_revise_bases_[channel] =
                        read_direction(memory, cpu.gpr[4], cpu.pc);
                });
    per_channel("KPADSetMplsDirReviseParam",
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    mpls_dir_revise_params_[channel] = float_argument(cpu, 1);
                });
    per_channel("KPADSetMplsDpdReviseParam",
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    mpls_dpd_revise_params_[channel] = float_argument(cpu, 1);
                });
    per_channel("KPADEnableMpls",
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    mpls_enabled_[channel] = true;
                    mpls_modes_[channel] = cpu.gpr[4];
                });
    per_channel("KPADDisableMpls",
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    mpls_enabled_[channel] = false;
                });
    per_channel("KPADEnableMplsDirRevise",
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    mpls_dir_revise_[channel] = true;
                });
    per_channel("KPADDisableMplsDirRevise",
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    mpls_dir_revise_[channel] = false;
                });
    per_channel("KPADEnableMplsDpdRevise",
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    mpls_dpd_revise_[channel] = true;
                });
    per_channel("KPADDisableMplsDpdRevise",
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    mpls_dpd_revise_[channel] = false;
                });
    runtime.register_handler(
        "padscore", "KPADIsEnableMplsDpdRevise",
        [this](CPUContext& cpu, GuestMemory&) {
            const bool enabled = cpu.gpr[3] < kChannelCount &&
                                 mpls_dpd_revise_[cpu.gpr[3]];
            return_float(cpu, enabled ? kDpdReviseApplied : kDpdReviseDisabled);
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
