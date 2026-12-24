#pragma once

#include <cstdint>

namespace nwii::runtime {
class CafeRuntime;

// Wii Remote channels, none of which ever has a remote connected.
class CafeWpad {
public:
    static constexpr int32_t kErrorNoController = -1;
    static constexpr uint8_t kDeviceNotFound = 253;
    static constexpr uint32_t kSpeakerVolume = 64;

    void register_handlers(CafeRuntime& runtime);
};
} // namespace nwii::runtime
