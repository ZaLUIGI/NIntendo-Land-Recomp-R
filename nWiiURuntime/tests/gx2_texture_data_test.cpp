#include "runtime/gx2_texture_data.h"
#include "test_support.h"

#include <algorithm>
#include <array>
#include <cstdint>
#include <functional>
#include <string>
#include <variant>
#include <vector>

namespace {
using namespace nwii::runtime;
using H = HostTextureFormat;

constexpr uint32_t kSurfaceAddress = 0x10000000;
constexpr uint32_t kImageAddress = 0x10010000;
constexpr uint32_t kMipAddress = 0x10200000;
constexpr uint32_t kMappedBytes = 0x500000;
constexpr uint32_t kFormatRgba8 = 0x1A;
constexpr uint32_t kColorUse = kUseColorBuffer;

struct Spec {
    uint32_t dim = kDimTexture2D;
    uint32_t width = 1;
    uint32_t height = 1;
    uint32_t depth = 1;
    uint32_t mip_levels = 1;
    uint32_t format = kFormatRgba8;
    uint32_t use = kColorUse;
    uint32_t tile_mode = kTileLinearSpecial;
    uint32_t swizzle = 0;
    uint32_t mip_swizzle = 0;
};

// Bytes of the element at (x, y) of a slice of a level.
using TexelFunction = std::function<std::vector<uint8_t>(
    uint32_t level, uint32_t slice, uint32_t x, uint32_t y)>;
using OffsetFunction = std::function<uint32_t(
    const LatteSurfaceLevel& level, uint32_t x, uint32_t y, uint32_t slice)>;

void put_be32(std::vector<uint8_t>& bytes, size_t offset, uint32_t value) {
    for (int i = 0; i < 4; ++i) {
        bytes[offset + i] = static_cast<uint8_t>(value >> (24 - 8 * i));
    }
}

LatteSurfaceDescriptor descriptor_of(const Spec& spec) {
    return {spec.dim,        spec.width, spec.height, spec.depth,
            spec.mip_levels, spec.format, 0,          spec.use,
            spec.tile_mode,  spec.swizzle};
}

// Placement written from the layout rules, separate from the code under test.
OffsetFunction linear_offsets(uint32_t element_bytes) {
    return [element_bytes](const LatteSurfaceLevel& level, uint32_t x,
                           uint32_t y, uint32_t slice) {
        return ((slice * level.height + y) * level.pitch + x) * element_bytes;
    };
}

OffsetFunction micro_tiled_offsets(uint32_t element_bytes) {
    return [element_bytes](const LatteSurfaceLevel& level, uint32_t x,
                           uint32_t y, uint32_t slice) {
        const uint32_t x0 = x & 1, x1 = (x >> 1) & 1, x2 = (x >> 2) & 1;
        const uint32_t y0 = y & 1, y1 = (y >> 1) & 1, y2 = (y >> 2) & 1;
        uint32_t pixel;
        switch (element_bytes) {
        case 1: pixel = x0 | x1 << 1 | x2 << 2 | y1 << 3 | y0 << 4 | y2 << 5; break;
        case 2: pixel = x0 | x1 << 1 | x2 << 2 | y0 << 3 | y1 << 4 | y2 << 5; break;
        case 8: pixel = x0 | y0 << 1 | x1 << 2 | x2 << 3 | y1 << 4 | y2 << 5; break;
        case 16: pixel = y0 | x0 << 1 | x1 << 2 | x2 << 3 | y1 << 4 | y2 << 5; break;
        default: pixel = x0 | x1 << 1 | y0 << 2 | x2 << 3 | y1 << 4 | y2 << 5; break;
        }
        const uint32_t tile = (y / 8) * (level.pitch / 8) + x / 8;
        return slice * level.height * level.pitch * element_bytes +
               tile * 64 * element_bytes + pixel * element_bytes;
    };
}

OffsetFunction macro_tiled_offsets(uint32_t element_bytes, uint32_t swizzle) {
    return [=](const LatteSurfaceLevel& level, uint32_t x, uint32_t y,
               uint32_t slice) {
        const LatteSurfaceAddressing addressing{
            level.tile_mode, element_bytes * 8, level.pitch, level.height,
            false,           (swizzle >> 8) & 1, (swizzle >> 9) & 3};
        return *latte_surface_element_offset(addressing, x, y, slice);
    };
}

struct SurfaceData {
    std::vector<uint8_t> image;
    std::vector<uint8_t> mips;
    LatteSurfaceLevels layout;
};

// Fills a surface with the elements `texel` gives, each at the offset
// `placement` chooses for the tile mode of its level.
SurfaceData make_data(const Spec& spec, const TexelFunction& texel,
                      const std::function<OffsetFunction(uint32_t)>& placement) {
    SurfaceData data;
    const auto result = calculate_surface_levels(descriptor_of(spec));
    test::require(std::holds_alternative<LatteSurfaceLevels>(result),
                  "the layout of the test surface is known");
    data.layout = std::get<LatteSurfaceLevels>(result);
    data.image.assign(data.layout.layout.image_size, 0);
    data.mips.assign(data.layout.layout.mipmap_size, 0);
    const bool block = latte_surface_is_block_compressed(spec.format);
    for (uint32_t index = 0; index < data.layout.levels.size(); ++index) {
        const auto& level = data.layout.levels[index];
        const auto offsets = placement(level.tile_mode);
        auto& store = index == 0 ? data.image : data.mips;
        const uint32_t width = std::max<uint32_t>(spec.width >> index, 1);
        const uint32_t height =
            spec.dim == kDimTexture1D || spec.dim == kDimTexture1DArray
                ? 1
                : std::max<uint32_t>(spec.height >> index, 1);
        const uint32_t columns = block ? (width + 3) / 4 : width;
        const uint32_t rows = block ? (height + 3) / 4 : height;
        for (uint32_t slice = 0; slice < level.slices; ++slice) {
            for (uint32_t y = 0; y < rows; ++y) {
                for (uint32_t x = 0; x < columns; ++x) {
                    const auto bytes = texel(index, slice, x, y);
                    const uint32_t at =
                        level.offset + offsets(level, x, y, slice);
                    test::require(at + bytes.size() <= store.size(),
                                  "the placement stays inside the level");
                    std::copy(bytes.begin(), bytes.end(), store.begin() + at);
                }
            }
        }
    }
    return data;
}

GuestMemory memory_with(const Spec& spec, const SurfaceData& data,
                        uint32_t pitch_override = 0) {
    GuestMemory memory;
    memory.map(kSurfaceAddress, kMappedBytes, {true, true, false});
    std::vector<uint8_t> bytes(kSurfaceSize);
    const auto& layout = data.layout.layout;
    const uint32_t fields[] = {spec.dim,
                               spec.width,
                               spec.height,
                               spec.depth,
                               spec.mip_levels,
                               spec.format,
                               0,
                               spec.use,
                               layout.image_size,
                               kImageAddress,
                               layout.mipmap_size,
                               kMipAddress | spec.mip_swizzle,
                               spec.tile_mode,
                               spec.swizzle,
                               layout.alignment,
                               pitch_override != 0 ? pitch_override
                                                   : layout.pitch};
    for (size_t i = 0; i < std::size(fields); ++i) {
        put_be32(bytes, i * 4, fields[i]);
    }
    memory.write_bytes(kSurfaceAddress, bytes, 0);
    memory.write_bytes(kImageAddress, data.image, 0);
    memory.write_bytes(kMipAddress, data.mips, 0);
    return memory;
}

HostTexture decode_ok(const Spec& spec, const SurfaceData& data) {
    const GuestMemory memory = memory_with(spec, data);
    HostTexture texture;
    std::string error;
    test::require(read_guest_texture(memory, kSurfaceAddress, texture, error),
                  error.c_str());
    return texture;
}

std::string decode_error(const Spec& spec, const SurfaceData& data) {
    const GuestMemory memory = memory_with(spec, data);
    HostTexture texture;
    std::string error;
    test::require(!read_guest_texture(memory, kSurfaceAddress, texture, error),
                  "the surface is refused");
    return error;
}

std::vector<uint8_t> picture_texel(uint32_t level, uint32_t slice, uint32_t x,
                                   uint32_t y) {
    return {static_cast<uint8_t>(x + level * 16),
            static_cast<uint8_t>(y + slice * 32), static_cast<uint8_t>(x ^ y),
            0xFF};
}

std::vector<uint8_t> expected_level(const HostTextureLevel& level,
                                    uint32_t index) {
    std::vector<uint8_t> bytes;
    for (uint32_t slice = 0; slice < level.depth; ++slice) {
        for (uint32_t y = 0; y < level.rows; ++y) {
            for (uint32_t x = 0; x < level.row_bytes / 4; ++x) {
                const auto texel = picture_texel(index, slice, x, y);
                bytes.insert(bytes.end(), texel.begin(), texel.end());
            }
        }
    }
    return bytes;
}

void check_picture(const HostTexture& texture, const char* what) {
    for (uint32_t i = 0; i < texture.levels.size(); ++i) {
        test::require(texture.levels[i].data ==
                          expected_level(texture.levels[i], i),
                      what);
    }
}

bool has(const std::string& text, const char* part) {
    return text.find(part) != std::string::npos;
}

void test_linear_and_tiled_surfaces_decode_to_the_same_picture() {
    Spec spec;
    spec.width = spec.height = 64;

    const auto linear = decode_ok(
        spec, make_data(spec, picture_texel,
                        [](uint32_t) { return linear_offsets(4); }));
    test::require(linear.kind == HostTextureKind::Texture2D &&
                      linear.format == H::Rgba8Unorm && linear.width == 64 &&
                      linear.height == 64 && linear.layers == 1 &&
                      linear.levels.size() == 1,
                  "a linear surface describes a 2D RGBA texture");
    check_picture(linear, "a linear surface keeps its rows");

    spec.tile_mode = kTile1DThin1;
    const auto micro = decode_ok(
        spec, make_data(spec, picture_texel,
                        [](uint32_t) { return micro_tiled_offsets(4); }));
    test::require(micro.levels[0].data == linear.levels[0].data,
                  "a 1D tiled surface decodes to the linear picture");

    spec.tile_mode = kTile2DThin1;
    for (const uint32_t swizzle : {0u, 0x300u, 0x500u}) {
        spec.swizzle = swizzle;
        const auto macro = decode_ok(
            spec, make_data(spec, picture_texel, [swizzle](uint32_t) {
                return macro_tiled_offsets(4, swizzle);
            }));
        test::require(macro.levels[0].data == linear.levels[0].data,
                      "a 2D tiled surface decodes to the linear picture");
    }
}

void test_tiled_offsets_match_known_addresses() {
    struct Case {
        uint32_t bits, pitch, height, x, y, slice, pipe, bank, expected;
    };
    // Offsets from an independent evaluation of the hardware address rules.
    const Case macro[] = {
        {32, 64, 64, 0, 0, 0, 0, 0, 0},
        {32, 64, 64, 1, 0, 0, 0, 0, 4},
        {32, 64, 64, 8, 0, 0, 0, 0, 768},
        {32, 64, 64, 0, 8, 0, 0, 0, 256},
        {32, 64, 64, 17, 19, 0, 0, 0, 4180},
        {32, 64, 64, 63, 63, 0, 0, 0, 14588},
        {32, 64, 64, 33, 40, 0, 0, 0, 11012},
        {32, 64, 64, 5, 5, 1, 0, 0, 17076},
        {32, 64, 64, 5, 5, 3, 0, 0, 50868},
        {32, 64, 64, 40, 21, 0, 1, 2, 6800},
        {32, 64, 64, 40, 21, 2, 1, 3, 40080},
        {8, 128, 32, 100, 25, 0, 0, 0, 3540},
        {16, 64, 32, 50, 30, 0, 0, 0, 2532},
        {64, 32, 32, 31, 31, 0, 0, 0, 6904},
        {128, 32, 32, 20, 13, 0, 1, 0, 5264},
        {64, 64, 16, 45, 3, 5, 0, 1, 47064},
    };
    for (const Case& c : macro) {
        const LatteSurfaceAddressing addressing{
            kTile2DThin1, c.bits, c.pitch, c.height, false, c.pipe, c.bank};
        test::require(latte_surface_element_offset(addressing, c.x, c.y,
                                                   c.slice) == c.expected,
                      "2D tiled offsets follow the address rules");
    }
    const Case micro[] = {
        {8, 32, 16, 9, 3, 0, 0, 0, 89},
        {16, 16, 16, 5, 11, 0, 0, 0, 314},
        {32, 16, 16, 13, 2, 0, 0, 0, 356},
        {64, 8, 8, 7, 7, 0, 0, 0, 504},
        {128, 8, 8, 3, 6, 0, 0, 0, 864},
        {32, 16, 16, 9, 9, 2, 0, 0, 2836},
    };
    for (const Case& c : micro) {
        const LatteSurfaceAddressing addressing{
            kTile1DThin1, c.bits, c.pitch, c.height, false, 0, 0};
        test::require(latte_surface_element_offset(addressing, c.x, c.y,
                                                   c.slice) == c.expected,
                      "1D tiled offsets follow the address rules");
    }
    const LatteSurfaceAddressing thick{kTile1DThick, 32, 8, 8, false, 0, 0};
    test::require(latte_surface_element_offset(thick, 0, 0, 1) == 256 &&
                      latte_surface_element_offset(thick, 1, 0, 3) == 772 &&
                      latte_surface_element_offset(thick, 0, 0, 4) == 1024,
                  "a thick 1D tile holds four slices");
    const LatteSurfaceAddressing macro_thick{kTile2DThick, 32, 32, 64,
                                             false,        0,  0};
    test::require(
        latte_surface_element_offset(macro_thick, 0, 0, 1) == 2048 &&
            latte_surface_element_offset(macro_thick, 0, 0, 4) == 33280,
        "thick macro tiles rotate once per four slices");
}

void test_mip_chains_use_each_levels_own_layout() {
    Spec micro;
    micro.width = micro.height = 16;
    micro.mip_levels = 5;
    micro.tile_mode = kTile1DThin1;
    const auto texture = decode_ok(
        micro, make_data(micro, picture_texel,
                         [](uint32_t) { return micro_tiled_offsets(4); }));
    test::require(texture.levels.size() == 5 && texture.levels[1].width == 8 &&
                      texture.levels[4].width == 1 &&
                      texture.levels[4].height == 1,
                  "every mip level is half the one before");
    check_picture(texture, "1D tiled mip levels keep their pictures");

    // Small levels of a 2D tiled chain fall back to 1D tiles; the mip pointer
    // carries the swizzle of the levels that stay 2D.
    Spec macro;
    macro.width = macro.height = 64;
    macro.mip_levels = 4;
    macro.tile_mode = kTile2DThin1;
    macro.swizzle = 0x300;
    macro.mip_swizzle = 0x300;
    const auto chain = make_data(macro, picture_texel, [](uint32_t mode) {
        return mode == kTile2DThin1 ? macro_tiled_offsets(4, 0x300)
                                    : micro_tiled_offsets(4);
    });
    test::require(chain.layout.levels[1].tile_mode == kTile2DThin1 &&
                      chain.layout.levels.back().tile_mode == kTile1DThin1,
                  "the small levels of a 2D chain are 1D tiled");
    check_picture(decode_ok(macro, chain),
                  "a mixed tiled chain decodes level by level");

    // Or the swizzle field names the first level without swizzle in its third
    // byte, and the mip pointer is plain.
    macro.swizzle = 0x20300;
    macro.mip_swizzle = 0;
    check_picture(decode_ok(macro, chain),
                  "the swizzle field reaches the levels that stay 2D");
}

void test_cube_volume_array_and_line_surfaces_keep_their_slices() {
    const auto linear = [](uint32_t) { return linear_offsets(4); };

    Spec cube;
    cube.dim = kDimTextureCube;
    cube.width = cube.height = 8;
    cube.depth = 6;
    const auto faces = decode_ok(cube, make_data(cube, picture_texel, linear));
    test::require(faces.kind == HostTextureKind::Cube && faces.layers == 6 &&
                      faces.levels[0].depth == 6,
                  "a cube has six faces");
    check_picture(faces, "each face keeps its own picture");

    cube.depth = 12;
    const auto cubes = decode_ok(cube, make_data(cube, picture_texel, linear));
    test::require(cubes.layers == 12 && cubes.levels[0].depth == 12,
                  "a cube map array has six faces for each cube");
    check_picture(cubes, "each face of an array keeps its own picture");

    Spec volume;
    volume.dim = kDimTexture3D;
    volume.width = volume.height = 4;
    volume.depth = 4;
    volume.mip_levels = 3;
    const auto texture =
        decode_ok(volume, make_data(volume, picture_texel, linear));
    test::require(texture.kind == HostTextureKind::Texture3D &&
                      texture.levels[0].depth == 4 &&
                      texture.levels[1].depth == 2 &&
                      texture.levels[2].depth == 1,
                  "a 3D texture halves its depth with each level");
    check_picture(texture, "the slices of a 3D texture keep their pictures");

    Spec array;
    array.dim = kDimTexture2DArray;
    array.width = array.height = 8;
    array.depth = 3;
    array.tile_mode = kTile1DThin1;
    const auto layers = decode_ok(
        array, make_data(array, picture_texel,
                         [](uint32_t) { return micro_tiled_offsets(4); }));
    test::require(layers.kind == HostTextureKind::Texture2DArray &&
                      layers.layers == 3,
                  "an array keeps its layers");
    check_picture(layers, "the layers of a tiled array keep their pictures");

    Spec line;
    line.dim = kDimTexture1D;
    line.width = 8;
    const auto strip = decode_ok(line, make_data(line, picture_texel, linear));
    test::require(strip.kind == HostTextureKind::Texture1D &&
                      strip.height == 1 && strip.levels[0].rows == 1,
                  "a 1D texture is one row");
}

struct FormatCase {
    uint32_t format;
    uint32_t use;
    std::vector<uint8_t> input;
    HostTextureFormat host;
    std::vector<uint8_t> expected;
};

void check_format(const FormatCase& c) {
    Spec spec;
    spec.format = c.format;
    spec.use = c.use;
    const uint32_t element_bytes = c.input.size();
    const auto data = make_data(
        spec,
        [&](uint32_t, uint32_t, uint32_t, uint32_t) { return c.input; },
        [&](uint32_t) { return linear_offsets(element_bytes); });
    const auto texture = decode_ok(spec, data);
    test::require(texture.format == c.host &&
                      texture.levels[0].data == c.expected &&
                      texture.levels[0].row_bytes == c.expected.size(),
                  "a texel takes the host format and bytes of its format");
}

std::vector<uint8_t> word(uint32_t value) {
    return {static_cast<uint8_t>(value), static_cast<uint8_t>(value >> 8),
            static_cast<uint8_t>(value >> 16),
            static_cast<uint8_t>(value >> 24)};
}

void test_each_format_family_becomes_its_host_format() {
    const std::vector<uint8_t> two{1, 2};
    const std::vector<uint8_t> four{1, 2, 3, 4};
    const std::vector<uint8_t> eight{1, 2, 3, 4, 5, 6, 7, 8};
    const std::vector<uint8_t> sixteen(16, 7);
    const std::vector<FormatCase> cases = {
        {0x01, kColorUse, {0x80}, H::R8Unorm, {0x80}},
        {0x201, kColorUse, {0x80}, H::R8Snorm, {0x80}},
        {0x101, kColorUse, {0x80}, H::R8Uint, {0x80}},
        {0x301, kColorUse, {0x80}, H::R8Sint, {0x80}},
        {0x07, kColorUse, two, H::Rg8Unorm, two},
        {0x207, kColorUse, two, H::Rg8Snorm, two},
        {0x107, kColorUse, two, H::Rg8Uint, two},
        {0x307, kColorUse, two, H::Rg8Sint, two},
        {0x1A, kColorUse, four, H::Rgba8Unorm, four},
        {0x41A, kColorUse, four, H::Rgba8Srgb, four},
        {0x21A, kColorUse, four, H::Rgba8Snorm, four},
        {0x11A, kColorUse, four, H::Rgba8Uint, four},
        {0x31A, kColorUse, four, H::Rgba8Sint, four},
        {0x05, kColorUse, two, H::R16Unorm, two},
        {0x205, kColorUse, two, H::R16Snorm, two},
        {0x105, kColorUse, two, H::R16Uint, two},
        {0x305, kColorUse, two, H::R16Sint, two},
        {0x806, kColorUse, two, H::R16Float, two},
        {0x0F, kColorUse, four, H::Rg16Unorm, four},
        {0x20F, kColorUse, four, H::Rg16Snorm, four},
        {0x10F, kColorUse, four, H::Rg16Uint, four},
        {0x30F, kColorUse, four, H::Rg16Sint, four},
        {0x810, kColorUse, four, H::Rg16Float, four},
        {0x1F, kColorUse, eight, H::Rgba16Unorm, eight},
        {0x21F, kColorUse, eight, H::Rgba16Snorm, eight},
        {0x11F, kColorUse, eight, H::Rgba16Uint, eight},
        {0x31F, kColorUse, eight, H::Rgba16Sint, eight},
        {0x820, kColorUse, eight, H::Rgba16Float, eight},
        {0xC20, kColorUse, eight, H::Rgba16Float, eight},
        {0x10D, kColorUse, four, H::R32Uint, four},
        {0x30D, kColorUse, four, H::R32Sint, four},
        {0x80E, kColorUse, four, H::R32Float, four},
        {0x11D, kColorUse, eight, H::Rg32Uint, eight},
        {0x31D, kColorUse, eight, H::Rg32Sint, eight},
        {0x81E, kColorUse, eight, H::Rg32Float, eight},
        {0x122, kColorUse, sixteen, H::Rgba32Uint, sixteen},
        {0x322, kColorUse, sixteen, H::Rgba32Sint, sixteen},
        {0x823, kColorUse, sixteen, H::Rgba32Float, sixteen},
        {0x816, kColorUse, four, H::Rg11B10Float, four},
        {0x19, kColorUse, four, H::Rgb10A2Unorm, four},
        {0x119, kColorUse, four, H::Rgb10A2Uint, four},
        // 10-bit fields 511, -512, 1 and a 2-bit field of -1
        {0x219, kColorUse, word(0x1FFu | 0x200u << 10 | 1u << 20 | 3u << 30),
         H::Rgba16Snorm, {0xFF, 0x7F, 0x01, 0x80, 0x40, 0x00, 0x01, 0x80}},
        // alpha 3 in the low bits, then red 1, green 2, blue 3
        {0x1B, kColorUse, word(3u | 1u << 2 | 2u << 12 | 3u << 22),
         H::Rgb10A2Unorm, word(1u | 2u << 10 | 3u << 20 | 3u << 30)},
        {0x08, kColorUse, {0xFF, 0x07}, H::Rgba8Unorm, {255, 255, 0, 255}},
        {0x0A, kColorUse, {0x1F, 0x80}, H::Rgba8Unorm, {255, 0, 0, 255}},
        {0x0A, kColorUse, {0x1F, 0x00}, H::Rgba8Unorm, {255, 0, 0, 0}},
        {0x0C, kColorUse, {0x00, 0xF8}, H::Rgba8Unorm, {255, 0, 0, 0}},
        {0x0C, kColorUse, {0x01, 0xF8}, H::Rgba8Unorm, {255, 0, 0, 255}},
        {0x0B, kColorUse, {0x0F, 0x5A}, H::Rgba8Unorm, {255, 0, 170, 85}},
        {0x05, kUseDepthBuffer, two, H::Depth16Unorm, two},
        {0x80E, kUseDepthBuffer, four, H::Depth32Float, four},
        {0x11, kUseDepthBuffer, four, H::Depth24Stencil8, four},
        {0x81C, kUseDepthBuffer, eight, H::Depth32FloatStencil8, eight},
    };
    for (const FormatCase& c : cases) {
        check_format(c);
    }
}

void test_compressed_blocks_are_untiled_but_not_decoded() {
    struct Case {
        uint32_t format;
        HostTextureFormat host;
        uint32_t block_bytes;
    };
    const Case cases[] = {
        {0x31, H::Bc1Unorm, 8},  {0x431, H::Bc1Srgb, 8},
        {0x32, H::Bc2Unorm, 16}, {0x432, H::Bc2Srgb, 16},
        {0x33, H::Bc3Unorm, 16}, {0x433, H::Bc3Srgb, 16},
        {0x34, H::Bc4Unorm, 8},  {0x234, H::Bc4Snorm, 8},
        {0x35, H::Bc5Unorm, 16}, {0x235, H::Bc5Snorm, 16},
    };
    for (const Case& c : cases) {
        Spec spec;
        spec.format = c.format;
        spec.width = spec.height = 16;
        spec.mip_levels = 3;
        spec.tile_mode = kTile1DThin1;
        const auto texel = [&](uint32_t level, uint32_t, uint32_t x,
                               uint32_t y) {
            std::vector<uint8_t> block(c.block_bytes);
            for (uint32_t i = 0; i < c.block_bytes; ++i) {
                block[i] =
                    static_cast<uint8_t>(level * 64 + y * 16 + x * 4 + i);
            }
            return block;
        };
        const auto texture = decode_ok(
            spec, make_data(spec, texel, [&](uint32_t) {
                return micro_tiled_offsets(c.block_bytes);
            }));
        test::require(texture.format == c.host &&
                          host_format_is_compressed(c.host) &&
                          host_texel_bytes(c.host) == c.block_bytes,
                      "a compressed format keeps its blocks");
        test::require(texture.levels.size() == 3 &&
                          texture.levels[0].rows == 4 &&
                          texture.levels[0].row_bytes == 4 * c.block_bytes &&
                          texture.levels[1].rows == 2 &&
                          texture.levels[2].rows == 1 &&
                          texture.levels[2].width == 4,
                      "levels count their block rows");
        bool same = true;
        for (uint32_t index = 0; index < 3; ++index) {
            const auto& level = texture.levels[index];
            const uint32_t columns = level.row_bytes / c.block_bytes;
            for (uint32_t y = 0; y < level.rows; ++y) {
                for (uint32_t x = 0; x < columns; ++x) {
                    const auto want = texel(index, 0, x, y);
                    const auto* got =
                        &level.data[(y * columns + x) * c.block_bytes];
                    same = same && std::equal(want.begin(), want.end(), got);
                }
            }
        }
        test::require(same, "every block lands in its place untouched");
    }
}

SurfaceData linear_picture(const Spec& spec, uint32_t element_bytes) {
    return make_data(
        spec,
        [&](uint32_t, uint32_t, uint32_t, uint32_t) {
            return std::vector<uint8_t>(element_bytes);
        },
        [&](uint32_t) { return linear_offsets(element_bytes); });
}

void test_unsupported_formats_fail_with_their_names() {
    Spec spec;
    spec.format = 0x02;
    test::require(has(decode_error(spec, linear_picture(Spec{}, 4)),
                      "unsupported surface format 0x2 (R4_G4)"),
                  "R4_G4 is named");
    spec.format = 0x811;
    spec.use = kUseDepthBuffer;
    test::require(has(decode_error(spec, linear_picture(Spec{}, 4)),
                      "0x811 (8_24"),
                  "a float 8_24 depth format is named");
    spec.format = 0x419;
    spec.use = kColorUse;
    test::require(has(decode_error(spec, linear_picture(Spec{}, 4)),
                      "unsupported surface format 0x419"),
                  "sRGB 10-10-10-2 is refused");
    spec.format = 0x11;
    test::require(has(decode_error(spec, linear_picture(Spec{}, 4)),
                      "unsupported surface format 0x11"),
                  "8_24 outside a depth buffer is refused");
}

void test_unsupported_layouts_fail_with_their_names() {
    const SurfaceData none = linear_picture(Spec{}, 4);

    Spec spec;
    spec.tile_mode = 5;
    test::require(has(decode_error(spec, none),
                      "unsupported tile mode 5 (2D thin 2)"),
                  "another tiled mode is named");
    spec.tile_mode = kTileDefault;
    test::require(has(decode_error(spec, none), "unsupported tile mode 0"),
                  "an unresolved mode is refused");

    spec = Spec{};
    spec.dim = 6;
    test::require(has(decode_error(spec, none),
                      "unsupported surface dimension 6"),
                  "a multisampled dimension is refused");

    spec = Spec{};
    spec.dim = kDimTextureCube;
    spec.depth = 8;
    test::require(has(decode_error(spec, none), "without six faces"),
                  "a cube map with left-over faces is refused");
}

void test_untrusted_structures_are_refused() {
    Spec spec;
    spec.width = spec.height = 8;
    const auto data = make_data(
        spec, picture_texel, [](uint32_t) { return linear_offsets(4); });

    HostTexture texture;
    std::string error;
    {
        const GuestMemory memory = memory_with(spec, data, 99);
        test::require(
            !read_guest_texture(memory, kSurfaceAddress, texture, error) &&
                has(error, "pitch"),
            "a pitch that disagrees with the layout is refused");
    }
    GuestMemory memory = memory_with(spec, data);
    test::require(
        !read_guest_texture(memory, 0x70000000, texture, error) &&
            has(error, "not readable"),
        "an unmapped structure is refused");

    GuestSurface surface;
    test::require(read_guest_surface(memory, kSurfaceAddress, surface, error),
                  "the surface structure is read");
    test::require(
        !decode_surface(surface, {data.image.data(), data.image.size() - 4},
                        {}, texture, error) &&
            has(error, "smaller than its layout"),
        "image data shorter than the layout is refused");

    memory.write_bytes(kSurfaceAddress + kSurfaceImageOffset,
                       word(0x7000000) , 0);
    test::require(
        !read_guest_texture(memory, kSurfaceAddress, texture, error) &&
            has(error, "not readable"),
        "an unmapped image pointer is refused");

    const std::vector<uint8_t> huge{0x7F, 0xFF, 0xFF, 0xFF};
    memory.write_bytes(kSurfaceAddress + kSurfaceImageSizeOffset, huge, 0);
    test::require(!read_guest_surface(memory, kSurfaceAddress, surface, error) &&
                      has(error, "out of range"),
                  "an enormous image size is refused");

    const std::vector<uint8_t> wide{0x00, 0x01, 0x00, 0x00};
    memory.write_bytes(kSurfaceAddress + kSurfaceImageSizeOffset,
                       {data.image.begin(), data.image.begin() + 4}, 0);
    memory.write_bytes(kSurfaceAddress + kSurfaceWidthOffset, wide, 0);
    test::require(!read_guest_surface(memory, kSurfaceAddress, surface, error) &&
                      has(error, "out of range"),
                  "an enormous width is refused");
}

void test_format_helpers_describe_the_host_formats() {
    test::require(host_texel_bytes(H::Rgba8Unorm) == 4 &&
                      host_texel_bytes(H::Rgba32Float) == 16 &&
                      host_texel_bytes(H::Bc3Unorm) == 16 &&
                      host_texel_bytes(H::Depth32FloatStencil8) == 8 &&
                      !host_format_is_compressed(H::Rgba8Unorm),
                  "texel sizes follow the formats");
}
}  // namespace

int main() {
    test_linear_and_tiled_surfaces_decode_to_the_same_picture();
    test_tiled_offsets_match_known_addresses();
    test_mip_chains_use_each_levels_own_layout();
    test_cube_volume_array_and_line_surfaces_keep_their_slices();
    test_each_format_family_becomes_its_host_format();
    test_compressed_blocks_are_untiled_but_not_decoded();
    test_unsupported_formats_fail_with_their_names();
    test_unsupported_layouts_fail_with_their_names();
    test_untrusted_structures_are_refused();
    test_format_helpers_describe_the_host_formats();
    return 0;
}
