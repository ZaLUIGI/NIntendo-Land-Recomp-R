// The data a draw pulls from guest memory: indices, textures with their
// samplers, and uniform blocks.

#include "runtime/gx2_draw_description.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
// View fields and component map after the GX2Surface in GX2Texture.
constexpr uint32_t kTextureFirstMipOffset = 0x74;
constexpr uint32_t kTextureMipCountOffset = 0x78;
constexpr uint32_t kTextureFirstSliceOffset = 0x7C;
constexpr uint32_t kTextureSliceCountOffset = 0x80;
constexpr uint32_t kTextureComponentMapOffset = 0x84;

bool read_range(const GuestMemory& memory, uint32_t address,
                std::span<uint8_t> output) {
    if (uint64_t{address} + output.size() > uint64_t{1} << 32) {
        return false;
    }
    try {
        memory.read_bytes(address, output, 0);
    } catch (const GuestFault&) {
        return false;
    }
    return true;
}

// The vertex numbers as the draw names them, before the base vertex.
bool read_indices(const GuestMemory& memory, const Gx2DrawState& draw,
                  std::vector<uint32_t>& values, std::string& error) {
    values.resize(draw.count);
    if (!draw.indexed) {
        for (uint32_t i = 0; i < draw.count; ++i) {
            values[i] = i;
        }
        return true;
    }
    const bool wide = draw.index_type == kIndexU32 ||
                      draw.index_type == kIndexU32Little;
    const bool narrow = draw.index_type == kIndexU16 ||
                        draw.index_type == kIndexU16Little;
    if (!wide && !narrow) {
        error = "invalid index type";
        return false;
    }
    const bool little = draw.index_type == kIndexU16Little ||
                        draw.index_type == kIndexU32Little;
    const uint32_t size = wide ? 4 : 2;
    std::vector<uint8_t> bytes(size_t{draw.count} * size);
    if (!read_range(memory, draw.indices, bytes)) {
        error = "index buffer is not readable";
        return false;
    }
    for (uint32_t i = 0; i < draw.count; ++i) {
        uint32_t value = 0;
        for (uint32_t byte = 0; byte < size; ++byte) {
            const uint32_t shift = 8 * (little ? byte : size - 1 - byte);
            value |= uint32_t{bytes[size_t{i} * size + byte]} << shift;
        }
        values[i] = value;
    }
    return true;
}

// Turns one run of vertices, free of restarts, into list primitives. The
// rotation of each triangle keeps the winding and the first vertex.
bool append_primitives(GuestPrimitive mode, std::span<const uint32_t> run,
                       std::vector<uint32_t>& out) {
    const size_t count = run.size();
    const auto add = [&](std::initializer_list<size_t> corners) {
        for (const size_t corner : corners) {
            out.push_back(run[corner]);
        }
    };
    const auto whole = [&](size_t size) {
        out.insert(out.end(), run.begin(), run.end() - count % size);
    };
    switch (mode) {
    case GuestPrimitive::Points: whole(1); return true;
    case GuestPrimitive::Lines: whole(2); return true;
    case GuestPrimitive::Triangles:
    case GuestPrimitive::Rects: whole(3); return true;
    case GuestPrimitive::LineStrip:
    case GuestPrimitive::LineLoop:
        for (size_t i = 0; i + 1 < count; ++i) {
            add({i, i + 1});
        }
        if (mode == GuestPrimitive::LineLoop && count > 1) {
            add({count - 1, 0});
        }
        return true;
    case GuestPrimitive::TriangleStrip:
        for (size_t i = 0; i + 2 < count; ++i) {
            const size_t odd = i & 1;
            add({i, i + 1 + odd, i + 2 - odd});
        }
        return true;
    case GuestPrimitive::TriangleFan:
        for (size_t i = 0; i + 2 < count; ++i) {
            add({i + 1, i + 2, 0});
        }
        return true;
    case GuestPrimitive::Quads:
        for (size_t i = 0; i + 3 < count; i += 4) {
            add({i, i + 1, i + 2, i, i + 2, i + 3});
        }
        return true;
    case GuestPrimitive::QuadStrip:
        for (size_t i = 0; i + 3 < count; i += 2) {
            add({i, i + 1, i + 2, i + 2, i + 1, i + 3});
        }
        return true;
    }
    return false;
}

Topology topology_of(GuestPrimitive mode) {
    switch (mode) {
    case GuestPrimitive::Points:
        return Topology::PointList;
    case GuestPrimitive::Lines:
    case GuestPrimitive::LineStrip:
    case GuestPrimitive::LineLoop:
        return Topology::LineList;
    default:
        return Topology::TriangleList;
    }
}

bool restarts(GuestPrimitive mode) {
    return mode == GuestPrimitive::LineStrip ||
           mode == GuestPrimitive::LineLoop ||
           mode == GuestPrimitive::TriangleStrip ||
           mode == GuestPrimitive::TriangleFan;
}

bool describe_view(const GuestMemory& memory, TextureBinding& binding,
                   std::string& error) {
    if (!read_guest_surface(memory, binding.address, binding.surface,
                            error)) {
        return false;
    }
    uint32_t component_map = 0;
    try {
        const uint32_t base = binding.address;
        binding.first_mip = memory.read32(base + kTextureFirstMipOffset, 0);
        binding.mip_count = memory.read32(base + kTextureMipCountOffset, 0);
        binding.first_slice =
            memory.read32(base + kTextureFirstSliceOffset, 0);
        binding.slice_count =
            memory.read32(base + kTextureSliceCountOffset, 0);
        component_map = memory.read32(base + kTextureComponentMapOffset, 0);
    } catch (const GuestFault&) {
        error = "texture view is not readable";
        return false;
    }
    const auto& surface = binding.surface.description;
    const uint32_t mips = std::max(surface.mip_levels, 1u);
    const uint32_t slices = std::max(surface.depth, 1u);
    if (binding.first_mip >= mips || binding.first_slice >= slices) {
        error = "texture view is outside its surface";
        return false;
    }
    // A view may name more than the surface has; it ends where that does.
    binding.mip_count =
        std::clamp(binding.mip_count, 1u, mips - binding.first_mip);
    binding.slice_count =
        std::clamp(binding.slice_count, 1u, slices - binding.first_slice);
    for (uint32_t channel = 0; channel < 4; ++channel) {
        const uint32_t select = component_map >> (24 - 8 * channel) & 0xFF;
        if (select > static_cast<uint32_t>(ComponentSelect::One)) {
            error = "invalid texture component map";
            return false;
        }
        binding.swizzle[channel] = static_cast<ComponentSelect>(select);
    }
    return true;
}

bool read_sampler(const GuestMemory& memory, uint32_t address,
                  SamplerState& sampler) {
    std::array<uint32_t, 3> words{};
    try {
        for (uint32_t i = 0; i < words.size(); ++i) {
            words[i] = memory.read32(address + 4 * i, 0);
        }
    } catch (const GuestFault&) {
        return false;
    }
    sampler = decode_sampler(words);
    return true;
}
}  // namespace

bool build_host_indices(const GuestMemory& memory, const Gx2DrawState& draw,
                        uint32_t restart_index, HostIndices& result,
                        std::string& error) {
    if (draw.count > kMaxDrawVertices) {
        error = "draw has too many vertices";
        return false;
    }
    const auto mode = static_cast<GuestPrimitive>(draw.mode);
    if (!append_primitives(mode, {}, result.indices)) {
        error = "unsupported primitive mode " + std::to_string(draw.mode);
        return false;
    }
    std::vector<uint32_t> values;
    if (!read_indices(memory, draw, values, error)) {
        return false;
    }
    const bool narrow = draw.index_type == kIndexU16 ||
                        draw.index_type == kIndexU16Little;
    const uint32_t restart =
        draw.indexed && narrow ? restart_index & 0xFFFF : restart_index;
    HostIndices built;
    built.topology = topology_of(mode);
    built.rect_list = mode == GuestPrimitive::Rects;
    const std::span<const uint32_t> all{values};
    size_t start = 0;
    for (size_t i = 0; i <= all.size(); ++i) {
        const bool cut =
            i < all.size() && draw.indexed && restarts(mode) &&
            all[i] == restart;
        if (cut || i == all.size()) {
            append_primitives(mode, all.subspan(start, i - start),
                              built.indices);
            start = i + 1;
        }
    }
    for (uint32_t& index : built.indices) {
        index += draw.offset;
    }
    if (!built.indices.empty()) {
        const auto [low, high] =
            std::minmax_element(built.indices.begin(), built.indices.end());
        built.min_index = *low;
        built.max_index = *high;
    }
    result = std::move(built);
    return true;
}

SamplerState decode_sampler(const std::array<uint32_t, 3>& words) {
    const auto field = [](uint32_t word, uint32_t shift, uint32_t width) {
        return word >> shift & ((1u << width) - 1);
    };
    constexpr float kLodScale = 1.0f / 64.0f;
    const uint32_t word0 = words[0];
    const uint32_t word1 = words[1];
    SamplerState sampler;
    sampler.clamp_x = static_cast<ClampMode>(field(word0, 0, 3));
    sampler.clamp_y = static_cast<ClampMode>(field(word0, 3, 3));
    sampler.clamp_z = static_cast<ClampMode>(field(word0, 6, 3));
    sampler.mag_linear = field(word0, 9, 1) != 0;
    sampler.min_linear = field(word0, 12, 1) != 0;
    sampler.mip_filter =
        static_cast<MipFilter>(std::min(field(word0, 17, 2), 2u));
    sampler.max_anisotropy = 1u << std::min(field(word0, 19, 3), 4u);
    sampler.border = static_cast<BorderColor>(field(word0, 22, 2));
    sampler.compare = static_cast<CompareOp>(field(word0, 26, 3));
    sampler.min_lod = static_cast<float>(field(word1, 0, 10)) * kLodScale;
    sampler.max_lod = static_cast<float>(field(word1, 10, 10)) * kLodScale;
    // The bias is the signed top twelve bits.
    sampler.lod_bias =
        static_cast<float>(static_cast<int32_t>(word1) >> 20) * kLodScale;
    return sampler;
}

bool describe_textures(const GuestMemory& memory,
                       std::span<const uint32_t> texture_addresses,
                       std::span<const uint32_t> sampler_addresses,
                       std::span<const LatteSamplerEntry> entries,
                       std::vector<TextureBinding>& bindings,
                       std::string& error) {
    std::vector<TextureBinding> result;
    for (const LatteSamplerEntry& entry : entries) {
        TextureBinding binding;
        binding.unit = entry.unit;
        binding.kind = entry.kind;
        const std::string unit = "texture unit " + std::to_string(entry.unit);
        if (entry.unit >= texture_addresses.size()) {
            error = unit + " does not exist";
            return false;
        }
        binding.address = texture_addresses[entry.unit];
        binding.bound = binding.address != 0;
        if (binding.bound && !describe_view(memory, binding, error)) {
            error = unit + ": " + error;
            return false;
        }
        const uint32_t sampler = entry.unit < sampler_addresses.size()
                                     ? sampler_addresses[entry.unit]
                                     : 0;
        if (sampler != 0 &&
            !read_sampler(memory, sampler, binding.sampler)) {
            error = unit + ": sampler is not readable";
            return false;
        }
        result.push_back(binding);
    }
    bindings = std::move(result);
    return true;
}

bool pack_uniform_blocks(
    const GuestMemory& memory,
    const std::array<Gx2UniformBlockState, kUniformBlockCount>& blocks,
    std::span<const uint32_t> block_ids, PackedUniformBlocks& packed,
    std::string& error) {
    constexpr size_t kVectorBytes = 16;
    PackedUniformBlocks result;
    for (const uint32_t id : block_ids) {
        const std::string name = "uniform block " + std::to_string(id);
        if (id >= blocks.size() || !blocks[id].valid) {
            error = name + " is not bound";
            return false;
        }
        const Gx2UniformBlockState& block = blocks[id];
        if (block.size > kMaxUniformBlockBytes) {
            error = name + " is too large";
            return false;
        }
        const size_t start = result.bytes.size();
        const size_t padded =
            (block.size + kVectorBytes - 1) / kVectorBytes * kVectorBytes;
        result.bytes.resize(start + padded);
        if (!read_range(memory, block.address,
                        std::span{result.bytes}.subspan(start, block.size))) {
            error = name + " is not readable";
            return false;
        }
        result.block_base[id] = static_cast<int32_t>(start / kVectorBytes);
    }
    packed = std::move(result);
    return true;
}

}  // namespace nwii::runtime
