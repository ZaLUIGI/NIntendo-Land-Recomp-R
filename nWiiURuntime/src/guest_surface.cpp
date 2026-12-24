#include "runtime/guest_surface.h"

#include "runtime/memory.h"

#include <array>

namespace nwii::runtime {
bool read_guest_surface(const GuestMemory& memory, uint32_t address,
                        NlSurface& surface, std::string& error) {
    std::array<uint8_t, 0x74> bytes{};
    try {
        memory.read_bytes(address, bytes, 0);
    } catch (const GuestFault&) {
        error = "surface structure is not readable";
        return false;
    }
    NlReason reason{};
    if (!nl_surface_read(bytes.data(), &surface, &reason)) {
        error = reason.text;
        return false;
    }
    return true;
}
}  // namespace nwii::runtime
