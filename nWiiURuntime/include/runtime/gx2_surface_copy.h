#pragma once

#include <cstdint>

namespace nwii::runtime {
class GuestMemory;

// One level and slice of the GX2Surface at `address`.
struct SurfaceSlice {
    uint32_t address{};
    uint32_t level{};
    uint32_t slice{};
};

// Copies between two guest surfaces of the same format, whatever their tile
// modes. A size difference is bridged by picking the nearest element. Throws
// GuestFault for a surface that cannot be copied.
void copy_guest_surface(GuestMemory& memory, const SurfaceSlice& source,
                        const SurfaceSlice& destination, uint32_t pc);
} // namespace nwii::runtime
