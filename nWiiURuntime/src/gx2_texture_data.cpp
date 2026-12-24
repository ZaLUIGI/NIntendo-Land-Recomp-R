#include "runtime/gx2_texture_data.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>

namespace nwii::runtime {
namespace {
using F = HostTextureFormat;

// Hardware format ids of the surface format value.
constexpr uint32_t kHwFormat8 = 0x01;
constexpr uint32_t kHwFormat4x4 = 0x02;
constexpr uint32_t kHwFormat16 = 0x05;
constexpr uint32_t kHwFormat16Float = 0x06;
constexpr uint32_t kHwFormat8x2 = 0x07;
constexpr uint32_t kHwFormat5_6_5 = 0x08;
constexpr uint32_t kHwFormat1_5_5_5 = 0x0A;
constexpr uint32_t kHwFormat4_4_4_4 = 0x0B;
constexpr uint32_t kHwFormat5_5_5_1 = 0x0C;
constexpr uint32_t kHwFormat32 = 0x0D;
constexpr uint32_t kHwFormat32Float = 0x0E;
constexpr uint32_t kHwFormat16x2 = 0x0F;
constexpr uint32_t kHwFormat16x2Float = 0x10;
constexpr uint32_t kHwFormat8_24 = 0x11;
constexpr uint32_t kHwFormat11_11_10Float = 0x16;
constexpr uint32_t kHwFormat2_10_10_10 = 0x19;
constexpr uint32_t kHwFormat8x4 = 0x1A;
constexpr uint32_t kHwFormat10_10_10_2 = 0x1B;
constexpr uint32_t kHwFormatX24_8_32Float = 0x1C;
constexpr uint32_t kHwFormat32x2 = 0x1D;
constexpr uint32_t kHwFormat32x2Float = 0x1E;
constexpr uint32_t kHwFormat16x4 = 0x1F;
constexpr uint32_t kHwFormat16x4Float = 0x20;
constexpr uint32_t kHwFormat32x4 = 0x22;
constexpr uint32_t kHwFormat32x4Float = 0x23;
constexpr uint32_t kHwFormatBc1 = 0x31;
constexpr uint32_t kHwFormatBc2 = 0x32;
constexpr uint32_t kHwFormatBc3 = 0x33;
constexpr uint32_t kHwFormatBc4 = 0x34;
constexpr uint32_t kHwFormatBc5 = 0x35;

constexpr uint32_t kBlockSide = 4;
constexpr uint32_t kMipSwizzleMask = 0x700;
constexpr uint32_t kSwizzleEndLevelShift = 16;
constexpr uint32_t kPipeSwizzleShift = 8;
constexpr uint32_t kBankSwizzleShift = 9;
constexpr uint64_t kMaxHostTextureBytes = 512ull * 1024 * 1024;

// How the texels of a surface become host texels.
enum class Conversion : uint8_t {
    Copy,
    Rgb565ToRgba8,
    Rgba1555ToRgba8,
    Rgba5551ToRgba8,
    Rgba4444ToRgba8,
    Abgr2_10_10_10ToRgb10A2,
    Rgb10A2SnormToRgba16Snorm,
};

struct FormatRule {
    uint32_t hw_format;
    uint32_t flags;
    HostTextureFormat host;
    Conversion conversion;
};

constexpr uint32_t kInt = kSurfaceFormatInteger;
constexpr uint32_t kSigned = kSurfaceFormatSigned;
constexpr uint32_t kSrgb = kSurfaceFormatSrgb;
constexpr uint32_t kFloat = kSurfaceFormatFloat;
constexpr auto kCopy = Conversion::Copy;

constexpr FormatRule kRules[] = {
    {kHwFormat8, 0, F::R8Unorm, kCopy},
    {kHwFormat8, kSigned, F::R8Snorm, kCopy},
    {kHwFormat8, kInt, F::R8Uint, kCopy},
    {kHwFormat8, kInt | kSigned, F::R8Sint, kCopy},
    {kHwFormat8x2, 0, F::Rg8Unorm, kCopy},
    {kHwFormat8x2, kSigned, F::Rg8Snorm, kCopy},
    {kHwFormat8x2, kInt, F::Rg8Uint, kCopy},
    {kHwFormat8x2, kInt | kSigned, F::Rg8Sint, kCopy},
    {kHwFormat8x4, 0, F::Rgba8Unorm, kCopy},
    {kHwFormat8x4, kSrgb, F::Rgba8Srgb, kCopy},
    {kHwFormat8x4, kSigned, F::Rgba8Snorm, kCopy},
    {kHwFormat8x4, kInt, F::Rgba8Uint, kCopy},
    {kHwFormat8x4, kInt | kSigned, F::Rgba8Sint, kCopy},
    {kHwFormat16, 0, F::R16Unorm, kCopy},
    {kHwFormat16, kSigned, F::R16Snorm, kCopy},
    {kHwFormat16, kInt, F::R16Uint, kCopy},
    {kHwFormat16, kInt | kSigned, F::R16Sint, kCopy},
    {kHwFormat16Float, kFloat, F::R16Float, kCopy},
    {kHwFormat16x2, 0, F::Rg16Unorm, kCopy},
    {kHwFormat16x2, kSigned, F::Rg16Snorm, kCopy},
    {kHwFormat16x2, kInt, F::Rg16Uint, kCopy},
    {kHwFormat16x2, kInt | kSigned, F::Rg16Sint, kCopy},
    {kHwFormat16x2Float, kFloat, F::Rg16Float, kCopy},
    {kHwFormat16x4, 0, F::Rgba16Unorm, kCopy},
    {kHwFormat16x4, kSigned, F::Rgba16Snorm, kCopy},
    {kHwFormat16x4, kInt, F::Rgba16Uint, kCopy},
    {kHwFormat16x4, kInt | kSigned, F::Rgba16Sint, kCopy},
    {kHwFormat16x4Float, kFloat, F::Rgba16Float, kCopy},
    {kHwFormat16x4Float, kFloat | kSrgb, F::Rgba16Float, kCopy},
    {kHwFormat32, kInt, F::R32Uint, kCopy},
    {kHwFormat32, kInt | kSigned, F::R32Sint, kCopy},
    {kHwFormat32Float, kFloat, F::R32Float, kCopy},
    {kHwFormat32x2, kInt, F::Rg32Uint, kCopy},
    {kHwFormat32x2, kInt | kSigned, F::Rg32Sint, kCopy},
    {kHwFormat32x2Float, kFloat, F::Rg32Float, kCopy},
    {kHwFormat32x4, kInt, F::Rgba32Uint, kCopy},
    {kHwFormat32x4, kInt | kSigned, F::Rgba32Sint, kCopy},
    {kHwFormat32x4Float, kFloat, F::Rgba32Float, kCopy},
    {kHwFormat11_11_10Float, kFloat, F::Rg11B10Float, kCopy},
    {kHwFormat2_10_10_10, 0, F::Rgb10A2Unorm, kCopy},
    {kHwFormat2_10_10_10, kInt, F::Rgb10A2Uint, kCopy},
    {kHwFormat2_10_10_10, kSigned, F::Rgba16Snorm,
     Conversion::Rgb10A2SnormToRgba16Snorm},
    {kHwFormat10_10_10_2, 0, F::Rgb10A2Unorm,
     Conversion::Abgr2_10_10_10ToRgb10A2},
    {kHwFormat5_6_5, 0, F::Rgba8Unorm, Conversion::Rgb565ToRgba8},
    {kHwFormat1_5_5_5, 0, F::Rgba8Unorm, Conversion::Rgba1555ToRgba8},
    {kHwFormat5_5_5_1, 0, F::Rgba8Unorm, Conversion::Rgba5551ToRgba8},
    {kHwFormat4_4_4_4, 0, F::Rgba8Unorm, Conversion::Rgba4444ToRgba8},
    {kHwFormatBc1, 0, F::Bc1Unorm, kCopy},
    {kHwFormatBc1, kSrgb, F::Bc1Srgb, kCopy},
    {kHwFormatBc2, 0, F::Bc2Unorm, kCopy},
    {kHwFormatBc2, kSrgb, F::Bc2Srgb, kCopy},
    {kHwFormatBc3, 0, F::Bc3Unorm, kCopy},
    {kHwFormatBc3, kSrgb, F::Bc3Srgb, kCopy},
    {kHwFormatBc4, 0, F::Bc4Unorm, kCopy},
    {kHwFormatBc4, kSigned, F::Bc4Snorm, kCopy},
    {kHwFormatBc5, 0, F::Bc5Unorm, kCopy},
    {kHwFormatBc5, kSigned, F::Bc5Snorm, kCopy},
};

// Formats that are depth when the surface is used as a depth buffer.
constexpr FormatRule kDepthRules[] = {
    {kHwFormat16, 0, F::Depth16Unorm, kCopy},
    {kHwFormat32Float, kFloat, F::Depth32Float, kCopy},
    {kHwFormat8_24, 0, F::Depth24Stencil8, kCopy},
    {kHwFormatX24_8_32Float, kFloat, F::Depth32FloatStencil8, kCopy},
};

const char* hardware_format_name(uint32_t hw_format) {
    switch (hw_format) {
    case kHwFormat4x4: return "R4_G4";
    case 0x03: return "3_3_2";
    case 0x09: return "6_5_5";
    case kHwFormat8_24: return "8_24 (R24_X8, X24_G8 or D24_S8)";
    case 0x12: return "8_24 float";
    case 0x13: return "24_8";
    case 0x14: return "24_8 float";
    case 0x15: return "10_11_11";
    case 0x17: return "11_11_10";
    case kHwFormatX24_8_32Float: return "X24_8_32 (R32_X8 or D32_S8)";
    case 0x2F: case 0x30: return "32_32_32";
    default: return "unknown";
    }
}

std::string unsupported_format_reason(uint32_t format) {
    char text[96];
    std::snprintf(text, sizeof text, "unsupported surface format 0x%X (%s)",
                  format, hardware_format_name(format & kSurfaceFormatMask));
    return text;
}

template <size_t N>
const FormatRule* find_rule(const FormatRule (&rules)[N], uint32_t format) {
    for (const FormatRule& rule : rules) {
        if (rule.hw_format == (format & kSurfaceFormatMask) &&
            rule.flags == (format & kSurfaceFormatFlagsMask)) {
            return &rule;
        }
    }
    return nullptr;
}

const FormatRule* choose_rule(uint32_t format, bool depth_use) {
    if (depth_use) {
        if (const FormatRule* rule = find_rule(kDepthRules, format)) {
            return rule;
        }
    }
    return find_rule(kRules, format);
}

const char* tile_mode_name(uint32_t mode) {
    switch (mode) {
    case kTileDefault: return "default";
    case kTile1DThick: return "1D thick";
    case 5: return "2D thin 2";
    case 6: return "2D thin 4";
    case kTile2DThick: return "2D thick";
    case 8: return "2D thick, 2B";
    case 9: return "2B thin 1";
    case 10: return "2B thin 2";
    case 11: return "2B thin 4";
    case 12: return "2B thick";
    case 13: return "3D thin";
    case 14: return "3D thick";
    case 15: return "3B thin";
    default: return "unknown";
    }
}

std::string unsupported_tile_mode_reason(uint32_t mode) {
    return "unsupported tile mode " + std::to_string(mode) + " (" +
           tile_mode_name(mode) + ")";
}

bool dimension_kind(uint32_t dim, HostTextureKind& kind) {
    switch (dim) {
    case kDimTexture1D: kind = HostTextureKind::Texture1D; return true;
    case kDimTexture2D: kind = HostTextureKind::Texture2D; return true;
    case kDimTexture3D: kind = HostTextureKind::Texture3D; return true;
    case kDimTextureCube: kind = HostTextureKind::Cube; return true;
    case kDimTexture1DArray: kind = HostTextureKind::Texture1DArray; return true;
    case kDimTexture2DArray: kind = HostTextureKind::Texture2DArray; return true;
    default: return false;
    }
}

uint32_t levels_of(const GuestSurface& surface) {
    return std::max<uint32_t>(surface.description.mip_levels, 1);
}

bool surface_levels(const GuestSurface& surface, LatteSurfaceLevels& levels,
                    std::string& error) {
    const auto result = calculate_surface_levels(surface.description);
    if (const auto* failure = std::get_if<LatteSurfaceComputeError>(&result)) {
        switch (failure->code) {
        case LatteSurfaceComputeErrorCode::unsupported_tile_mode:
            error = unsupported_tile_mode_reason(failure->tile_mode);
            break;
        case LatteSurfaceComputeErrorCode::unsupported_format:
            error = unsupported_format_reason(failure->format);
            break;
        case LatteSurfaceComputeErrorCode::unsupported_dim:
            error = "unsupported surface dimension " +
                    std::to_string(failure->dim);
            break;
        case LatteSurfaceComputeErrorCode::unsupported_aa:
            error = "unsupported anti-aliased surface";
            break;
        default:
            error = "surface layout is out of range";
            break;
        }
        return false;
    }
    levels = std::get<LatteSurfaceLevels>(result);
    return true;
}

uint16_t expand_to_8(uint32_t value, uint32_t bits) {
    return static_cast<uint16_t>((value << (8 - bits)) | (value >> (2 * bits - 8)));
}

uint32_t le(const uint8_t* bytes, uint32_t count) {
    uint32_t value = 0;
    for (uint32_t i = 0; i < count; ++i) {
        value |= static_cast<uint32_t>(bytes[i]) << (8 * i);
    }
    return value;
}

void put_le(uint8_t* bytes, uint32_t value, uint32_t count) {
    for (uint32_t i = 0; i < count; ++i) {
        bytes[i] = static_cast<uint8_t>(value >> (8 * i));
    }
}

void put_rgba8(uint8_t* out, uint32_t r, uint32_t g, uint32_t b, uint32_t a) {
    out[0] = static_cast<uint8_t>(r);
    out[1] = static_cast<uint8_t>(g);
    out[2] = static_cast<uint8_t>(b);
    out[3] = static_cast<uint8_t>(a);
}

int32_t sign_extend(uint32_t value, uint32_t bits) {
    const uint32_t sign = 1u << (bits - 1);
    return static_cast<int32_t>((value ^ sign) - sign);
}

int16_t snorm16(int32_t value, int32_t top) {
    const double scaled =
        std::max(static_cast<double>(value) / top, -1.0) * 32767.0;
    return static_cast<int16_t>(std::lround(scaled));
}

// Converts one surface texel; `in` has the surface's element size.
void convert_texel(Conversion conversion, const uint8_t* in, uint8_t* out) {
    switch (conversion) {
    case Conversion::Rgb565ToRgba8: {
        const uint32_t v = le(in, 2);
        put_rgba8(out, expand_to_8(v & 31, 5), expand_to_8((v >> 5) & 63, 6),
                  expand_to_8(v >> 11, 5), 255);
        break;
    }
    case Conversion::Rgba1555ToRgba8: {
        const uint32_t v = le(in, 2);
        put_rgba8(out, expand_to_8(v & 31, 5), expand_to_8((v >> 5) & 31, 5),
                  expand_to_8((v >> 10) & 31, 5), (v >> 15) != 0 ? 255 : 0);
        break;
    }
    case Conversion::Rgba5551ToRgba8: {
        const uint32_t v = le(in, 2);
        put_rgba8(out, expand_to_8(v >> 11, 5), expand_to_8((v >> 6) & 31, 5),
                  expand_to_8((v >> 1) & 31, 5), (v & 1) != 0 ? 255 : 0);
        break;
    }
    case Conversion::Rgba4444ToRgba8: {
        const uint32_t v = le(in, 2);
        put_rgba8(out, (v & 15) * 17, ((v >> 4) & 15) * 17,
                  ((v >> 8) & 15) * 17, (v >> 12) * 17);
        break;
    }
    case Conversion::Abgr2_10_10_10ToRgb10A2: {
        const uint32_t v = le(in, 4);
        put_le(out,
               ((v >> 2) & 0x3FF) | (((v >> 12) & 0x3FF) << 10) |
                   ((v >> 22) << 20) | ((v & 3) << 30),
               4);
        break;
    }
    case Conversion::Rgb10A2SnormToRgba16Snorm: {
        const uint32_t v = le(in, 4);
        for (uint32_t i = 0; i < 3; ++i) {
            put_le(out + i * 2,
                   static_cast<uint16_t>(snorm16(
                       sign_extend((v >> (10 * i)) & 0x3FF, 10), 511)),
                   2);
        }
        put_le(out + 6,
               static_cast<uint16_t>(snorm16(sign_extend(v >> 30, 2), 1)), 2);
        break;
    }
    case Conversion::Copy:
        break;
    }
}

struct LevelSource {
    std::span<const uint8_t> bytes;
    LatteSurfaceAddressing addressing;
};

bool decode_level(const LevelSource& source, const FormatRule& rule,
                  uint32_t element_bytes, HostTextureLevel& out,
                  std::string& error) {
    const uint32_t host_bytes = host_texel_bytes(rule.host);
    const uint32_t columns = out.row_bytes / host_bytes;
    for (uint32_t slice = 0; slice < out.depth; ++slice) {
        for (uint32_t row = 0; row < out.rows; ++row) {
            for (uint32_t column = 0; column < columns; ++column) {
                const auto offset = latte_surface_element_offset(
                    source.addressing, column, row, slice);
                if (!offset ||
                    static_cast<uint64_t>(*offset) + element_bytes >
                        source.bytes.size()) {
                    error = "surface data is smaller than its layout";
                    return false;
                }
                uint8_t* texel =
                    out.data.data() +
                    (static_cast<size_t>(slice) * out.rows + row) *
                        out.row_bytes +
                    static_cast<size_t>(column) * host_bytes;
                const uint8_t* element = source.bytes.data() + *offset;
                if (rule.conversion == Conversion::Copy) {
                    std::memcpy(texel, element, element_bytes);
                } else {
                    convert_texel(rule.conversion, element, texel);
                }
            }
        }
    }
    return true;
}

uint32_t level_extent(uint32_t size, uint32_t level) {
    return std::max<uint32_t>(size >> level, 1);
}

bool is_one_dimensional(uint32_t dim) {
    return dim == kDimTexture1D || dim == kDimTexture1DArray;
}

// GX2 adds the swizzle to the mip pointer if it reaches past the first level.
uint32_t mip_swizzle(const GuestSurface& surface) {
    const uint32_t field = surface.description.swizzle;
    const uint32_t end_level = (field >> kSwizzleEndLevelShift) & 0xFF;
    return (surface.mip_address ^ (end_level > 1 ? field : 0)) &
           kMipSwizzleMask;
}
}  // namespace

uint32_t host_texel_bytes(HostTextureFormat format) {
    switch (format) {
    case F::R8Unorm: case F::R8Snorm: case F::R8Uint: case F::R8Sint:
        return 1;
    case F::Rg8Unorm: case F::Rg8Snorm: case F::Rg8Uint: case F::Rg8Sint:
    case F::R16Unorm: case F::R16Snorm: case F::R16Uint: case F::R16Sint:
    case F::R16Float: case F::Depth16Unorm:
        return 2;
    case F::Rgba8Unorm: case F::Rgba8Srgb: case F::Rgba8Snorm:
    case F::Rgba8Uint: case F::Rgba8Sint: case F::Rg16Unorm:
    case F::Rg16Snorm: case F::Rg16Uint: case F::Rg16Sint: case F::Rg16Float:
    case F::R32Uint: case F::R32Sint: case F::R32Float: case F::Rg11B10Float:
    case F::Rgb10A2Unorm: case F::Rgb10A2Uint: case F::Depth32Float:
    case F::Depth24Stencil8:
        return 4;
    case F::Rgba16Unorm: case F::Rgba16Snorm: case F::Rgba16Uint:
    case F::Rgba16Sint: case F::Rgba16Float: case F::Rg32Uint:
    case F::Rg32Sint: case F::Rg32Float: case F::Bc1Unorm: case F::Bc1Srgb:
    case F::Bc4Unorm: case F::Bc4Snorm: case F::Depth32FloatStencil8:
        return 8;
    case F::Rgba32Uint: case F::Rgba32Sint: case F::Rgba32Float:
    case F::Bc2Unorm: case F::Bc2Srgb: case F::Bc3Unorm: case F::Bc3Srgb:
    case F::Bc5Unorm: case F::Bc5Snorm:
        return 16;
    }
    return 0;
}

bool host_format_is_compressed(HostTextureFormat format) {
    return format >= F::Bc1Unorm && format <= F::Bc5Snorm;
}

bool read_guest_surface(const GuestMemory& memory, uint32_t address,
                        GuestSurface& surface, std::string& error) {
    std::array<uint8_t, kSurfaceSize> bytes{};
    try {
        memory.read_bytes(address, bytes, 0);
    } catch (const GuestFault&) {
        error = "surface structure is not readable";
        return false;
    }
    const auto field = [&](uint32_t offset) {
        return static_cast<uint32_t>(bytes[offset]) << 24 |
               static_cast<uint32_t>(bytes[offset + 1]) << 16 |
               static_cast<uint32_t>(bytes[offset + 2]) << 8 |
               static_cast<uint32_t>(bytes[offset + 3]);
    };
    GuestSurface result;
    result.description = {field(kSurfaceDimOffset),
                          field(kSurfaceWidthOffset),
                          field(kSurfaceHeightOffset),
                          field(kSurfaceDepthOffset),
                          field(kSurfaceMipLevelsOffset),
                          field(kSurfaceFormatOffset),
                          field(kSurfaceAaOffset),
                          field(kSurfaceUseOffset),
                          field(kSurfaceTileModeOffset),
                          field(kSurfaceSwizzleOffset)};
    result.pitch = field(kSurfacePitchOffset);
    result.image_size = field(kSurfaceImageSizeOffset);
    result.image_address = field(kSurfaceImageOffset);
    result.mip_size = field(kSurfaceMipSizeOffset);
    result.mip_address = field(kSurfaceMipPointerOffset);
    const auto& d = result.description;
    if (d.width == 0 || d.width > kMaxSurfaceDimension || d.height > kMaxSurfaceDimension ||
        d.depth > kMaxSurfaceDimension || d.mip_levels > 16 ||
        result.image_size > kMaxSurfaceDataBytes ||
        result.mip_size > kMaxSurfaceDataBytes) {
        error = "surface size is out of range";
        return false;
    }
    surface = result;
    return true;
}

bool decode_surface(const GuestSurface& surface,
                    std::span<const uint8_t> image,
                    std::span<const uint8_t> mips, HostTexture& texture,
                    std::string& error) {
    const auto& d = surface.description;
    HostTexture result;
    if (!dimension_kind(d.dim, result.kind)) {
        error = "unsupported surface dimension " + std::to_string(d.dim);
        return false;
    }
    const bool depth_use = (d.use & kUseDepthBuffer) != 0;
    const FormatRule* rule = choose_rule(d.format, depth_use);
    if (rule == nullptr) {
        error = unsupported_format_reason(d.format);
        return false;
    }
    if (result.kind == HostTextureKind::Cube && d.depth % kCubeMinSlices != 0) {
        error = "cube map without six faces each";
        return false;
    }
    LatteSurfaceLevels layout;
    if (!surface_levels(surface, layout, error)) {
        return false;
    }
    for (const LatteSurfaceLevel& level : layout.levels) {
        const LatteSurfaceAddressing probe{level.tile_mode, 8, 1, 1, false, 0, 0};
        if (!latte_surface_element_offset(probe, 0, 0, 0)) {
            error = unsupported_tile_mode_reason(level.tile_mode);
            return false;
        }
    }
    if (layout.levels.front().pitch != surface.pitch) {
        error = "surface pitch does not match its layout";
        return false;
    }
    if (levels_of(surface) < layout.layout.mip_levels) {
        error = "surface mip levels do not match its layout";
        return false;
    }

    const uint32_t element_bits = latte_surface_element_bits(d.format);
    const uint32_t element_bytes = element_bits / 8;
    const bool compressed = latte_surface_is_block_compressed(d.format);
    result.format = rule->host;
    result.width = d.width;
    result.height = is_one_dimensional(d.dim) ? 1 : std::max<uint32_t>(d.height, 1);
    result.layers = result.kind == HostTextureKind::Cube
                        ? std::max<uint32_t>(d.depth, kCubeMinSlices)
                    : (result.kind == HostTextureKind::Texture1DArray ||
                       result.kind == HostTextureKind::Texture2DArray)
                        ? std::max<uint32_t>(d.depth, 1)
                        : 1;
    const uint32_t host_bytes = host_texel_bytes(rule->host);
    const bool macro_mips = layout.levels.size() > 1 &&
                            layout.levels[1].tile_mode == kTile2DThin1;
    uint64_t total = 0;
    for (uint32_t index = 0; index < layout.levels.size(); ++index) {
        const LatteSurfaceLevel& level = layout.levels[index];
        HostTextureLevel out;
        out.width = level_extent(result.width, index);
        out.height = level_extent(result.height, index);
        // The layout may pad the slices.
        out.depth = result.kind == HostTextureKind::Texture3D
                        ? level_extent(d.depth, index)
                        : result.layers;
        const uint32_t columns =
            compressed ? (out.width + kBlockSide - 1) / kBlockSide : out.width;
        out.rows =
            compressed ? (out.height + kBlockSide - 1) / kBlockSide : out.height;
        out.row_bytes = columns * host_bytes;
        total += static_cast<uint64_t>(out.row_bytes) * out.rows * out.depth;
        if (total > kMaxHostTextureBytes) {
            error = "texture is too large";
            return false;
        }
        out.data.resize(static_cast<size_t>(out.row_bytes) * out.rows * out.depth);

        LevelSource source;
        const bool from_image = index == 0;
        const std::span<const uint8_t>& data = from_image ? image : mips;
        if (static_cast<uint64_t>(level.offset) + level.size > data.size()) {
            error = "surface data is smaller than its layout";
            return false;
        }
        source.bytes = data.subspan(level.offset, level.size);
        uint32_t swizzle = d.swizzle;
        if (!from_image) {
            swizzle = macro_mips ? mip_swizzle(surface) : 0;
        }
        source.addressing = {level.tile_mode, element_bits, level.pitch,
                             level.height, depth_use,
                             (swizzle >> kPipeSwizzleShift) & 1u,
                             (swizzle >> kBankSwizzleShift) & 3u};
        if (!decode_level(source, *rule, element_bytes, out, error)) {
            return false;
        }
        result.levels.push_back(std::move(out));
    }
    texture = std::move(result);
    return true;
}

bool read_guest_texture(const GuestMemory& memory, uint32_t address,
                        HostTexture& texture, std::string& error) {
    GuestSurface surface;
    if (!read_guest_surface(memory, address, surface, error)) {
        return false;
    }
    LatteSurfaceLevels layout;
    if (!surface_levels(surface, layout, error)) {
        return false;
    }
    uint32_t mip_address = surface.mip_address;
    if (layout.levels.size() > 1 && layout.levels[1].tile_mode == kTile2DThin1) {
        mip_address &= ~kMipSwizzleMask;
    }
    std::vector<uint8_t> image(surface.image_size);
    std::vector<uint8_t> mips(layout.levels.size() > 1 ? surface.mip_size : 0);
    try {
        memory.read_bytes(surface.image_address, image, 0);
        memory.read_bytes(mip_address, mips, 0);
    } catch (const GuestFault&) {
        error = "surface data is not readable";
        return false;
    }
    return decode_surface(surface, image, mips, texture, error);
}

}  // namespace nwii::runtime
