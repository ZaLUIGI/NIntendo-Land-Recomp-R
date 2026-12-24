#pragma once

#include "nl_surface.h"

#include <cstdint>
#include <string>

namespace nwii::runtime {
class GuestMemory;

// Reads the GX2Surface at `address`. The structure is untrusted: an unreadable
// range or an implausible size fails with the reason in `error`.
bool read_guest_surface(const GuestMemory& memory, uint32_t address,
                        NlSurface& surface, std::string& error);
}  // namespace nwii::runtime
