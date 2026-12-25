#include "runtime/latte_shader.h"

#include "nl_shader.h"

#include <shaderc/shaderc.hpp>

#include <array>
#include <memory>
#include <string>
#include <vector>

namespace nwii::runtime {
namespace {
struct ResultDeleter {
    void operator()(NlTranslatedStage* stage) const {
        nl_translated_stage_free(stage);
    }
    void operator()(NlTranslatedPair* pair) const {
        nl_translated_pair_free(pair);
    }
};

std::string as_string(NlText text) {
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}

template <typename View> void require_ok(const View& view) {
    if (!view.ok) {
        throw LatteShaderError(as_string(view.reason), as_string(view.place));
    }
}

std::vector<uint32_t> words(const uint32_t* data, size_t count) {
    return {data, data + count};
}

std::vector<LatteUniformBlockRef> block_refs(const NlUniformBlockRef* data,
                                             size_t count) {
    std::vector<LatteUniformBlockRef> refs;
    for (size_t i = 0; i < count; ++i) {
        refs.push_back({data[i].block, data[i].vector});
    }
    return refs;
}

// What both stages have in common.
template <typename Stage>
void take_stage(const NlStageView& view, Stage& result) {
    result.glsl = as_string(view.glsl);
    for (size_t i = 0; i < view.sampler_count; ++i) {
        result.samplers.push_back(
            {view.samplers[i].unit,
             static_cast<LatteSamplerKind>(view.samplers[i].kind)});
    }
    result.uniform_blocks =
        words(view.uniform_blocks, view.uniform_block_count);
    result.computed_block_index = view.computed_block_index;
}

std::vector<uint32_t> compile(const std::string& source,
                              shaderc_shader_kind kind, const char* name,
                              bool optimize = false) {
    shaderc::Compiler compiler;
    shaderc::CompileOptions options;
    options.SetTargetEnvironment(shaderc_target_env_vulkan,
                                 shaderc_env_version_vulkan_1_0);
    options.SetTargetSpirv(shaderc_spirv_version_1_0);
    options.SetWarningsAsErrors();
    if (optimize) {
        options.SetOptimizationLevel(shaderc_optimization_level_performance);
    }
    const auto result = compiler.CompileGlslToSpv(source, kind, name, options);
    if (result.GetCompilationStatus() != shaderc_compilation_status_success) {
        throw LatteShaderError("GLSL compile failed",
                               std::string{name} + ": " +
                                   result.GetErrorMessage() + "\n" + source);
    }
    return {result.cbegin(), result.cend()};
}
} // namespace

uint32_t decode_latte_vertex_word(uint32_t word, uint32_t endian) {
    switch (endian) {
    case 0:
        return ((word & 0x000000FFu) << 24) |
               ((word & 0x0000FF00u) << 8) |
               ((word & 0x00FF0000u) >> 8) |
               ((word & 0xFF000000u) >> 24);
    case 1:
        return (word << 16) | (word >> 16);
    case 2:
        return word;
    default:
        throw LatteShaderError("invalid vertex endian mode", "");
    }
}

LatteTranslation translate_latte(const LatteShaderInput& input) {
    const std::unique_ptr<NlTranslatedPair, ResultDeleter> pair{
        nl_translate_shader_pair(
            input.vs_regs.data(), input.vs_regs.size(),
            input.vs_program.data(), input.vs_program.size(),
            input.ps_program.data(), input.ps_program.size(),
            input.fetch_program.data(), input.fetch_program.size())};
    NlPairView view{};
    nl_translated_pair_view(pair.get(), &view);
    require_ok(view);
    LatteTranslation result;
    result.vertex_glsl = as_string(view.vertex_glsl);
    result.fragment_glsl = as_string(view.fragment_glsl);
    for (size_t i = 0; i < view.vertex_input_count; ++i) {
        const NlVertexInput& from = view.vertex_inputs[i];
        result.vertex_inputs.push_back(
            {from.semantic, from.buffer, from.offset, from.data_format,
             from.num_format, from.is_signed, std::to_array(from.select),
             from.endian, from.per_instance, from.step_rate});
    }
    result.ps_sampler_slots =
        words(view.ps_sampler_slots, view.ps_sampler_slot_count);
    result.vertex_uniform_blocks =
        block_refs(view.vertex_uniform_blocks, view.vertex_uniform_block_count);
    result.fragment_uniform_blocks = block_refs(
        view.fragment_uniform_blocks, view.fragment_uniform_block_count);
    result.vertex_spirv = compile(result.vertex_glsl,
                                  shaderc_glsl_vertex_shader, "Latte vertex");
    result.fragment_spirv = compile(result.fragment_glsl,
                                    shaderc_glsl_fragment_shader, "Latte pixel");
    return result;
}

LatteVertexStage translate_latte_vertex(std::span<const uint32_t> regs,
                                        std::span<const uint8_t> program) {
    const std::unique_ptr<NlTranslatedStage, ResultDeleter> stage{
        nl_translate_vertex_shader(regs.data(), regs.size(), program.data(),
                                   program.size())};
    NlStageView view{};
    nl_translated_stage_view(stage.get(), &view);
    require_ok(view);
    LatteVertexStage result;
    take_stage(view, result);
    for (size_t i = 0; i < view.input_slot_count; ++i) {
        result.input_slots.push_back(
            {view.input_slots[i].slot, view.input_slots[i].semantic});
    }
    result.output_semantics = words(view.outputs, view.output_count);
    result.spirv = compile(result.glsl, shaderc_glsl_vertex_shader,
                           "Latte vertex", true);
    return result;
}

LattePixelStage translate_latte_pixel(std::span<const uint32_t> regs,
                                      std::span<const uint8_t> program) {
    const std::unique_ptr<NlTranslatedStage, ResultDeleter> stage{
        nl_translate_pixel_shader(regs.data(), regs.size(), program.data(),
                                  program.size())};
    NlStageView view{};
    nl_translated_stage_view(stage.get(), &view);
    require_ok(view);
    LattePixelStage result;
    take_stage(view, result);
    for (size_t i = 0; i < view.pixel_input_count; ++i) {
        const NlPixelInput& from = view.pixel_inputs[i];
        result.inputs.push_back({from.semantic, from.default_value, from.flat,
                                 from.linear, from.centroid, from.position});
    }
    result.color_outputs = words(view.outputs, view.output_count);
    result.spirv = compile(result.glsl, shaderc_glsl_fragment_shader,
                           "Latte pixel", true);
    return result;
}
} // namespace nwii::runtime
