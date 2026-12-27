#include "runtime/gx2_commands.h"

#include "nl_gx2.h"
#include "runtime/cafe_runtime.h"
#include "runtime/gx2_runtime.h"

#include <array>

namespace nwii::runtime {
namespace {
NlText as_text(std::string_view value) {
    return {reinterpret_cast<const uint8_t*>(value.data()), value.size()};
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
} // namespace

bool is_gx2_gpu_command(std::string_view symbol) {
    return nl_gx2_is_gpu_command(as_text(symbol));
}

uint32_t gx2_command_struct_size(std::string_view symbol) {
    return nl_gx2_command_struct_size(as_text(symbol));
}

// These take the GPU register values the matching call would compute.
void Gx2Runtime::register_register_setters(CafeRuntime& runtime) {
    runtime.register_handler(
        "gx2", "GX2SetAlphaTestReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const auto [control, reference] = read_struct<2>(memory, cpu);
            std::array<uint32_t, 3> out{};
            nl_gx2_decode_alpha_test_reg(control, reference, out.data());
            state_.alpha_test = {true, out};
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
            std::array<uint32_t, 8> out{};
            nl_gx2_decode_blend_control_reg(target, value, out.data());
            state_.blend_controls[target] = {true, out};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetColorControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            std::array<uint32_t, 4> out{};
            nl_gx2_decode_color_control_reg(read_struct<1>(memory, cpu)[0],
                                            out.data());
            state_.color_control = {true, out};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDepthStencilControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            std::array<uint32_t, 13> out{};
            nl_gx2_decode_depth_control_reg(read_struct<1>(memory, cpu)[0],
                                            out.data());
            state_.depth_stencil = {true, out};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPolygonControlReg",
        [this](CPUContext& cpu, GuestMemory& memory) {
            std::array<uint32_t, 9> out{};
            nl_gx2_decode_polygon_control_reg(read_struct<1>(memory, cpu)[0],
                                              out.data());
            state_.polygon_control = {true, out};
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
