#include "runtime/gx2_draw_description.h"

#include <bit>
#include <cmath>

namespace nwii::runtime {
namespace {
// Argument positions of the GX2 calls as Gx2State records them.
enum DepthStencilArg {
    kDepthTest, kDepthWrite, kDepthCompare, kStencilTest, kBackStencil,
    kFrontCompare, kFrontPass, kFrontDepthFail, kFrontFail,
    kBackCompare, kBackPass, kBackDepthFail, kBackFail,
};
enum StencilMaskArg {
    kFrontCompareMask, kFrontWriteMask, kFrontReference,
    kBackCompareMask, kBackWriteMask, kBackReference,
};
enum PolygonArg {
    kFrontFace, kCullFront, kCullBack, kPolygonModeEnable, kFrontPolygonMode,
    kBackPolygonMode, kFrontOffset, kBackOffset,
};
enum ColorControlArg {
    kLogicOp, kBlendMask, kMultiwrite, kColorWriteEnable,
};
enum BlendArg {
    kBlendTarget, kColorSource, kColorDestination, kColorOp, kSeparateAlpha,
    kAlphaSource, kAlphaDestination, kAlphaOp,
};

// View fields after the GX2Surface in GX2ColorBuffer and GX2DepthBuffer.
constexpr uint32_t kTargetViewMipOffset = 0x74;
constexpr uint32_t kTargetFirstSliceOffset = 0x78;
constexpr uint32_t kTargetSliceCountOffset = 0x7C;

constexpr uint32_t kMaxTargetSide = 16384;
constexpr uint32_t kAllChannels = 0xF;
constexpr uint32_t kFullStencilMask = 0xFF;

CompareOp compare_op(uint32_t value) {
    return static_cast<CompareOp>(value & 7);
}

StencilOp stencil_op(uint32_t value) {
    return static_cast<StencilOp>(value & 7);
}

void describe_depth_stencil(const Gx2State& state, DrawDescription& out) {
    PipelineState& pipeline = out.pipeline;
    // Without a call the registers hold GX2's defaults.
    std::array<uint32_t, 13> args{1, 1, 1, 0, 0, 7, 2, 2, 2, 7, 2, 2, 2};
    if (state.depth_stencil.valid) {
        args = state.depth_stencil.args;
    }
    if (args[kDepthTest] != 0) {
        pipeline.depth_test = true;
        pipeline.depth_write = args[kDepthWrite] != 0;
        pipeline.depth_compare = compare_op(args[kDepthCompare]);
    }
    if (args[kStencilTest] == 0) {
        return;
    }
    std::array<uint32_t, 6> masks{kFullStencilMask, kFullStencilMask, 1,
                                  kFullStencilMask, kFullStencilMask, 1};
    if (state.stencil_mask.valid) {
        masks = state.stencil_mask.args;
    }
    pipeline.stencil_test = true;
    pipeline.stencil_front = {
        compare_op(args[kFrontCompare]), stencil_op(args[kFrontPass]),
        stencil_op(args[kFrontDepthFail]), stencil_op(args[kFrontFail]),
        static_cast<uint8_t>(masks[kFrontCompareMask]),
        static_cast<uint8_t>(masks[kFrontWriteMask])};
    out.stencil_reference_front =
        static_cast<uint8_t>(masks[kFrontReference]);
    if (args[kBackStencil] == 0) {
        pipeline.stencil_back = pipeline.stencil_front;
        out.stencil_reference_back = out.stencil_reference_front;
        return;
    }
    pipeline.stencil_back = {
        compare_op(args[kBackCompare]), stencil_op(args[kBackPass]),
        stencil_op(args[kBackDepthFail]), stencil_op(args[kBackFail]),
        static_cast<uint8_t>(masks[kBackCompareMask]),
        static_cast<uint8_t>(masks[kBackWriteMask])};
    out.stencil_reference_back = static_cast<uint8_t>(masks[kBackReference]);
}

DepthBias describe_depth_bias(const Gx2State& state, bool back) {
    // The scale register counts sixteenths of a pixel.
    constexpr float kScalePerPixel = 16.0f;
    const auto& offset = state.polygon_offset.args;
    const auto value = [&offset](size_t index) {
        return std::bit_cast<float>(offset[index]);
    };
    const size_t face = back ? 2 : 0;
    return {value(face + 1), value(face) / kScalePerPixel, value(4)};
}

void describe_polygons(const Gx2State& state, PipelineState& pipeline) {
    if (!state.polygon_control.valid) {
        return;
    }
    const auto& args = state.polygon_control.args;
    pipeline.front_face = args[kFrontFace] != 0 ? FrontFace::Clockwise
                                                : FrontFace::CounterClockwise;
    const bool front = args[kCullFront] != 0;
    const bool back = args[kCullBack] != 0;
    pipeline.cull = front && back ? CullMode::FrontAndBack
                    : front       ? CullMode::Front
                    : back        ? CullMode::Back
                                  : CullMode::None;
    if (args[kPolygonModeEnable] != 0) {
        // PC APIs have one fill mode, so take it from a face that survives.
        const uint32_t mode =
            args[front ? kBackPolygonMode : kFrontPolygonMode];
        pipeline.fill = mode == 0   ? FillMode::Point
                        : mode == 1 ? FillMode::Line
                                    : FillMode::Fill;
    }
    // One bias serves both faces, so it also comes from a face that survives.
    if (args[front ? kBackOffset : kFrontOffset] != 0) {
        pipeline.depth_bias = describe_depth_bias(state, front);
    }
}

bool describe_blend(const std::array<uint32_t, 8>& args, BlendState& blend,
                    std::string& error) {
    const auto factor_ok = [](uint32_t value) {
        return value <=
               static_cast<uint32_t>(BlendFactor::InvConstantAlpha);
    };
    const auto op_ok = [](uint32_t value) {
        return value <= static_cast<uint32_t>(BlendOp::ReverseSubtract);
    };
    const bool separate = args[kSeparateAlpha] != 0;
    const uint32_t alpha_source = args[separate ? kAlphaSource : kColorSource];
    const uint32_t alpha_destination =
        args[separate ? kAlphaDestination : kColorDestination];
    const uint32_t alpha_op = args[separate ? kAlphaOp : kColorOp];
    if (!factor_ok(args[kColorSource]) ||
        !factor_ok(args[kColorDestination]) || !factor_ok(alpha_source) ||
        !factor_ok(alpha_destination) || !op_ok(args[kColorOp]) ||
        !op_ok(alpha_op)) {
        error = "invalid blend control";
        return false;
    }
    blend = {true,
             static_cast<BlendFactor>(args[kColorSource]),
             static_cast<BlendFactor>(args[kColorDestination]),
             static_cast<BlendOp>(args[kColorOp]),
             static_cast<BlendFactor>(alpha_source),
             static_cast<BlendFactor>(alpha_destination),
             static_cast<BlendOp>(alpha_op)};
    return true;
}

bool describe_target(const GuestMemory& memory, uint32_t address,
                     RenderTargetView& view, std::string& error) {
    if (!read_guest_surface(memory, address, view.surface, error)) {
        return false;
    }
    try {
        view.mip = memory.read32(address + kTargetViewMipOffset, 0);
        view.first_slice =
            memory.read32(address + kTargetFirstSliceOffset, 0);
        view.slice_count =
            memory.read32(address + kTargetSliceCountOffset, 0);
    } catch (const GuestFault&) {
        error = "render target view is not readable";
        return false;
    }
    const auto& surface = view.surface.description;
    const uint32_t mips = surface.mip_levels == 0 ? 1 : surface.mip_levels;
    const uint32_t slices = surface.depth == 0 ? 1 : surface.depth;
    if (view.mip >= mips || view.slice_count == 0 ||
        view.first_slice >= slices ||
        view.slice_count > slices - view.first_slice) {
        error = "render target view is outside its surface";
        return false;
    }
    view.bound = true;
    view.address = address;
    return true;
}

bool describe_color_targets(const Gx2State& state, const GuestMemory& memory,
                            DrawDescription& out, std::string& error) {
    std::array<uint32_t, 4> control{kLogicOpCopy, 0, 0, 1};
    if (state.color_control.valid) {
        control = state.color_control.args;
    }
    PipelineState& pipeline = out.pipeline;
    pipeline.logic_op = static_cast<uint8_t>(control[kLogicOp]);
    pipeline.logic_op_enabled = pipeline.logic_op != kLogicOpCopy;
    pipeline.multiwrite = control[kMultiwrite] != 0;
    for (uint32_t index = 0; index < kColorTargetCount; ++index) {
        if (!state.color_buffers[index].valid) {
            continue;
        }
        const uint32_t channels =
            state.target_channel_masks.valid
                ? state.target_channel_masks.args[index]
                : kAllChannels;
        const auto write_mask = static_cast<uint8_t>(
            control[kColorWriteEnable] != 0 ? channels & kAllChannels : 0);
        // A target nothing can be written to may be a stale binding.
        if (write_mask == 0) {
            continue;
        }
        RenderTargetView& view = out.color_targets[index];
        if (!describe_target(memory, state.color_buffers[index].args[0], view,
                             error)) {
            error = "colour target " + std::to_string(index) + ": " + error;
            return false;
        }
        ColorTargetState& target = pipeline.color[index];
        target.bound = true;
        target.format = view.surface.description.format;
        target.aa = view.surface.description.aa;
        target.write_mask = write_mask;
        if ((control[kBlendMask] >> index & 1) == 0) {
            continue;
        }
        const auto& blend = state.blend_controls[index];
        // Source alpha over, what GX2 starts with.
        std::array<uint32_t, 8> args{index, 4, 5, 0, 1, 4, 5, 0};
        if (blend.valid) {
            args = blend.args;
        }
        if (!describe_blend(args, target.blend, error)) {
            return false;
        }
    }
    return true;
}

bool describe_viewport(const Gx2State& state, DrawDescription& out,
                       std::string& error) {
    if (!state.viewport.valid) {
        error = "no viewport is set";
        return false;
    }
    std::array<float, 6> values{};
    for (size_t i = 0; i < values.size(); ++i) {
        values[i] = std::bit_cast<float>(state.viewport.args[i]);
        if (!std::isfinite(values[i])) {
            error = "viewport is not finite";
            return false;
        }
    }
    out.viewport = {values[0], values[1], values[2],
                    values[3], values[4], values[5]};
    out.scissor = {0, 0, kMaxTargetSide, kMaxTargetSide};
    if (state.scissor.valid) {
        const auto& args = state.scissor.args;
        out.scissor = {args[0], args[1], args[2], args[3]};
    }
    return true;
}

void describe_constants(const Gx2State& state, DrawDescription& out) {
    if (state.blend_constant.valid) {
        for (size_t i = 0; i < out.blend_constant.size(); ++i) {
            out.blend_constant[i] =
                std::bit_cast<float>(state.blend_constant.args[i]);
        }
    }
    // {enable, function, reference}
    if (state.alpha_test.valid && state.alpha_test.args[0] != 0) {
        out.alpha_test = {compare_op(state.alpha_test.args[1]),
                          std::bit_cast<float>(state.alpha_test.args[2])};
    }
    // GX2 clips depth to -w..w unless told otherwise, PC APIs to 0..w.
    out.clip_adjust = {0.5f, 0.5f};
    out.vertex_shader_address = state.vertex_shader_address;
    out.pixel_shader_address = state.pixel_shader_address;
    out.fetch_shader_address = state.fetch_shader_address;
    out.attribute_buffers = state.attribute_buffers;
    out.vertex_constants = state.vertex_uniform_registers;
    out.pixel_constants = state.pixel_uniform_registers;
    out.vertex_texture_addresses = state.vertex_texture_addresses;
    out.pixel_texture_addresses = state.pixel_texture_addresses;
    out.vertex_sampler_addresses = state.vertex_sampler_addresses;
    out.pixel_sampler_addresses = state.pixel_sampler_addresses;
    out.vertex_uniform_blocks = state.vertex_uniform_blocks;
    out.pixel_uniform_blocks = state.pixel_uniform_blocks;
}
}  // namespace

bool describe_draw(const Gx2State& state, const GuestMemory& memory,
                   DrawDescription& description, std::string& error) {
    if (!state.last_draw.valid) {
        error = "no draw is recorded";
        return false;
    }
    if (state.vertex_shader_address == 0) {
        error = "no vertex shader is set";
        return false;
    }
    DrawDescription result;
    const uint32_t restart = state.primitive_restart_index.valid
                                 ? state.primitive_restart_index.args[0]
                                 : 0xFFFFFFFFu;
    if (!build_host_indices(memory, state.last_draw, restart, result.indices,
                            error)) {
        return false;
    }
    result.pipeline.topology = result.indices.topology;
    result.instance_count = state.last_draw.instances;
    describe_depth_stencil(state, result);
    describe_polygons(state, result.pipeline);
    if (!describe_color_targets(state, memory, result, error) ||
        !describe_viewport(state, result, error)) {
        return false;
    }
    const bool uses_depth =
        result.pipeline.depth_test || result.pipeline.stencil_test;
    if (uses_depth && state.depth_buffer_address != 0) {
        if (!describe_target(memory, state.depth_buffer_address,
                             result.depth_target, error)) {
            error = "depth target: " + error;
            return false;
        }
        result.pipeline.depth_bound = true;
        result.pipeline.depth_format =
            result.depth_target.surface.description.format;
        result.pipeline.depth_aa = result.depth_target.surface.description.aa;
    }
    describe_constants(state, result);
    description = std::move(result);
    return true;
}

}  // namespace nwii::runtime
