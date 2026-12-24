#pragma once

// What the parts of the render bridge share.

#include "nl_draw.h"
#include "nl_render.h"
#include "runtime/gx2_render_bridge.h"
#include "runtime/gx2_runtime.h"
#include "runtime/gx2_shader_lookup.h"
#include "runtime/guest_surface.h"
#include "runtime/latte_shader_pack.h"
#include "runtime/memory.h"

#include <array>
#include <chrono>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace nwii::runtime {
class CafeRuntime;

struct RendererDeleter {
    void operator()(Renderer* renderer) const { nl_render_destroy(renderer); }
};

struct DrawerDeleter {
    void operator()(Drawer* drawer) const { nl_drawer_destroy(drawer); }
};

// Why the renderer refused a call.
struct RenderError {
    std::array<uint8_t, 256> text{};
    uint8_t* data() { return text.data(); }
    size_t size() const { return text.size(); }
    std::string str() const {
        return reinterpret_cast<const char*>(text.data());
    }
};

// A shader found by the address of its guest structure, checked again once a
// frame.
struct CachedShader {
    uint64_t frame{};
    LatteProgramId id{};
    std::optional<LatteVertexShaderView> vertex;
    std::optional<LattePixelShaderView> pixel;
};

struct Gx2RenderBridge::State {
    GuestMemory& memory;
    Gx2Runtime& gx2;
    CafeRuntime& cafe;
    LatteShaderPack pack{};
    std::unique_ptr<Renderer, RendererDeleter> renderer{};
    std::unique_ptr<Drawer, DrawerDeleter> drawer{nl_drawer_create()};
    std::map<std::pair<uint32_t, uint8_t>, CachedShader> shaders{};
    uint64_t frame{1};
    uint64_t draws{};
    uint64_t drawn{};
    bool sound{};
    std::chrono::steady_clock::time_point sound_time{};
    std::map<std::string, uint64_t> skipped{};

    void skip(std::string_view reason) { ++skipped[std::string(reason)]; }
};

// The texture that shows a level and slice of a surface; 0 when there is none
// to be had.
uint64_t render_texture(Gx2RenderBridge::State& state,
                        const NlSurface& surface, uint32_t mip,
                        uint32_t slice);

void render_draw(Gx2RenderBridge::State& state, const Gx2State& gx2);

}  // namespace nwii::runtime
