#include "runtime/latte_shader.h"

#include "nl_shader.h"
#include "runtime/latte_shader_emitter.h"

#include <shaderc/shaderc.hpp>

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdlib>
#include <cstdint>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

namespace nwii::runtime {
namespace {
using latte::Emitter;
using latte::fail;
using latte::hex;
using latte::selected;
using latte::word;

uint32_t components(uint32_t format) {
    switch (format) {
    case 13:
    case 14: return 1;
    case 29:
    case 30: return 2;
    case 47:
    case 48: return 3;
    case 34:
    case 35: return 4;
    default:
        fail("unsupported vertex format " + std::to_string(format));
    }
}

std::string vector_type(uint32_t count) {
    return count == 1 ? "float" : "vec" + std::to_string(count);
}

constexpr const char* kStageLocals =
    "  vec4 R[128]; vec4 PV=vec4(0.0); float PS=0.0; ivec4 AR=ivec4(0);\n"
    "  bool execActive=true, predicateState=false; "
    "bool execStack[16]; int execStackIndex=0;\n";

std::vector<LatteVertexInput>
read_vertex_inputs(std::span<const uint8_t> program) {
    std::array<NlVertexInput, 64> found{};
    NlReason reason{};
    const size_t count =
        nl_fetch_shader_inputs(program.data(), program.size(), found.data(),
                               found.size(), &reason);
    if (count == 0) {
        throw LatteShaderError(reason.text, "fetch");
    }
    std::vector<LatteVertexInput> inputs;
    for (const NlVertexInput& input : std::span{found}.first(count)) {
        inputs.push_back({input.semantic, input.buffer, input.offset,
                          input.data_format, input.num_format,
                          input.is_signed, std::to_array(input.select),
                          input.endian, input.per_instance, input.step_rate});
    }
    return inputs;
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
        fail("invalid vertex endian mode");
    }
}

LatteTranslation translate_latte(const LatteShaderInput& input) {
    LatteTranslation result;
    result.vertex_inputs = read_vertex_inputs(input.fetch_program);
    for (const auto& value : result.vertex_inputs) {
        static_cast<void>(components(value.data_format));
    }
    if (input.vs_regs.size() > 17) {
        const size_t semantic_count =
            std::min<size_t>({input.vs_regs[16], 32,
                              input.vs_regs.size() - 17});
        const auto semantics = input.vs_regs.subspan(17, semantic_count);
        std::erase_if(result.vertex_inputs, [&](const LatteVertexInput& value) {
            return std::none_of(
                semantics.begin(), semantics.end(), [&](uint32_t semantic) {
                    return (semantic & 0xFFu) == value.semantic;
                });
        });
    }

    Emitter vertex_emitter("vertex", input.vs_program);
    std::ostringstream vertex_body;
    vertex_emitter.emit(vertex_body);
    result.vertex_uniform_blocks = vertex_emitter.uniform_blocks();

    std::ostringstream vertex;
    vertex << "#version 450\n";
    for (const auto& value : result.vertex_inputs) {
        vertex << "layout(location=" << value.semantic << ") in "
               << vector_type(components(value.data_format)) << " a"
               << value.semantic << ";\n";
    }
    for (uint32_t location = 0; location < 30; ++location) {
        vertex << "layout(location=" << location << ") out vec4 v"
               << location << ";\n";
    }
    vertex << "layout(std140, set=1, binding=0) uniform VsRegs { "
              "vec4 c[256]; vec4 b["
           << std::max<size_t>(1, result.vertex_uniform_blocks.size())
           << "]; };\n"
              "void main() {\n"
           << kStageLocals;
    vertex << "  for (int i = 0; i < 128; ++i) R[i] = vec4(0.0);\n"
              "  R[0] = vec4(intBitsToFloat(gl_VertexIndex), 0.0, 0.0, "
              "intBitsToFloat(gl_InstanceIndex));\n";
    for (const auto& value : result.vertex_inputs) {
        uint32_t gpr = value.semantic + 1;
        if (input.vs_regs.size() > 17) {
            const size_t semantic_count =
                std::min<size_t>({input.vs_regs[16], 32,
                                  input.vs_regs.size() - 17});
            bool found = false;
            for (size_t index = 0; index < semantic_count; ++index) {
                if ((input.vs_regs[17 + index] & 0xFFu) == value.semantic) {
                    gpr = static_cast<uint32_t>(index + 1);
                    found = true;
                    break;
                }
            }
            if (!found) {
                fail("unmapped vertex semantic " + std::to_string(value.semantic));
            }
        }
        const uint32_t count = components(value.data_format);
        vertex << "  R[" << gpr << "] = vec4(";
        for (uint32_t i = 0; i < 4; ++i) {
            if (i != 0) {
                vertex << ", ";
            }
            vertex << selected("a" + std::to_string(value.semantic),
                               value.dst_sel[i]);
        }
        vertex << ");\n";
        static_cast<void>(count);
    }
    vertex << vertex_body.str();
    if (std::getenv("NWIIU_GPU_DEBUG_SOLID") != nullptr ||
        std::getenv("NWIIU_GPU_DEBUG_VERTEX") != nullptr) {
        vertex << "  const vec2 debugPositions[4] = vec2[4]("
                  "vec2(-1.0,-1.0),vec2(1.0,-1.0),"
                  "vec2(-1.0,1.0),vec2(1.0,1.0));\n"
                  "  gl_Position = vec4(debugPositions[gl_VertexIndex & 3],"
                  "0.0,1.0);\n";
    }
    vertex << "}\n";
    result.vertex_glsl = vertex.str();
    Emitter pixel_emitter("pixel", input.ps_program);
    std::ostringstream pixel_body;
    pixel_emitter.emit(pixel_body);
    result.ps_sampler_slots = pixel_emitter.samplers();
    result.fragment_uniform_blocks = pixel_emitter.uniform_blocks();

    std::ostringstream fragment;
    fragment << "#version 450\n";
    for (uint32_t location = 0; location < 30; ++location) {
        fragment << "layout(location=" << location << ") in vec4 v"
                 << location << ";\n";
    }
    fragment << "layout(location=0) out vec4 outColor0;\n"
                "layout(std140, set=3, binding=0) uniform PsRegs { "
                "vec4 c[256]; vec4 b["
             << std::max<size_t>(1, result.fragment_uniform_blocks.size())
             << "]; };\n";
    for (size_t i = 0; i < result.ps_sampler_slots.size(); ++i) {
        fragment << "layout(set=2, binding=" << i
                 << ") uniform sampler2D tex" << result.ps_sampler_slots[i]
                 << ";\n";
    }
    fragment << "void main() {\n";
    if (std::getenv("NWIIU_GPU_DEBUG_SAMPLE") != nullptr &&
        !result.ps_sampler_slots.empty()) {
        fragment << "  outColor0 = texelFetch(tex"
                 << result.ps_sampler_slots.front() << ", ivec2(0), 0);\n";
    } else {
        fragment << kStageLocals
                 << "  for (int i = 0; i < 128; ++i) R[i] = vec4(0.0);\n";
        for (uint32_t location = 0; location < 30; ++location) {
            fragment << "  R[" << location << "] = v" << location << ";\n";
        }
        fragment << pixel_body.str();
        if (std::getenv("NWIIU_GPU_DEBUG_SOLID") != nullptr ||
            std::getenv("NWIIU_GPU_DEBUG_FRAGMENT") != nullptr) {
            fragment << "  outColor0 = vec4(1.0,0.0,0.0,1.0);\n";
        }
    }
    fragment << "}\n";
    result.fragment_glsl = fragment.str();
    result.vertex_spirv = compile(result.vertex_glsl,
                                  shaderc_glsl_vertex_shader, "Latte vertex");
    result.fragment_spirv = compile(result.fragment_glsl,
                                    shaderc_glsl_fragment_shader, "Latte pixel");
    return result;
}


namespace {
// Positions in the GX2 register blocks.
constexpr size_t kVsOutIdCount = 3;
constexpr size_t kVsOutIdFirst = 4;
constexpr size_t kVsOutIdWords = 10;
constexpr size_t kVsSemanticCount = 16;
constexpr size_t kVsSemanticFirst = 17;
constexpr size_t kPsControl0 = 2;
constexpr size_t kPsControl1 = 3;
constexpr size_t kPsInputFirst = 5;
constexpr size_t kSemanticEntries = 32;
constexpr uint32_t kUnusedSemantic = 0xFF;
constexpr size_t kPsInterpolantCountMask = 0x3F;

uint32_t reg(std::span<const uint32_t> regs, size_t index) {
    return index < regs.size() ? regs[index] : 0;
}

std::vector<LatteVertexSlot> vertex_slots(std::span<const uint32_t> regs) {
    std::vector<LatteVertexSlot> slots;
    const size_t count =
        std::min<size_t>(reg(regs, kVsSemanticCount), kSemanticEntries);
    for (size_t slot = 0; slot < count; ++slot) {
        const uint32_t semantic = reg(regs, kVsSemanticFirst + slot) & 0xFFu;
        if (semantic != kUnusedSemantic) {
            slots.push_back({static_cast<uint32_t>(slot), semantic});
        }
    }
    return slots;
}

// Semantic id of each vertex parameter export, four to a register word.
std::vector<uint32_t> parameter_semantics(std::span<const uint32_t> regs) {
    std::vector<uint32_t> semantics;
    const size_t words =
        std::min<size_t>(reg(regs, kVsOutIdCount), kVsOutIdWords);
    for (size_t index = 0; index < words * 4; ++index) {
        semantics.push_back(
            (reg(regs, kVsOutIdFirst + index / 4) >> (8 * (index % 4))) &
            0xFFu);
    }
    return semantics;
}

std::vector<LattePixelInput> pixel_inputs(std::span<const uint32_t> regs) {
    const uint32_t control0 = reg(regs, kPsControl0);
    const bool has_position = ((control0 >> 8) & 1u) != 0;
    const uint32_t position_index = (control0 >> 10) & 0x1Fu;
    if (((control0 >> 15) & 0xFu) != 0) {
        fail("generated pixel parameter");
    }
    if (((reg(regs, kPsControl1) >> 8) & 1u) != 0) {
        fail("front face input");
    }
    std::vector<LattePixelInput> inputs;
    // The count the hardware reads; the separate count word of the register
    // block is not always set to match it.
    const size_t count = std::min<size_t>(
        reg(regs, kPsControl0) & kPsInterpolantCountMask, kSemanticEntries);
    for (size_t index = 0; index < count; ++index) {
        const uint32_t control = reg(regs, kPsInputFirst + index);
        LattePixelInput input{control & 0xFFu, (control >> 8) & 3u,
                              ((control >> 10) & 1u) != 0,
                              ((control >> 12) & 1u) != 0,
                              ((control >> 11) & 1u) != 0,
                              has_position && index == position_index};
        if (!input.position && input.semantic != kUnusedSemantic &&
            input.semantic >= kSemanticEntries) {
            fail("semantic id out of range");
        }
        inputs.push_back(input);
    }
    return inputs;
}

std::vector<uint32_t> sorted(std::vector<uint32_t> values) {
    std::sort(values.begin(), values.end());
    return values;
}

// Everything a stage binds besides its inputs and outputs: the register
// constants and the stage's own parameters, the samplers and the storage
// buffer of uniform blocks.
void declare_resources(std::ostringstream& glsl, uint32_t uniform_set,
                       const char* uniform_name, const char* draw_name,
                       const char* extra_member, uint32_t resource_set,
                       const char* block_name,
                       const std::vector<LatteSamplerEntry>& samplers,
                       const std::vector<uint32_t>& blocks) {
    glsl << "layout(std140, set=" << uniform_set << ", binding=0) uniform "
         << uniform_name << " { vec4 c[256]; };\n"
         // Apart from the registers, which alone fill the 4 KiB that some
         // graphics APIs allow one uniform buffer.
         << "layout(std140, set=" << uniform_set << ", binding=1) uniform "
         << draw_name << " { ivec4 block_base[4]; " << extra_member
         << "; };\n";
    for (size_t i = 0; i < samplers.size(); ++i) {
        glsl << "layout(set=" << resource_set << ", binding=" << i
             << ") uniform " << latte::sampler_glsl_type(samplers[i].kind)
             << " " << latte::sampler_variable(samplers[i]) << ";\n";
    }
    if (!blocks.empty()) {
        glsl << "layout(std430, set=" << resource_set
             << ", binding=" << samplers.size() << ") readonly buffer "
             << block_name << " { vec4 v[]; };\n";
    }
}

// The alpha test of the output stage, on colour 0; the compare function and
// reference value come from the draw.
constexpr const char* kAlphaTest =
    "  {\n"
    "    float a = outColor0.w;\n"
    "    float r = alpha_test.y;\n"
    "    bool pass = true;\n"
    "    switch (int(alpha_test.x)) {\n"
    "    case 0: pass = false; break;\n"
    "    case 1: pass = a < r; break;\n"
    "    case 2: pass = a == r; break;\n"
    "    case 3: pass = a <= r; break;\n"
    "    case 4: pass = a > r; break;\n"
    "    case 5: pass = a != r; break;\n"
    "    case 6: pass = a >= r; break;\n"
    "    default: break;\n"
    "    }\n"
    "    if (!pass) discard;\n"
    "  }\n";

// A pixel input no vertex output can feed: the hardware supplies its default.
std::string default_input_value(uint32_t selector) {
    static constexpr std::array<const char*, 4> kValues{
        "vec4(0.0, 0.0, 0.0, 0.0)", "vec4(0.0, 0.0, 0.0, 1.0)",
        "vec4(1.0, 1.0, 1.0, 0.0)", "vec4(1.0, 1.0, 1.0, 1.0)"};
    return kValues[selector & 3u];
}
}  // namespace

LatteVertexStage translate_latte_vertex(std::span<const uint32_t> regs,
                                        std::span<const uint8_t> program) {
    LatteVertexStage result;
    result.input_slots = vertex_slots(regs);
    Emitter emitter("vertex", program);
    emitter.use_stage_conventions();
    emitter.link_by_semantic(parameter_semantics(regs));
    std::ostringstream body;
    emitter.emit(body);
    result.output_semantics = sorted(emitter.output_semantics());
    result.samplers = emitter.sampler_entries();
    result.uniform_blocks = emitter.block_ids();
    result.computed_block_index = emitter.computed_block_index();

    std::ostringstream glsl;
    glsl << "#version 450\n";
    for (const auto& slot : result.input_slots) {
        glsl << "layout(location=" << slot.slot << ") in uvec4 a" << slot.slot
             << ";\n";
    }
    for (const uint32_t semantic : result.output_semantics) {
        glsl << "layout(location=" << semantic << ") out vec4 v" << semantic
             << ";\n";
    }
    declare_resources(glsl, 1, "VsRegs", "VsDraw", "vec4 clip_adjust", 0,
                      "VsBlocks", result.samplers, result.uniform_blocks);
    glsl << emitter.helper_functions() << "void main() {\n"
         << kStageLocals
         << "  for (int i = 0; i < 128; ++i) R[i] = vec4(0.0);\n"
            "  R[0] = vec4(intBitsToFloat(gl_VertexIndex), 0.0, 0.0, "
            "intBitsToFloat(gl_InstanceIndex));\n";
    for (const auto& slot : result.input_slots) {
        glsl << "  R[" << slot.slot + 1 << "] = uintBitsToFloat(a" << slot.slot
             << ");\n";
    }
    glsl << body.str()
         << "  gl_Position.z = gl_Position.z * clip_adjust.x + "
            "gl_Position.w * clip_adjust.y;\n"
            "}\n";
    result.glsl = glsl.str();
    result.spirv = compile(result.glsl, shaderc_glsl_vertex_shader,
                           "Latte vertex", true);
    return result;
}

LattePixelStage translate_latte_pixel(std::span<const uint32_t> regs,
                                      std::span<const uint8_t> program) {
    LattePixelStage result;
    result.inputs = pixel_inputs(regs);
    Emitter emitter("pixel", program);
    emitter.use_stage_conventions();
    std::ostringstream body;
    emitter.emit(body);
    result.color_outputs = sorted(emitter.color_outputs());
    result.samplers = emitter.sampler_entries();
    result.uniform_blocks = emitter.block_ids();
    result.computed_block_index = emitter.computed_block_index();

    std::ostringstream glsl;
    glsl << "#version 450\n";
    std::vector<uint32_t> declared;
    for (const auto& input : result.inputs) {
        if (input.position || input.semantic == kUnusedSemantic ||
            std::find(declared.begin(), declared.end(), input.semantic) !=
                declared.end()) {
            continue;
        }
        declared.push_back(input.semantic);
        glsl << "layout(location=" << input.semantic << ") "
             << (input.centroid ? "centroid " : "") << "in "
             << (input.flat ? "flat "
                            : input.linear ? "noperspective " : "")
             << "vec4 v" << input.semantic << ";\n";
    }
    for (const uint32_t target : result.color_outputs) {
        glsl << "layout(location=" << target << ") out vec4 outColor"
             << target << ";\n";
    }
    declare_resources(glsl, 3, "PsRegs", "PsDraw", "vec4 alpha_test", 2,
                      "PsBlocks", result.samplers, result.uniform_blocks);
    glsl << emitter.helper_functions() << "void main() {\n"
         << kStageLocals
         << "  for (int i = 0; i < 128; ++i) R[i] = vec4(0.0);\n";
    for (size_t i = 0; i < result.inputs.size(); ++i) {
        const auto& input = result.inputs[i];
        glsl << "  R[" << i << "] = "
             << (input.position ? std::string{"gl_FragCoord"}
                 : input.semantic == kUnusedSemantic
                     ? default_input_value(input.default_value)
                     : "v" + std::to_string(input.semantic))
             << ";\n";
    }
    glsl << body.str();
    if (std::find(result.color_outputs.begin(), result.color_outputs.end(),
                  0u) != result.color_outputs.end()) {
        glsl << kAlphaTest;
    }
    glsl << "}\n";
    result.glsl = glsl.str();
    result.spirv = compile(result.glsl, shaderc_glsl_fragment_shader,
                           "Latte pixel", true);
    return result;
}

} // namespace nwii::runtime
