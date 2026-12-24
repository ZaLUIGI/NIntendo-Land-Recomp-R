#pragma once

// Texture data from GX2 surfaces: the tiled bytes of a surface in guest memory
// turned into tightly packed rows in a format a PC graphics API can take.

#include "runtime/latte_surface.h"
#include "runtime/memory.h"

#include <cstdint>
#include <span>
#include <string>
#include <vector>

namespace nwii::runtime {

// GX2 surface format value: the hardware format in the low six bits, then the
// number format flags.
inline constexpr uint32_t kSurfaceFormatMask = 0x3F;
inline constexpr uint32_t kSurfaceFormatFlagsMask = 0xF00;
inline constexpr uint32_t kSurfaceFormatInteger = 0x100;
inline constexpr uint32_t kSurfaceFormatSigned = 0x200;
inline constexpr uint32_t kSurfaceFormatSrgb = 0x400;
inline constexpr uint32_t kSurfaceFormatFloat = 0x800;

// Texel layouts of the result. Unless noted a texel is its channels in order,
// each little-endian; a compressed format stays in its 4x4 blocks.
enum class HostTextureFormat : uint8_t {
    R8Unorm, R8Snorm, R8Uint, R8Sint,
    Rg8Unorm, Rg8Snorm, Rg8Uint, Rg8Sint,
    Rgba8Unorm, Rgba8Srgb, Rgba8Snorm, Rgba8Uint, Rgba8Sint,
    R16Unorm, R16Snorm, R16Uint, R16Sint, R16Float,
    Rg16Unorm, Rg16Snorm, Rg16Uint, Rg16Sint, Rg16Float,
    Rgba16Unorm, Rgba16Snorm, Rgba16Uint, Rgba16Sint, Rgba16Float,
    R32Uint, R32Sint, R32Float,
    Rg32Uint, Rg32Sint, Rg32Float,
    Rgba32Uint, Rgba32Sint, Rgba32Float,
    Rg11B10Float,   // red in the low 11 bits, then green, then blue in 10
    Rgb10A2Unorm,   // red in the low 10 bits, alpha in the top 2
    Rgb10A2Uint,    // the same bit layout
    Bc1Unorm, Bc1Srgb, Bc2Unorm, Bc2Srgb, Bc3Unorm, Bc3Srgb,
    Bc4Unorm, Bc4Snorm, Bc5Unorm, Bc5Snorm,
    Depth16Unorm,
    Depth32Float,
    Depth24Stencil8,         // depth in the low 24 bits, stencil in the top 8
    Depth32FloatStencil8,    // a float, then a word with the stencil in its low byte
};

enum class HostTextureKind : uint8_t {
    Texture1D,
    Texture1DArray,
    Texture2D,
    Texture2DArray,
    Texture3D,
    Cube,
};

// Bytes of one texel, or of one 4x4 block for a compressed format.
uint32_t host_texel_bytes(HostTextureFormat format);
bool host_format_is_compressed(HostTextureFormat format);

// One mip level: `depth` slices (layers, faces or depth slices), each of
// `rows` rows of `row_bytes` bytes. A compressed format counts block rows.
struct HostTextureLevel {
    uint32_t width{};
    uint32_t height{};
    uint32_t depth{};
    uint32_t row_bytes{};
    uint32_t rows{};
    std::vector<uint8_t> data;
};

struct HostTexture {
    HostTextureKind kind{};
    HostTextureFormat format{};
    uint32_t width{};
    uint32_t height{};
    uint32_t layers{};  // array layers, 6 for each cube, otherwise 1
    std::vector<HostTextureLevel> levels;
};

// A GX2 surface as the guest structure describes it.
struct GuestSurface {
    LatteSurfaceDescriptor description;
    uint32_t pitch{};
    uint32_t image_size{};
    uint32_t image_address{};
    uint32_t mip_size{};
    uint32_t mip_address{};
};

// The largest image or mip data a surface structure may declare.
inline constexpr uint32_t kMaxSurfaceDataBytes = 256u * 1024u * 1024u;
// The largest width, height or depth a surface may declare.
inline constexpr uint32_t kMaxSurfaceDimension = 16384;

// Reads the structure at `address`. The structure is untrusted: any unreadable
// range or implausible size fails with the reason in `error`.
bool read_guest_surface(const GuestMemory& memory, uint32_t address,
                        GuestSurface& surface, std::string& error);

// Un-tiles every level into `texture`. `image` and `mips` hold the bytes at
// the surface's image and mip pointers. On failure `error` names what is not
// supported or what does not fit.
bool decode_surface(const GuestSurface& surface,
                    std::span<const uint8_t> image,
                    std::span<const uint8_t> mips, HostTexture& texture,
                    std::string& error);

// read_guest_surface, then the data behind its pointers, then decode_surface.
bool read_guest_texture(const GuestMemory& memory, uint32_t address,
                        HostTexture& texture, std::string& error);

}  // namespace nwii::runtime
