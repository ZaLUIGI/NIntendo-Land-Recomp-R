#include "runtime/native_hooks.h"

#include "runtime/memory.h"
#include "runtime/rust_library.h"
#ifdef NWIIU_NL_CORE
#include "nl_core.h"
#endif

#include <algorithm>
#include <array>

namespace nwii::runtime {
namespace {
#ifdef NWIIU_NL_CORE
// The core's hooks work on the processor and the memory as they are.
template <void (*hook)(void*, NlMemory*)>
void core_hook(CPUContext& cpu, GuestMemory& memory) {
    hook(&cpu, reinterpret_cast<NlMemory*>(&memory));
}
#endif

// Sorted by name for native_hook_names().
constexpr auto kNames = std::to_array<std::string_view>({"Yaz0Decode",
#ifdef NWIIU_NL_CORE
    "nl_frame_tick", "nl_padscore_hook", "nl_vpad_hook",
#endif
});
constexpr std::array<NativeThunk, kNames.size()> kThunks{&yaz0_decode,
#ifdef NWIIU_NL_CORE
    &core_hook<&nl_native_frame_tick>, &core_hook<&nl_native_remote_read>,
    &core_hook<&nl_native_gamepad_read>,
#endif
};
} // namespace

NativeThunk find_native_hook(std::string_view name) {
    const auto found = std::find(kNames.begin(), kNames.end(), name);
    return found == kNames.end() ? nullptr : kThunks[found - kNames.begin()];
}

std::span<const std::string_view> native_hook_names() { return kNames; }

const std::map<uint32_t, std::string>& default_hle_hooks() {
    // The [hle_hooks] table of configs/wwhd-eu-v0.toml; keep the two alike.
    static const std::map<uint32_t, std::string> hooks{
        {0x0275F480u, "Yaz0Decode"}};
    return hooks;
}
} // namespace nwii::runtime
