#include "runtime/gx2_surface_copy.h"

#include "runtime/guest_surface.h"
#include "runtime/memory.h"

#include <string>
#include <vector>

namespace nwii::runtime {
namespace {
constexpr uint32_t kSurfaceSize = 0x74;

[[noreturn]] void refuse(const std::string& reason, uint32_t address,
                         uint32_t pc) {
    throw GuestFault("GX2CopySurface: " + reason, address, kSurfaceSize, pc,
                     MemoryAccess::read);
}

NlSurfaceSlice find_slice(const GuestMemory& memory,
                          const SurfaceSlice& target, NlSurface& surface,
                          uint32_t pc) {
    std::string error;
    if (!read_guest_surface(memory, target.address, surface, error)) {
        refuse(error, target.address, pc);
    }
    NlSurfaceSlice slice{};
    NlReason reason{};
    if (!nl_surface_slice(&surface, target.level, target.slice, &slice,
                          &reason)) {
        refuse(reason.text, target.address, pc);
    }
    return slice;
}
} // namespace

void copy_guest_surface(GuestMemory& memory, const SurfaceSlice& source,
                        const SurfaceSlice& destination, uint32_t pc) {
    NlSurface from_surface{};
    NlSurface to_surface{};
    const NlSurfaceSlice from = find_slice(memory, source, from_surface, pc);
    const NlSurfaceSlice to = find_slice(memory, destination, to_surface, pc);
    if (from.tiling.bits != to.tiling.bits) {
        refuse("formats " + std::to_string(from_surface.description.format) +
                   " and " + std::to_string(to_surface.description.format) +
                   " differ in size",
               source.address, pc);
    }

    std::vector<uint8_t> input(from.size);
    std::vector<uint8_t> output(to.size);
    memory.read_bytes(from.address, input, pc);
    memory.read_bytes(to.address, output, pc);
    NlReason reason{};
    if (!nl_surface_copy(&from, input.data(), &to, output.data(), &reason)) {
        refuse(reason.text, source.address, pc);
    }
    memory.write_bytes(to.address, output, pc);
}
} // namespace nwii::runtime
