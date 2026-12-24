#pragma once

#include "runtime/cafe_guest_arguments.h"

#include <array>
#include <cstdint>
#include <vector>

namespace nwii::runtime {
class CafeRuntime;

// Per-channel GamePad tuning and rumble state that vpad keeps for the sampling
// it does not perform on its own.
class CafeVpadSettings {
public:
    static constexpr uint32_t kChannelCount = 2;
    static constexpr uint32_t kZeroDriftLoose = 0;
    static constexpr uint32_t kZeroDriftStandard = 1;
    static constexpr uint32_t kZeroDriftTight = 2;
    static constexpr uint32_t kZeroDriftNone = 3;
    // A rumble pattern holds up to 120 bits, two per sampling step.
    static constexpr uint32_t kMotorPatternBitsMax = 120;

    void register_handlers(CafeRuntime& runtime);
    const Direction& gyro_direction(uint32_t channel) const {
        return gyro_directions_[channel];
    }
    const Direction& gyro_dir_revise_base(uint32_t channel) const {
        return gyro_dir_revise_bases_[channel];
    }
    float gyro_dir_revise_param(uint32_t channel) const {
        return gyro_dir_revise_params_[channel];
    }
    bool gyro_dir_revise(uint32_t channel) const {
        return gyro_dir_revise_[channel];
    }
    uint32_t gyro_zero_drift_mode(uint32_t channel) const {
        return channel < kChannelCount ? gyro_zero_drift_modes_[channel]
                                       : kZeroDriftNone;
    }
    // The bytes of the rumble pattern in effect; empty while the motor is off.
    const std::vector<uint8_t>& motor_pattern(uint32_t channel) const {
        return motor_patterns_[channel];
    }
    // The number of bits of that pattern that are in use.
    uint32_t motor_pattern_bits(uint32_t channel) const {
        return motor_pattern_bits_[channel];
    }

private:
    void stop_motor(uint32_t channel);

    static constexpr Direction kIdentity{
        {{1.0f, 0.0f, 0.0f}, {0.0f, 1.0f, 0.0f}, {0.0f, 0.0f, 1.0f}}};

    std::array<Direction, kChannelCount> gyro_directions_{kIdentity,
                                                          kIdentity};
    std::array<Direction, kChannelCount> gyro_dir_revise_bases_{};
    std::array<float, kChannelCount> gyro_dir_revise_params_{};
    std::array<uint32_t, kChannelCount> gyro_zero_drift_modes_{
        kZeroDriftStandard, kZeroDriftStandard};
    std::array<bool, kChannelCount> gyro_dir_revise_{};
    std::array<std::vector<uint8_t>, kChannelCount> motor_patterns_{};
    std::array<uint32_t, kChannelCount> motor_pattern_bits_{};
};
} // namespace nwii::runtime
