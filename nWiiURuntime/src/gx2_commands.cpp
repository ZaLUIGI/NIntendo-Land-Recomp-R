#include "runtime/gx2_commands.h"

#include "runtime/cafe_runtime.h"
#include "runtime/gx2_runtime.h"

#include <algorithm>
#include <array>
#include <utility>

namespace nwii::runtime {
namespace {
constexpr uint32_t kColorBufferSize = 0x9C;
constexpr uint32_t kDepthBufferSize = 0xAC;
constexpr uint32_t kTextureSize = 0x9C;
constexpr uint32_t kSamplerSize = 0x0C;

constexpr std::array kImmediatePrefixes{
    std::string_view{"GX2Init"}, std::string_view{"GX2Get"},
    std::string_view{"GX2Calc"}, std::string_view{"GX2TempGet"},
    std::string_view{"GX2GPUTimeToCPUTime"}};

constexpr std::array kStructSizes{
    std::pair{std::string_view{"GX2SetPixelTexture"}, kTextureSize},
    std::pair{std::string_view{"GX2SetVertexTexture"}, kTextureSize},
    std::pair{std::string_view{"GX2SetGeometryTexture"}, kTextureSize},
    std::pair{std::string_view{"GX2SetPixelSampler"}, kSamplerSize},
    std::pair{std::string_view{"GX2SetVertexSampler"}, kSamplerSize},
    std::pair{std::string_view{"GX2SetGeometrySampler"}, kSamplerSize},
    std::pair{std::string_view{"GX2SetColorBuffer"}, kColorBufferSize},
    std::pair{std::string_view{"GX2SetColorBufferRegs"}, kColorBufferSize},
    std::pair{std::string_view{"GX2SetDepthBuffer"}, kDepthBufferSize},
    std::pair{std::string_view{"GX2SetAlphaTestReg"}, 0x08u},
    std::pair{std::string_view{"GX2SetBlendConstantColorReg"}, 0x10u},
    std::pair{std::string_view{"GX2SetBlendControlReg"}, 0x08u},
    std::pair{std::string_view{"GX2SetColorControlReg"}, 0x04u},
    std::pair{std::string_view{"GX2SetDepthStencilControlReg"}, 0x04u},
    std::pair{std::string_view{"GX2SetPolygonControlReg"}, 0x04u},
    std::pair{std::string_view{"GX2SetPolygonOffsetReg"}, 0x14u}};

constexpr uint32_t bits(uint32_t value, uint32_t first, uint32_t count) {
    return (value >> first) & ((1u << count) - 1);
}

template <uint32_t Count>
std::array<uint32_t, Count> read_struct(const GuestMemory& memory,
                                        const CPUContext& cpu) {
    memory.validate_range(cpu.gpr[3], Count * sizeof(uint32_t), cpu.pc,
                          MemoryAccess::read);
    std::array<uint32_t, Count> words;
    for (uint32_t index = 0; index < Count; ++index) {
        words[index] = memory.read32(cpu.gpr[3] + index * 4, cpu.pc);
    }
    return words;
}

std::array<uint32_t, 8> decode_blend_control(uint32_t target, uint32_t value) {
    return {target,
            bits(value, 0, 5),
            bits(value, 8, 5),
            bits(value, 5, 3),
            bits(value, 29, 1),
            bits(value, 16, 5),
            bits(value, 24, 5),
            bits(value, 21, 3)};
}

std::array<uint32_t, 4> decode_color_control(uint32_t value) {
    const bool colors_enabled = bits(value, 4, 3) != 1;
    return {bits(value, 16, 8), bits(value, 8, 8), bits(value, 1, 1),
            colors_enabled ? 1u : 0u};
}

std::array<uint32_t, 13> decode_depth_control(uint32_t value) {
    return {bits(value, 1, 1),  bits(value, 2, 1),  bits(value, 4, 3),
            bits(value, 0, 1),  bits(value, 7, 1),  bits(value, 8, 3),
            bits(value, 14, 3), bits(value, 17, 3), bits(value, 11, 3),
            bits(value, 20, 3), bits(value, 26, 3), bits(value, 29, 3),
            bits(value, 23, 3)};
}

std::array<uint32_t, 9> decode_polygon_control(uint32_t value) {
    return {bits(value, 2, 1),  bits(value, 0, 1), bits(value, 1, 1),
            bits(value, 3, 2),  bits(value, 5, 3), bits(value, 8, 3),
            bits(value, 11, 1), bits(value, 12, 1), bits(value, 13, 1)};
}
} // namespace

bool is_gx2_gpu_command(std::string_view symbol) {
    return std::none_of(kImmediatePrefixes.begin(), kImmediatePrefixes.end(),
                        [symbol](std::string_view prefix) {
                            return symbol.substr(0, prefix.size()) == prefix;
                        }) &&
           symbol != "GX2BeginDisplayListEx" && symbol != "GX2EndDisplayList";
}

uint32_t gx2_command_struct_size(std::string_view symbol) {
    for (const auto& [name, size] : kStructSizes) {
        if (name == symbol) {
            return size;
        }
    }
    return 0;
}

// These take the GPU register values the matching call would compute.
void Gx2Runtime::register_register_setters(CafeRuntime& runtime) {
    runtime.register_handler(
        "gx2", "GX2SetAlphaTestReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const auto [control, reference] = read_struct<2>(memory, cpu);
            state_.alpha_test = {
                true, {bits(control, 3, 1), bits(control, 0, 3), reference}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetBlendConstantColorReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.blend_constant = {true, read_struct<4>(memory, cpu)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetBlendControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const auto [target, value] = read_struct<2>(memory, cpu);
            if (target >= state_.blend_controls.size()) {
                throw GuestFault("invalid GX2 render target", cpu.gpr[3], 4,
                                 cpu.pc, MemoryAccess::read);
            }
            state_.blend_controls[target] = {
                true, decode_blend_control(target, value)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetColorControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.color_control = {
                true, decode_color_control(read_struct<1>(memory, cpu)[0])};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDepthStencilControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.depth_stencil = {
                true, decode_depth_control(read_struct<1>(memory, cpu)[0])};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPolygonControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.polygon_control = {
                true, decode_polygon_control(read_struct<1>(memory, cpu)[0])};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPolygonOffsetReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.polygon_offset = {true, read_struct<5>(memory, cpu)};
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
