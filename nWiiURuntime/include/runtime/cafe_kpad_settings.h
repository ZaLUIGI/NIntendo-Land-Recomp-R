#pragma once

#include "runtime/cafe_guest_arguments.h"

#include <array>
#include <cstdint>

namespace nwii::runtime {
class CafeRuntime;

// Per-channel controller tuning that padscore keeps for the sampling it never
// performs here, because no controller is connected.
class CafeKpadSettings {
public:
    static constexpr uint32_t kChannelCount = 4;
    static constexpr uint32_t kZeroDriftStandard = 1;

    struct PositionParams {
        float play_radius{};
        float sensitivity{};
    };

    void register_handlers(CafeRuntime& runtime);
    uint32_t zero_drift_mode(uint32_t channel) const {
        return channel < kChannelCount ? zero_drift_modes_[channel]
                                       : kZeroDriftStandard;
    }
    const Direction& mpls_direction(uint32_t channel) const {
        return mpls_directions_[channel];
    }
    const Direction& mpls_dir_revise_base(uint32_t channel) const {
        return mpls_dir_revise_bases_[channel];
    }
    float mpls_dir_revise_param(uint32_t channel) const {
        return mpls_dir_revise_params_[channel];
    }
    float mpls_dpd_revise_param(uint32_t channel) const {
        return mpls_dpd_revise_params_[channel];
    }
    bool mpls_dir_revise(uint32_t channel) const {
        return mpls_dir_revise_[channel];
    }
    bool mpls_dpd_revise(uint32_t channel) const {
        return mpls_dpd_revise_[channel];
    }
    bool mpls_enabled(uint32_t channel) const {
        return mpls_enabled_[channel];
    }
    // The mode given with the last enable of the channel.
    uint32_t mpls_mode(uint32_t channel) const { return mpls_modes_[channel]; }
    bool stick_cross_clamp() const { return stick_cross_clamp_; }
    const PositionParams& position_params(uint32_t channel) const {
        return position_params_[channel];
    }

private:
    std::array<PositionParams, kChannelCount> position_params_{};
    std::array<uint32_t, kChannelCount> zero_drift_modes_{
        kZeroDriftStandard, kZeroDriftStandard, kZeroDriftStandard,
        kZeroDriftStandard};
    std::array<Direction, kChannelCount> mpls_directions_{};
    std::array<Direction, kChannelCount> mpls_dir_revise_bases_{};
    std::array<float, kChannelCount> mpls_dir_revise_params_{};
    std::array<float, kChannelCount> mpls_dpd_revise_params_{};
    std::array<uint32_t, kChannelCount> mpls_modes_{};
    std::array<bool, kChannelCount> mpls_dir_revise_{};
    std::array<bool, kChannelCount> mpls_dpd_revise_{};
    std::array<bool, kChannelCount> mpls_enabled_{};
    bool stick_cross_clamp_{};
};
} // namespace nwii::runtime
