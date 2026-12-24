#include "runtime/cafe_sysapp.h"

#include "runtime/cafe_runtime.h"

#include <array>
#include <cstdint>

namespace nwii::runtime {
namespace {
// Title ids of the console's applications by system application id, for the
// Japanese region. Each other region has its own block of ids above these.
constexpr std::array<uint64_t, 12> kSystemTitles{
    0x0005001010040000, // Wii U Menu
    0x0005001010047000, // System Settings
    0x0005001010048000, // Parental Controls
    0x0005001010049000, // User Settings
    0x000500101004A000, // Mii Maker
    0x000500101004B000, // Account Settings
    0x000500101004C000, // Daily Log
    0x000500101004D000, // Notifications
    0x000500101004E000, // Health and Safety Information
    0x0005001B10059000, // Electronic Manual
    0x000500101005A000, // Wii U Chat
    0x0005001010062000, // Data Transfer
};
constexpr uint64_t kAmericanRegionOffset = 0x100;
} // namespace

void register_sysapp_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "sysapp", "_SYSGetSystemApplicationTitleId",
        [](CPUContext& cpu, GuestMemory&) {
            const uint32_t id = cpu.gpr[3];
            const uint64_t title =
                id < kSystemTitles.size()
                    ? kSystemTitles[id] + kAmericanRegionOffset
                    : 0;
            cpu.gpr[3] = static_cast<uint32_t>(title >> 32);
            cpu.gpr[4] = static_cast<uint32_t>(title);
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
