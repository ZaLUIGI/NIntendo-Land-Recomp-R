#include "nl_hooks.h"

#include "nl_core.h"

#include <algorithm>
#include <exception>
#include <iterator>

namespace nwii::runtime {
namespace {
struct GuestAccess {
    GuestMemory& memory;
    uint32_t pc;
};

// The core is not C++, so a guest fault must not unwind through it.
bool read_guest(void* context, uint32_t address, uint8_t* bytes,
                uint32_t count) {
    const auto& access = *static_cast<GuestAccess*>(context);
    try {
        access.memory.read_bytes(address, {bytes, count}, access.pc);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

bool write_guest(void* context, uint32_t address, const uint8_t* bytes,
                 uint32_t count) {
    const auto& access = *static_cast<GuestAccess*>(context);
    try {
        access.memory.write_bytes(address, {bytes, count}, access.pc);
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

template <void (*entry)(NlGuest*)>
void call_core(CPUContext& cpu, GuestMemory& memory) {
    GuestAccess access{memory, cpu.pc};
    NlGuest guest{};
    std::copy(cpu.gpr.begin(), cpu.gpr.end(), guest.gpr);
    guest.memory = &access;
    guest.read = &read_guest;
    guest.write = &write_guest;
    entry(&guest);
    std::copy(std::begin(guest.gpr), std::end(guest.gpr), cpu.gpr.begin());
}
} // namespace

void core_frame_tick(CPUContext& cpu, GuestMemory& memory) {
    call_core<&nl_frame_tick>(cpu, memory);
}

void core_gamepad_read(CPUContext& cpu, GuestMemory& memory) {
    call_core<&nl_vpad_hook>(cpu, memory);
}

void core_remote_read(CPUContext& cpu, GuestMemory& memory) {
    call_core<&nl_padscore_hook>(cpu, memory);
}

bool core_account_mii(std::span<uint8_t, 96> mii) {
    return nl_account_mii(mii.data());
}
} // namespace nwii::runtime
