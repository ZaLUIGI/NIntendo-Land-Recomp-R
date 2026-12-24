#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <variant>
#include <vector>

namespace nwii::runtime {

// GX2TileMode values.
inline constexpr uint32_t kTileDefault = 0;
inline constexpr uint32_t kTileLinearAligned = 1;
inline constexpr uint32_t kTile1DThin1 = 2;
inline constexpr uint32_t kTile1DThick = 3;
inline constexpr uint32_t kTile2DThin1 = 4;
inline constexpr uint32_t kTile2DThick = 7;
inline constexpr uint32_t kTileLinearSpecial = 16;

// GX2SurfaceDim and GX2SurfaceUse values.
inline constexpr uint32_t kDimTexture1D = 0;
inline constexpr uint32_t kDimTexture2D = 1;
inline constexpr uint32_t kDimTexture3D = 2;
inline constexpr uint32_t kDimTextureCube = 3;
inline constexpr uint32_t kDimTexture1DArray = 4;
inline constexpr uint32_t kDimTexture2DArray = 5;
inline constexpr uint32_t kCubeMinSlices = 6;
inline constexpr uint32_t kUseColorBuffer = 1u << 1;
inline constexpr uint32_t kUseDepthBuffer = 1u << 2;

// Field offsets of the GX2Surface structure in guest memory, every field a
// big-endian word.
inline constexpr uint32_t kSurfaceDimOffset = 0x00;
inline constexpr uint32_t kSurfaceWidthOffset = 0x04;
inline constexpr uint32_t kSurfaceHeightOffset = 0x08;
inline constexpr uint32_t kSurfaceDepthOffset = 0x0C;
inline constexpr uint32_t kSurfaceMipLevelsOffset = 0x10;
inline constexpr uint32_t kSurfaceFormatOffset = 0x14;
inline constexpr uint32_t kSurfaceAaOffset = 0x18;
inline constexpr uint32_t kSurfaceUseOffset = 0x1C;
inline constexpr uint32_t kSurfaceImageSizeOffset = 0x20;
inline constexpr uint32_t kSurfaceImageOffset = 0x24;
inline constexpr uint32_t kSurfaceMipSizeOffset = 0x28;
inline constexpr uint32_t kSurfaceMipPointerOffset = 0x2C;
inline constexpr uint32_t kSurfaceTileModeOffset = 0x30;
inline constexpr uint32_t kSurfaceSwizzleOffset = 0x34;
inline constexpr uint32_t kSurfaceAlignmentOffset = 0x38;
inline constexpr uint32_t kSurfacePitchOffset = 0x3C;
inline constexpr uint32_t kSurfaceMipOffsetsOffset = 0x40;
inline constexpr uint32_t kSurfaceSize = 0x74;

enum class LatteSurfaceErrorCode {
    unsupported_mode,
    unsupported_format,
    unsupported_buffering,
    overflow,
};
using LatteByteCountResult =
    std::variant<uint32_t, LatteSurfaceErrorCode>;

struct LatteSurfaceError {
    LatteSurfaceErrorCode code{};
    uint32_t mode{};
    uint32_t format{};
    uint32_t buffering{};

    bool operator==(const LatteSurfaceError&) const = default;
};

struct LatteScanBufferLayout {
    uint32_t width{};
    uint32_t height{};
    uint32_t bytes_per_element{};
    uint32_t buffer_count{};
    uint32_t size{};
    uint32_t alignment{};

    bool operator==(const LatteScanBufferLayout&) const = default;
};

using LatteScanBufferResult =
    std::variant<LatteScanBufferLayout, LatteSurfaceError>;

// GX2CalcSurfaceSizeAndAlignment / AddrLib surface sizing.
enum class LatteSurfaceComputeErrorCode {
    unsupported_dim,
    unsupported_format,
    unsupported_aa,
    unsupported_tile_mode,
    unsupported_mip_levels,
    overflow,
};

// Guest GX2Surface fields consumed by GX2CalcSurfaceSizeAndAlignment.
struct LatteSurfaceDescriptor {
    uint32_t dim{};
    uint32_t width{};
    uint32_t height{};
    uint32_t depth{};
    uint32_t mip_levels{};
    uint32_t format{};
    uint32_t aa{};
    uint32_t use{};
    uint32_t tile_mode{};
    uint32_t swizzle{};

    bool operator==(const LatteSurfaceDescriptor&) const = default;
};

// Fields GX2CalcSurfaceSizeAndAlignment writes back into the guest struct.
struct LatteSurfaceLayout {
    uint32_t tile_mode{};
    uint32_t swizzle{};
    uint32_t image_size{};
    uint32_t mipmap_size{};
    uint32_t alignment{};
    uint32_t pitch{};
    uint32_t mip_levels{};
    std::array<uint32_t, 13> mip_level_offsets{};

    bool operator==(const LatteSurfaceLayout&) const = default;
};

struct LatteSurfaceComputeError {
    LatteSurfaceComputeErrorCode code{};
    uint32_t dim{};
    uint32_t format{};
    uint32_t aa{};
    uint32_t tile_mode{};
    uint32_t mip_levels{};

    bool operator==(const LatteSurfaceComputeError&) const = default;
};

using LatteSurfaceComputeResult =
    std::variant<LatteSurfaceLayout, LatteSurfaceComputeError>;

LatteSurfaceComputeResult
calculate_surface_size_and_alignment(const LatteSurfaceDescriptor& surface);

// How one mip level of a surface is stored. Level 0 starts at the image
// pointer; every later level is `offset` bytes past the mip pointer.
struct LatteSurfaceLevel {
    uint32_t tile_mode{};
    uint32_t pitch{};   // elements per row, as laid out
    uint32_t height{};  // rows, as laid out
    uint32_t slices{};
    uint32_t size{};    // bytes
    uint32_t offset{};
};

struct LatteSurfaceLevels {
    LatteSurfaceLayout layout;
    std::vector<LatteSurfaceLevel> levels;
};

using LatteSurfaceLevelsResult =
    std::variant<LatteSurfaceLevels, LatteSurfaceComputeError>;

// The layout of a surface whose tile mode is already settled, as the guest
// structure holds it, with the placement of every mip level.
LatteSurfaceLevelsResult
calculate_surface_levels(const LatteSurfaceDescriptor& surface);

// Bits of one element (one pixel, or one 4x4 block of a compressed format),
// 0 for a format the layout code does not know.
uint32_t latte_surface_element_bits(uint32_t format);
bool latte_surface_is_block_compressed(uint32_t format);

// One mip level as the addressing sees it. `pitch` and `height` are the laid
// out sizes in elements.
struct LatteSurfaceAddressing {
    uint32_t tile_mode{};
    uint32_t bits_per_element{};
    uint32_t pitch{};
    uint32_t height{};
    bool depth_order{};  // depth surfaces order the pixels of a micro tile
    uint32_t pipe_swizzle{};
    uint32_t bank_swizzle{};
};

// Byte offset of an element within the level, or nothing for a tile mode that
// is not linear, 1D thin or 2D thin.
std::optional<uint32_t>
latte_surface_element_offset(const LatteSurfaceAddressing& surface, uint32_t x,
                             uint32_t y, uint32_t slice);

LatteByteCountResult
checked_surface_byte_count(uint32_t width, uint32_t height, uint32_t depth,
                           uint32_t bytes_per_element, uint32_t samples);

LatteScanBufferResult calculate_tv_scan_buffer(uint32_t mode, uint32_t format,
                                                uint32_t buffering);
LatteScanBufferResult calculate_drc_scan_buffer(uint32_t mode, uint32_t format,
                                                 uint32_t buffering);

} // namespace nwii::runtime
