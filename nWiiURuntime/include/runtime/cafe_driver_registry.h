#pragma once

#include <array>
#include <cstdint>
#include <map>
#include <utility>

namespace nwii::runtime {
class CafeRuntime;

// Drivers that modules register with the OS. Their callbacks belong to
// foreground and background switches, which this runtime never produces.
class CafeDriverRegistry {
public:
    static constexpr uint32_t kCallbackCount = 5;

    struct Driver {
        int32_t priority;
        uint32_t interface_address;
        std::array<uint32_t, kCallbackCount> callbacks;
    };

    void register_handlers(CafeRuntime& runtime);
    const Driver* find(uint32_t module_handle, int32_t driver_id) const;

private:
    std::map<std::pair<uint32_t, int32_t>, Driver> drivers_;
};
} // namespace nwii::runtime
