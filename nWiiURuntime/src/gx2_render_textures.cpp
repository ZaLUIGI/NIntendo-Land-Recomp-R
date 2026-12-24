#include "gx2_render_internal.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
// The renderer reads these numbers, so the orders must not drift.
static_assert(static_cast<int>(HostTextureFormat::Bc1Unorm) == 40);
static_assert(static_cast<int>(HostTextureFormat::Depth32FloatStencil8) ==
              53);
static_assert(static_cast<int>(LatteSamplerKind::Cube) == 2);
static_assert(static_cast<int>(LatteSamplerKind::CubeArray) == 3);
static_assert(static_cast<int>(LatteSamplerKind::Volume) == 4);
static_assert(static_cast<int>(LatteSamplerKind::Array2D) == 5);
constexpr uint32_t kCubeFaces = 6;

uint32_t layers_to_upload(const TextureBinding& binding,
                          const HostTextureLevel& level) {
    const uint32_t visible =
        level.depth - std::min(binding.first_slice, level.depth);
    switch (binding.kind) {
    case LatteSamplerKind::Cube: return kCubeFaces;
    case LatteSamplerKind::CubeArray:
        return std::max(visible / kCubeFaces, 1u) * kCubeFaces;
    case LatteSamplerKind::Volume:
    case LatteSamplerKind::Array2D: return std::max(visible, 1u);
    default: return 1;
    }
}
static_assert(static_cast<int>(ComponentSelect::One) == 5);

NlTextureKey texture_key(const TextureBinding& binding) {
    const auto& surface = binding.surface;
    const auto& description = surface.description;
    NlTextureKey key{};
    key.image = surface.image_address;
    key.mips = surface.mip_address;
    key.format = description.format;
    key.dim = description.dim;
    key.width = description.width;
    key.height = description.height;
    key.depth = description.depth;
    key.pitch = surface.pitch;
    key.tile_mode = description.tile_mode;
    key.tile_swizzle = description.swizzle;
    key.first_mip = binding.first_mip;
    key.mip_count = binding.mip_count;
    key.first_slice = binding.first_slice;
    for (size_t i = 0; i < binding.swizzle.size(); ++i) {
        key.select[i] = static_cast<uint8_t>(binding.swizzle[i]);
    }
    key.kind = static_cast<uint32_t>(binding.kind);
    return key;
}

void read_texture_bytes(Gx2RenderBridge::State& state,
                        const GuestSurface& surface) {
    state.image_bytes.resize(surface.image_size);
    state.memory.read_bytes(surface.image_address, state.image_bytes, 0);
    state.mip_bytes.resize(
        surface.mip_address == 0 ? 0 : surface.mip_size);
    if (!state.mip_bytes.empty()) {
        state.memory.read_bytes(surface.mip_address, state.mip_bytes, 0);
    }
}

// The levels the unit can see, with as many slices as its sampler reads.
uint64_t upload(Gx2RenderBridge::State& state, const NlTextureKey& key,
                const TextureBinding& binding) {
    HostTexture texture;
    std::string error;
    std::vector<NlTextureLevel> levels;
    uint32_t first_level_layers = 1;
    if (!decode_surface(binding.surface, state.image_bytes, state.mip_bytes,
                        texture, error)) {
        state.skip("texture: " + error);
    } else {
        const size_t last = std::min<size_t>(
            texture.levels.size(),
            size_t{binding.first_mip} + std::max(binding.mip_count, 1u));
        for (size_t i = binding.first_mip; i < last; ++i) {
            const HostTextureLevel& level = texture.levels[i];
            const uint32_t layers = layers_to_upload(binding, level);
            const size_t slice_bytes = size_t{level.rows} * level.row_bytes;
            const size_t start = binding.first_slice * slice_bytes;
            if (start + layers * slice_bytes > level.data.size()) {
                break;
            }
            if (levels.empty()) {
                first_level_layers = layers;
            }
            levels.push_back({level.width, level.height,
                              level.data.data() + start,
                              layers * slice_bytes});
        }
    }
    const NlTextureData data{static_cast<uint32_t>(texture.format),
                             levels.data(),
                             static_cast<uint32_t>(levels.size()),
                             first_level_layers};
    return nl_render_upload_texture(state.renderer.get(), &key, &data);
}
}  // namespace

uint64_t render_texture(Gx2RenderBridge::State& state,
                        const TextureBinding& binding) {
    if (!binding.bound || binding.surface.image_address == 0) {
        return 0;
    }
    const NlTextureKey key = texture_key(binding);
    NlTextureAnswer answer = nl_render_find_texture(state.renderer.get(), &key);
    if (answer.state == NeedBytes) {
        try {
            read_texture_bytes(state, binding.surface);
        } catch (const GuestFault&) {
            state.skip("texture: data is not readable");
            return 0;
        }
        answer = nl_render_check_texture(
            state.renderer.get(), &key, state.image_bytes.data(),
            state.image_bytes.size(), state.mip_bytes.data(),
            state.mip_bytes.size());
    }
    return answer.state == NeedData ? upload(state, key, binding)
                                    : answer.handle;
}

NlImage render_image(const GuestSurface& surface, uint32_t mip,
                     uint32_t slice) {
    NlImage image{};
    image.address = surface.image_address;
    image.mip = mip;
    image.slice = slice;
    image.format = surface.description.format;
    image.width = std::max(surface.description.width >> mip, 1u);
    image.height = std::max(surface.description.height >> mip, 1u);
    image.bound = true;
    return image;
}

}  // namespace nwii::runtime
