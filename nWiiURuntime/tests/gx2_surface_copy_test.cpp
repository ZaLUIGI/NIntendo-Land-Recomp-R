#include "runtime/gx2_surface_copy.h"

#include "runtime/latte_surface.h"
#include "runtime/memory.h"
#include "test_support.h"

#include <array>
#include <variant>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kSurfaces = 0x10000000;
constexpr uint32_t kImages = 0x10010000;
constexpr uint32_t kImageStride = 0x40000;
constexpr uint32_t kSurfaceStride = 0x100;
constexpr uint32_t kFormatR8 = 1;
constexpr uint32_t kFormatBc1 = 0x31;

uint32_t surface_at(uint32_t index) {
    return kSurfaces + index * kSurfaceStride;
}

// Lays a surface out as the console would and puts its data in its own area.
void make_surface(GuestMemory& memory, uint32_t index,
                  const LatteSurfaceDescriptor& description) {
    const auto result = calculate_surface_size_and_alignment(description);
    const auto* layout = std::get_if<LatteSurfaceLayout>(&result);
    test::require(layout != nullptr, "the test surface has a layout");
    const uint32_t image = kImages + index * kImageStride;
    const std::array<uint32_t, 16> fields{
        description.dim,    description.width,  description.height,
        description.depth,  description.mip_levels, description.format,
        description.aa,     description.use,    layout->image_size,
        image,              layout->mipmap_size, image + kImageStride / 2,
        layout->tile_mode,  layout->swizzle,    layout->alignment,
        layout->pitch};
    for (uint32_t field = 0; field < fields.size(); ++field) {
        memory.write32(surface_at(index) + field * 4, fields[field], 0);
    }
    for (uint32_t level = 0; level < layout->mip_level_offsets.size();
         ++level) {
        memory.write32(surface_at(index) + 0x40 + level * 4,
                       layout->mip_level_offsets[level], 0);
    }
}

GuestMemory make_memory() {
    GuestMemory memory;
    memory.map(kSurfaces, 0x1000, {true, true, false});
    memory.map(kImages, 4 * kImageStride, {true, true, false});
    return memory;
}

// Copies out of a linear surface, through a tiled one, into a linear one.
void check_round_trip(const LatteSurfaceDescriptor& linear,
                      const LatteSurfaceDescriptor& tiled, uint32_t level,
                      const char* what) {
    GuestMemory memory = make_memory();
    make_surface(memory, 0, linear);
    make_surface(memory, 1, tiled);
    make_surface(memory, 2, linear);
    const uint32_t size = memory.read32(surface_at(0) + 0x20, 0);
    for (uint32_t offset = 0; offset < size; ++offset) {
        memory.write8(kImages + offset,
                      static_cast<uint8_t>(offset * 7 + (offset >> 8)), 0);
    }
    copy_guest_surface(memory, {surface_at(0)}, {surface_at(1), level}, 0);
    copy_guest_surface(memory, {surface_at(1), level}, {surface_at(2)}, 0);
    const uint32_t bytes = latte_surface_element_bits(linear.format) / 8;
    const uint32_t side =
        latte_surface_is_block_compressed(linear.format) ? 4 : 1;
    const uint32_t pitch = memory.read32(surface_at(0) + 0x3C, 0) * bytes;
    for (uint32_t row = 0; row < linear.height / side; ++row) {
        for (uint32_t at = 0; at < linear.width / side * bytes; ++at) {
            const uint32_t offset = row * pitch + at;
            test::require(
                memory.read8(kImages + offset, 0) ==
                    memory.read8(kImages + 2 * kImageStride + offset, 0),
                what);
        }
    }
}

LatteSurfaceDescriptor flat(uint32_t width, uint32_t height, uint32_t levels,
                            uint32_t format, uint32_t mode) {
    LatteSurfaceDescriptor description;
    description.dim = 1;
    description.width = width;
    description.height = height;
    description.depth = 1;
    description.mip_levels = levels;
    description.format = format;
    description.use = 1;
    description.tile_mode = mode;
    return description;
}
} // namespace

int main() {
    check_round_trip(flat(128, 32, 1, kFormatR8, 1),
                     flat(128, 32, 1, kFormatR8, 4), 0,
                     "single-byte pixels survive macro tiling");
    check_round_trip(flat(64, 64, 1, kFormatBc1, 1),
                     flat(64, 64, 1, kFormatBc1, 2), 0,
                     "compressed blocks survive micro tiling");
    check_round_trip(flat(32, 32, 1, kFormatR8, 1),
                     flat(64, 64, 3, kFormatR8, 2), 1,
                     "a mip level can be written and read back");
    GuestMemory memory = make_memory();
    make_surface(memory, 0, flat(32, 32, 1, kFormatR8, 1));
    make_surface(memory, 1, flat(32, 32, 1, 0x1A, 1));
    test::require_throws(
        [&] { copy_guest_surface(memory, {surface_at(0)}, {surface_at(1)}, 0); },
        "differ in size", "formats of different sizes are refused");
}
