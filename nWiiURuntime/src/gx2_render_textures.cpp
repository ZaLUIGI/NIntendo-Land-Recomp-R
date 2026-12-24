#include "gx2_render_internal.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
// The renderer reads these numbers, so the orders must not drift.
static_assert(static_cast<int>(LatteSamplerKind::Cube) == 2);
static_assert(static_cast<int>(LatteSamplerKind::CubeArray) == 3);
static_assert(static_cast<int>(LatteSamplerKind::Volume) == 4);
static_assert(static_cast<int>(LatteSamplerKind::Array2D) == 5);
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
                        const NlSurface& surface) {
    state.image_bytes.resize(surface.image_size);
    state.memory.read_bytes(surface.image_address, state.image_bytes, 0);
    state.mip_bytes.resize(
        surface.mip_address == 0 ? 0 : surface.mip_size);
    if (!state.mip_bytes.empty()) {
        state.memory.read_bytes(nl_surface_mip_data(&surface), state.mip_bytes,
                                0);
    }
}

uint64_t decode_texture(Gx2RenderBridge::State& state, const NlTextureKey& key,
                        const NlSurface& surface) {
    NlReason reason{};
    const uint64_t texture = nl_render_decode_texture(
        state.renderer.get(), &key, &surface, state.image_bytes.data(),
        state.image_bytes.size(), state.mip_bytes.data(),
        state.mip_bytes.size(), &reason);
    if (reason.text[0] != '\0') {
        state.skip(std::string{"texture: "} + reason.text);
    }
    return texture;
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
    return answer.state == NeedData
               ? decode_texture(state, key, binding.surface)
               : answer.handle;
}

NlImage render_image(const NlSurface& surface, uint32_t mip,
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
