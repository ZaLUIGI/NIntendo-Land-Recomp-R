#include "runtime/cafe_vpad_settings.h"

#include "runtime/cafe_runtime.h"

#include <algorithm>

namespace nwii::runtime {
void CafeVpadSettings::register_handlers(CafeRuntime& runtime) {
    // Registers a handler that runs only for a valid channel in r3. Calls that
    // return a status always report success.
    const auto per_channel = [&runtime](const char* name, bool returns_status,
                                        auto apply) {
        runtime.register_handler(
            "vpad", name,
            [returns_status, apply](CPUContext& cpu, GuestMemory& memory) {
                if (cpu.gpr[3] < kChannelCount) {
                    apply(cpu, memory, cpu.gpr[3]);
                }
                if (returns_status) {
                    cpu.gpr[3] = 0;
                }
                return HleAction::return_to_lr;
            });
    };
    per_channel("VPADEnableGyroDirRevise", false,
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    gyro_dir_revise_[channel] = true;
                });
    per_channel("VPADDisableGyroDirRevise", false,
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    gyro_dir_revise_[channel] = false;
                });
    per_channel("VPADSetGyroDirReviseBase", false,
                [this](CPUContext& cpu, GuestMemory& memory, uint32_t channel) {
                    gyro_dir_revise_bases_[channel] =
                        read_direction(memory, cpu.gpr[4], cpu.pc);
                });
    per_channel("VPADSetGyroDirReviseParam", false,
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    gyro_dir_revise_params_[channel] = float_argument(cpu, 1);
                });
    per_channel("VPADSetGyroDirection", false,
                [this](CPUContext& cpu, GuestMemory& memory, uint32_t channel) {
                    gyro_directions_[channel] =
                        read_direction(memory, cpu.gpr[4], cpu.pc);
                });
    per_channel("VPADSetGyroZeroDriftMode", false,
                [this](CPUContext& cpu, GuestMemory&, uint32_t channel) {
                    if (cpu.gpr[4] <= kZeroDriftNone) {
                        gyro_zero_drift_modes_[channel] = cpu.gpr[4];
                    }
                });
    per_channel("VPADStopMotor", true,
                [this](CPUContext&, GuestMemory&, uint32_t channel) {
                    stop_motor(channel);
                });
    per_channel("VPADControlMotor", true,
                [this](CPUContext& cpu, GuestMemory& memory, uint32_t channel) {
                    const uint32_t bits =
                        std::min(cpu.gpr[5] & 0xFF, kMotorPatternBitsMax);
                    if (cpu.gpr[4] == 0 || bits == 0) {
                        stop_motor(channel);
                        return;
                    }
                    std::vector<uint8_t> pattern((bits + 7) / 8);
                    memory.read_bytes(cpu.gpr[4], pattern, cpu.pc);
                    motor_patterns_[channel] = std::move(pattern);
                    motor_pattern_bits_[channel] = bits;
                });
    runtime.register_handler(
        "vpad", "VPADGetGyroZeroDriftMode",
        [this](CPUContext& cpu, GuestMemory& memory) {
            memory.write32(cpu.gpr[4], gyro_zero_drift_mode(cpu.gpr[3]),
                           cpu.pc);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    // No headphones are plugged into the GamePad.
    runtime.register_handler("vpadbase", "VPADBASEGetHeadphoneStatus",
                             [](CPUContext& cpu, GuestMemory&) {
                                 cpu.gpr[3] = 0;
                                 return HleAction::return_to_lr;
                             });
}

void CafeVpadSettings::stop_motor(uint32_t channel) {
    motor_patterns_[channel].clear();
    motor_pattern_bits_[channel] = 0;
}
} // namespace nwii::runtime
