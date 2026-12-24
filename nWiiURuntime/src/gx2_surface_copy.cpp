#include "runtime/gx2_surface_copy.h"

#include "runtime/gx2_texture_data.h"
#include "runtime/latte_surface.h"
#include "runtime/memory.h"

#include <algorithm>
#include <cstring>
#include <string>
#include <variant>
#include <vector>

namespace nwii::runtime {
namespace {
constexpr uint32_t kSurfaceSize = 0x74;
constexpr uint32_t kUseDepthBuffer = 4;
constexpr uint32_t kTileLinearAligned = 1;
constexpr uint32_t kTile1DThin1 = 2;
constexpr uint32_t kTile2DThin1 = 4;
constexpr uint32_t kTileLinearSpecial = 16;
constexpr uint32_t kSwizzleMask = 0x700;
constexpr uint32_t kBlockSide = 4;

[[noreturn]] void refuse(const std::string& reason, uint32_t address,
                         uint32_t pc) {
    throw GuestFault("GX2CopySurface: " + reason, address, kSurfaceSize, pc,
                     MemoryAccess::read);
}

// The bytes of one level, and how to find an element in them.
struct LevelView {
    uint32_t columns{};
    uint32_t rows{};
    uint32_t slice{};
    uint32_t address{};
    uint32_t size{};
    LatteSurfaceAddressing addressing;

    uint32_t offset(uint32_t column, uint32_t row,
                    uint32_t element_bytes) const {
        const auto found =
            latte_surface_element_offset(addressing, column, row, slice);
        return found && uint64_t{*found} + element_bytes <= size
                   ? *found
                   : UINT32_MAX;
    }
};

uint32_t level_count(uint32_t size, uint32_t level, bool compressed) {
    const uint32_t texels = std::max(size >> level, 1u);
    return compressed ? (texels + kBlockSide - 1) / kBlockSide : texels;
}

LevelView view_level(const GuestMemory& memory, const SurfaceSlice& target,
                     GuestSurface& surface, uint32_t pc) {
    std::string error;
    if (!read_guest_surface(memory, target.address, surface, error)) {
        refuse(error, target.address, pc);
    }
    const auto& description = surface.description;
    const uint32_t bits = latte_surface_element_bits(description.format);
    if (bits == 0 || description.aa != 0) {
        refuse("unsupported format " + std::to_string(description.format) +
                   " with sample mode " + std::to_string(description.aa),
               target.address, pc);
    }
    const bool compressed =
        latte_surface_is_block_compressed(description.format);
    LevelView view;
    view.columns = level_count(description.width, target.level, compressed);
    view.rows = level_count(description.height, target.level, compressed);
    view.slice = target.slice;
    view.address = surface.image_address;
    view.size = surface.image_size;
    uint32_t mode = description.tile_mode;
    uint32_t pitch = surface.pitch;
    uint32_t height = view.rows;
    uint32_t swizzle = description.swizzle;
    if (mode == kTile1DThin1 || mode == kTile2DThin1) {
        const uint32_t tile_rows = mode == kTile1DThin1 ? 8 : 16;
        height = (height + tile_rows - 1) & ~(tile_rows - 1);
    }
    if (target.level != 0) {
        const auto result = calculate_surface_levels(description);
        const auto* levels = std::get_if<LatteSurfaceLevels>(&result);
        if (levels == nullptr || target.level >= levels->levels.size()) {
            refuse("no mip level " + std::to_string(target.level),
                   target.address, pc);
        }
        const auto& level = levels->levels[target.level];
        const bool macro_tiled = levels->levels[1].tile_mode == kTile2DThin1;
        swizzle = macro_tiled ? surface.mip_address & kSwizzleMask : 0;
        view.address = surface.mip_address - swizzle + level.offset;
        view.size = level.size;
        mode = level.tile_mode;
        pitch = level.pitch;
        height = level.height;
    }
    view.addressing = {mode == kTileLinearSpecial ? kTileLinearAligned : mode,
                       bits,
                       pitch,
                       height,
                       (description.use & kUseDepthBuffer) != 0,
                       (swizzle >> 8) & 1u,
                       (swizzle >> 9) & 3u};
    if (pitch < view.columns) {
        refuse("pitch " + std::to_string(pitch) + " is below the width",
               target.address, pc);
    }
    return view;
}
} // namespace

void copy_guest_surface(GuestMemory& memory, const SurfaceSlice& source,
                        const SurfaceSlice& destination, uint32_t pc) {
    GuestSurface from_surface;
    GuestSurface to_surface;
    const LevelView from = view_level(memory, source, from_surface, pc);
    const LevelView to = view_level(memory, destination, to_surface, pc);
    if (from.addressing.bits_per_element != to.addressing.bits_per_element) {
        refuse("formats " + std::to_string(from_surface.description.format) +
                   " and " + std::to_string(to_surface.description.format) +
                   " differ in size",
               source.address, pc);
    }

    std::vector<uint8_t> input(from.size);
    std::vector<uint8_t> output(to.size);
    memory.read_bytes(from.address, input, pc);
    memory.read_bytes(to.address, output, pc);
    const uint32_t bytes = from.addressing.bits_per_element / 8;
    for (uint32_t row = 0; row < to.rows; ++row) {
        const auto from_row = static_cast<uint32_t>(
            uint64_t{from.rows} * row / to.rows);
        for (uint32_t column = 0; column < to.columns; ++column) {
            const auto from_column = static_cast<uint32_t>(
                uint64_t{from.columns} * column / to.columns);
            const uint32_t read = from.offset(from_column, from_row, bytes);
            const uint32_t write = to.offset(column, row, bytes);
            if (read == UINT32_MAX || write == UINT32_MAX) {
                refuse("tile modes " +
                           std::to_string(from.addressing.tile_mode) +
                           " and " + std::to_string(to.addressing.tile_mode) +
                           " do not fit their image data",
                       source.address, pc);
            }
            std::memcpy(output.data() + write, input.data() + read, bytes);
        }
    }
    memory.write_bytes(to.address, output, pc);
}
} // namespace nwii::runtime
