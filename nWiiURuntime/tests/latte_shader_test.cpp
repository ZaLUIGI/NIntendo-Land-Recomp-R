#include <array>
#include "runtime/latte_shader.h"
#include "test_support.h"

#include <cstdint>
#include <vector>

namespace {
using nwii::runtime::LatteShaderError;
using nwii::runtime::LatteUniformBlockRef;
using nwii::runtime::LatteShaderInput;
using nwii::runtime::translate_latte;
using nwii::runtime::translate_latte_pixel;
using nwii::runtime::translate_latte_vertex;

void put_word(std::vector<uint8_t>& bytes, size_t offset, uint32_t value) {
    bytes[offset + 0] = static_cast<uint8_t>(value);
    bytes[offset + 1] = static_cast<uint8_t>(value >> 8);
    bytes[offset + 2] = static_cast<uint8_t>(value >> 16);
    bytes[offset + 3] = static_cast<uint8_t>(value >> 24);
}

uint32_t cf_normal(uint32_t address, uint32_t opcode, uint32_t count,
                   bool end = false) {
    return (opcode << 23) | ((count - 1) << 10) |
           (static_cast<uint32_t>(end) << 21) | 0x80000000u;
}

uint32_t cf_export(uint32_t gpr, uint32_t type, uint32_t base) {
    return base | (type << 13) | (gpr << 15);
}

uint32_t cf_export_word(bool end) {
    return (0x28u << 23) | (1u << 28) |
           (static_cast<uint32_t>(end) << 21) | 0x80000000u |
           (0u << 0) | (1u << 3) | (2u << 6) | (3u << 9);
}

uint32_t alu_mov_word0(uint32_t source, uint32_t channel, bool last) {
    return source | (channel << 10) | (static_cast<uint32_t>(last) << 31);
}

uint32_t alu_mov_word1(uint32_t destination, uint32_t channel) {
    return (0x19u << 7) | (1u << 4) | (destination << 21) |
           (channel << 29);
}

uint32_t alu_dot_word0(uint32_t channel, bool last) {
    return 1u | (channel << 10) | (256u << 13) | (channel << 23) |
           (static_cast<uint32_t>(last) << 31);
}

uint32_t alu_dot_word1(uint32_t channel, bool write) {
    return (0x50u << 7) | (static_cast<uint32_t>(write) << 4) |
           (channel << 29);
}

std::vector<uint8_t> dot_vertex_program() {
    std::vector<uint8_t> bytes(112);
    put_word(bytes, 0, 3);
    put_word(bytes, 4, (8u << 26) | ((11u - 1) << 18) | 0x80000000u);
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(true));

    put_word(bytes, 24, alu_mov_word0(253, 0, true));
    put_word(bytes, 28, alu_mov_word1(1, 0));
    put_word(bytes, 32, 0x3F800000u);
    for (uint32_t channel = 0; channel < 4; ++channel) {
        put_word(bytes, 40 + channel * 8,
                 alu_dot_word0(channel, channel == 3));
        put_word(bytes, 44 + channel * 8,
                 alu_dot_word1(channel, channel == 0));
    }
    for (uint32_t channel = 0; channel < 4; ++channel) {
        put_word(bytes, 72 + channel * 8,
                 alu_dot_word0(channel, false));
        put_word(bytes, 76 + channel * 8,
                 alu_dot_word1(channel, channel == 1));
    }
    put_word(bytes, 104, alu_mov_word0(1, 0, true));
    put_word(bytes, 108, alu_mov_word1(0, 0));
    return bytes;
}

std::vector<uint8_t> vertex_program() {
    std::vector<uint8_t> bytes(48);
    put_word(bytes, 0, 0);
    put_word(bytes, 4, cf_normal(0, 0x13, 1));
    put_word(bytes, 8, 4);
    put_word(bytes, 12, (8u << 26) | ((2u - 1) << 18) | 0x80000000u);
    put_word(bytes, 16, cf_export(0, 1, 60));
    put_word(bytes, 20, cf_export_word(false));
    put_word(bytes, 24, cf_export(1, 2, 0));
    put_word(bytes, 28, cf_export_word(true));
    put_word(bytes, 32, alu_mov_word0(1, 0, false));
    put_word(bytes, 36, alu_mov_word1(0, 0));
    put_word(bytes, 40, alu_mov_word0(1, 1, true));
    put_word(bytes, 44, alu_mov_word1(0, 1));
    return bytes;
}

std::vector<uint8_t> nop_vertex_program() {
    std::vector<uint8_t> bytes(32);
    put_word(bytes, 0, 3);
    put_word(bytes, 4, (8u << 26) | 0x80000000u);
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(false));
    put_word(bytes, 16, 0);
    put_word(bytes, 20, cf_normal(0, 0, 1, true));
    put_word(bytes, 24, 0x80000000u);
    put_word(bytes, 28, 0x00000D00u);
    return bytes;
}

std::vector<uint8_t> arithmetic_vertex_program() {
    std::vector<uint8_t> bytes(64);
    put_word(bytes, 0, 4);
    put_word(bytes, 4,
             (8u << 26) | ((4u - 1) << 18) | 0x80000000u);
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(true));

    auto op2_word0 = [](uint32_t channel, bool last) {
        return 1u | (channel << 10) | (256u << 13) |
               (channel << 23) | (static_cast<uint32_t>(last) << 31);
    };
    auto op2_word1 = [](uint32_t opcode, uint32_t channel) {
        return (opcode << 7) | (1u << 4) | (channel << 29);
    };
    put_word(bytes, 32, op2_word0(0, false));
    put_word(bytes, 36, op2_word1(0x00, 0));
    put_word(bytes, 40, op2_word0(1, false));
    put_word(bytes, 44, op2_word1(0x01, 1));
    put_word(bytes, 48, op2_word0(2, false));
    put_word(bytes, 52, op2_word1(0x09, 2));
    put_word(bytes, 56, op2_word0(3, true));
    put_word(bytes, 60,
             249u | (0x10u << 13) | (1u << 4) | (3u << 29));
    return bytes;
}
std::vector<uint8_t> integer_vertex_program() {
    std::vector<uint8_t> bytes(56);
    put_word(bytes, 0, 4);
    put_word(bytes, 4,
             (8u << 26) | ((3u - 1) << 18) | 0x80000000u);
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(true));

    auto op_word0 = [](uint32_t channel, bool last) {
        return 1u | (channel << 10) | (256u << 13) |
               (channel << 23) | (static_cast<uint32_t>(last) << 31);
    };
    put_word(bytes, 32, op_word0(0, false));
    put_word(bytes, 36, (0x34u << 7) | (1u << 4));
    put_word(bytes, 40, op_word0(1, false));
    put_word(bytes, 44, (0x3Au << 7) | (1u << 4) | (1u << 29));
    put_word(bytes, 48, op_word0(2, true));
    put_word(bytes, 52,
             1u | (2u << 10) | (0x1Cu << 13) | (2u << 29));
    return bytes;
}
std::vector<uint8_t> dependent_group_vertex_program() {
    std::vector<uint8_t> bytes(32);
    put_word(bytes, 0, 2);
    put_word(bytes, 4, (8u << 26) | ((2u - 1) << 18) | 0x80000000u);
    put_word(bytes, 8, cf_export(2, 1, 60));
    put_word(bytes, 12, cf_export_word(true));
    put_word(bytes, 16, alu_mov_word0(249, 0, false));
    put_word(bytes, 20, alu_mov_word1(1, 0));
    put_word(bytes, 24, alu_mov_word0(1, 0, true));
    put_word(bytes, 28, alu_mov_word1(2, 1));
    return bytes;
}

std::vector<uint8_t> conversion_vertex_program() {
    std::vector<uint8_t> bytes(24);
    put_word(bytes, 0, 2);
    put_word(bytes, 4, (8u << 26) | 0x80000000u);
    put_word(bytes, 8, cf_export(1, 1, 60));
    put_word(bytes, 12, cf_export_word(true));
    put_word(bytes, 16, alu_mov_word0(1, 0, true));
    put_word(bytes, 20, (0x6Cu << 7) | (1u << 4));
    return bytes;
}
std::vector<uint8_t> uniform_block_vertex_program() {
    std::vector<uint8_t> bytes(24);
    put_word(bytes, 0, 2 | (3u << 22));
    put_word(bytes, 4, (8u << 26) | (2u << 2) | 0x80000000u);
    put_word(bytes, 8, cf_export(1, 1, 60));
    put_word(bytes, 12, cf_export_word(true));
    put_word(bytes, 16, alu_mov_word0(128, 0, true));
    put_word(bytes, 20, alu_mov_word1(1, 0));
    return bytes;
}


std::vector<uint8_t> control_flow_vertex_program() {
    std::vector<uint8_t> bytes(40);
    put_word(bytes, 0, 4);
    put_word(bytes, 4, (9u << 26) | 0x80000000u);
    put_word(bytes, 8, 0);
    put_word(bytes, 12, cf_normal(0, 0x0D, 1));
    put_word(bytes, 16, 0);
    put_word(bytes, 20, cf_normal(0, 0x0E, 1) | 1u);
    put_word(bytes, 24, cf_export(0, 1, 60));
    put_word(bytes, 28, cf_export_word(true));
    put_word(bytes, 32, 248u | (1u << 13) | 0x80000000u);
    put_word(bytes, 36, (0x45u << 7) | (1u << 2) | (1u << 3));
    return bytes;
}




std::vector<uint8_t> pixel_program() {
    std::vector<uint8_t> bytes(32);
    put_word(bytes, 0, 2);
    put_word(bytes, 4, cf_normal(2, 1, 1));
    put_word(bytes, 8, cf_export(0, 0, 0));
    put_word(bytes, 12, cf_export_word(true));
    put_word(bytes, 16, 0x10u);
    put_word(bytes, 20, 0xF00D1000u);
    put_word(bytes, 24, 0x10800000u);
    return bytes;
}

std::vector<uint8_t> fetch4_pixel_program() {
    auto bytes = pixel_program();
    put_word(bytes, 16, 0x0Fu);
    return bytes;
}

std::vector<uint8_t> fetch_program() {
    std::vector<uint8_t> bytes(32);
    put_word(bytes, 0, 2);
    put_word(bytes, 4, cf_normal(2, 3, 1));
    put_word(bytes, 8, 0);
    put_word(bytes, 12, cf_normal(0, 0x14, 1));
    put_word(bytes, 16, 0x1C00A001u);
    put_word(bytes, 20, 0x27961000u);
    put_word(bytes, 24, 0x000A0000u);
    return bytes;
}

void test_reached_mov_sample_pipeline_translates_to_spirv() {
    const auto vs = vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});

    test::require(result.vertex_inputs.size() == 1 &&
                      result.vertex_inputs[0].semantic == 0 &&
                      result.vertex_inputs[0].buffer == 0 &&
                      result.vertex_inputs[0].data_format == 30,
                  "fetch semantic becomes one float2 vertex input");
    test::require(result.ps_sampler_slots == std::vector<uint32_t>{0},
                  "sample records pixel texture slot zero");
    test::require(result.vertex_glsl.find("layout(location=0) in vec2 a0") !=
                          std::string::npos &&
                      result.vertex_glsl.find(
                          "R[0] = vec4(intBitsToFloat(gl_VertexIndex)") !=
                          std::string::npos &&
                      result.vertex_glsl.find("gl_Position") !=
                          std::string::npos,
                  "vertex GLSL exposes fetched input and position export");
    test::require(result.fragment_glsl.find("sampler2D tex0") !=
                          std::string::npos &&
                      result.fragment_glsl.find("texture(tex0") !=
                          std::string::npos,
                  "pixel GLSL samples the reached texture binding");
    test::require(!result.vertex_spirv.empty() &&
                      result.vertex_spirv.front() == 0x07230203u &&
                      !result.fragment_spirv.empty() &&
                      result.fragment_spirv.front() == 0x07230203u,
                  "shaderc emits valid SPIR-V modules");
}

void test_reached_literal_and_dot4_forms_translate() {
    const auto vs = dot_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});

    test::require(
        result.vertex_glsl.find("uintBitsToFloat(1065353216u)") !=
                std::string::npos &&
            result.vertex_glsl.find("float dotResult1") != std::string::npos &&
            result.vertex_glsl.find("float dotResult2") != std::string::npos &&
            result.vertex_glsl.find("R[0].y = dotResult2") !=
                std::string::npos &&
            result.vertex_glsl.find("PS = alu2_4") != std::string::npos &&
            result.vertex_glsl.find("gl_Position") != std::string::npos,
        "multiple reached DOT4 groups keep unique values and reach exports");
    test::require(result.vertex_spirv.front() == 0x07230203u,
                  "literal and DOT4 vertex shader compiles to SPIR-V");
}

void test_reached_alu_nop_continues_to_program_end() {
    const auto vs = nop_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});

    test::require(result.vertex_glsl.find("gl_Position") != std::string::npos &&
                      result.vertex_spirv.front() == 0x07230203u,
                  "reached ALU NOP preserves later exports and compiles");
}

void test_reached_title_arithmetic_and_fetch4_translate() {
    const auto vs = arithmetic_vertex_program();
    const auto ps = fetch4_pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});

    test::require(result.vertex_glsl.find("R[1].x + c[0].x") !=
                      std::string::npos,
                  "title ADD translates");
    test::require(result.vertex_glsl.find("R[1].y * c[0].y") !=
                      std::string::npos,
                  "title MUL translates");
    test::require(result.vertex_glsl.find("R[1].z > c[0].z") !=
                      std::string::npos,
                  "title SETGT translates");
    test::require(result.vertex_glsl.find("R[1].w * c[0].w + 1.0") !=
                      std::string::npos,
                  "title MULADD translates");
    test::require(result.fragment_glsl.find("texture(tex0") !=
                          std::string::npos &&
                      result.vertex_spirv.front() == 0x07230203u &&
                      result.fragment_spirv.front() == 0x07230203u,
                  "FETCH4 fallback and title arithmetic compile to SPIR-V");
}

void test_reached_integer_alu_forms_translate() {
    const auto vs = integer_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});

    test::require(
        result.vertex_glsl.find("floatBitsToUint(R[1].x) +") !=
                std::string::npos &&
            result.vertex_glsl.find("? 0xFFFFFFFFu : 0u") !=
                std::string::npos &&
            result.vertex_glsl.find(
                "floatBitsToInt(R[1].y) == floatBitsToInt(") !=
                std::string::npos &&
            result.vertex_glsl.find("floatBitsToInt(R[1].z) == 0") !=
                std::string::npos &&
            result.vertex_glsl.find("R[0].z = alu") != std::string::npos &&
            result.vertex_spirv.front() == 0x07230203u,
        "title integer ADD, SET, and CND forms compile to SPIR-V");
}

void test_alu_group_commits_after_all_lanes_execute() {
    const auto vs = dependent_group_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});
    const auto second_lane = result.vertex_glsl.find("float alu0_1");
    const auto first_write = result.vertex_glsl.find("R[1].x = alu0_0");
    test::require(second_lane != std::string::npos &&
                      first_write != std::string::npos &&
                      second_lane < first_write,
                  "ALU lanes read the register state from before their group");
}

void test_transcendental_alu_output_uses_previous_scalar() {
    const auto vs = conversion_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});
    test::require(result.vertex_glsl.find("PS = alu0_0") !=
                          std::string::npos &&
                      result.vertex_glsl.find("PV.x = alu0_0") ==
                          std::string::npos,
                  "transcendental ALU output is routed through PS");
}

void test_reciprocal_square_root_translates() {
    auto vs = conversion_vertex_program();
    put_word(vs, 20, (0x69u << 7) | (1u << 4));
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    bool supported = false;
    try {
        const auto result = translate_latte(LatteShaderInput{
            no_registers, vs, no_registers, ps, fs});
        supported = result.vertex_glsl.find("inversesqrt(R[1].x)") !=
                        std::string::npos &&
                    result.vertex_spirv.front() == 0x07230203u;
    } catch (const std::exception&) {
    }
    test::require(supported, "RECIPSQRT_IEEE compiles to SPIR-V");
}

void test_reached_title_alu_frontier_translates() {
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};
    for (const auto& [opcode, expected] :
         std::array<std::pair<uint32_t, std::string_view>, 6>{{
             {0x0D, "intBitsToFloat((R[1].x > R[0].x ? -1 : 0))"},
             {0x13, "roundEven(R[1].x)"},
             {0x61, "exp2(R[1].x)"},
             {0x62, "log2(max(0.0, R[1].x))"},
             {0x6A, "sqrt(R[1].x)"},
             {0x73, "floatBitsToUint(R[1].x) * floatBitsToUint(R[0].x)"},
         }}) {
        auto vs = conversion_vertex_program();
        put_word(vs, 20, (opcode << 7) | (1u << 4));
        bool supported = false;
        try {
            const auto result = translate_latte(LatteShaderInput{
                no_registers, vs, no_registers, ps, fs});
            supported = result.vertex_glsl.find(expected) != std::string::npos &&
                        result.vertex_spirv.front() == 0x07230203u;
        } catch (const std::exception&) {
        }
        test::require(supported, "reached title ALU opcode compiles to SPIR-V");
    }
}

void test_sample_lz_translates() {
    const auto vs = vertex_program();
    auto ps = pixel_program();
    put_word(ps, 16, 0x13u);
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    bool supported = false;
    try {
        const auto result = translate_latte(LatteShaderInput{
            no_registers, vs, no_registers, ps, fs});
        supported =
            result.fragment_glsl.find("textureLod(tex0") != std::string::npos &&
            result.fragment_spirv.front() == 0x07230203u;
    } catch (const std::exception&) {
    }
    test::require(supported, "SAMPLE_LZ compiles to SPIR-V");
}

void test_sample_l_translates() {
    const auto vs = vertex_program();
    auto ps = pixel_program();
    put_word(ps, 16, 0x11u);
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    bool supported = false;
    try {
        const auto result = translate_latte(LatteShaderInput{
            no_registers, vs, no_registers, ps, fs});
        supported =
            result.fragment_glsl.find("textureLod(tex0") != std::string::npos &&
            result.fragment_glsl.find("R[0].w") != std::string::npos &&
            result.fragment_spirv.front() == 0x07230203u;
    } catch (const std::exception&) {
    }
    test::require(supported, "SAMPLE_L compiles to SPIR-V");
}

void test_integer_kill_discards_fragment() {
    const auto vs = vertex_program();
    auto ps = conversion_vertex_program();
    put_word(ps, 8, cf_export(1, 0, 0));
    put_word(ps, 20, 0x46u << 7);
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    bool supported = false;
    try {
        const auto result = translate_latte(LatteShaderInput{
            no_registers, vs, no_registers, ps, fs});
        supported = result.fragment_glsl.find("discard") != std::string::npos &&
                    result.fragment_spirv.front() == 0x07230203u;
    } catch (const std::exception&) {
    }
    test::require(supported, "KILLE_INT compiles to fragment discard");
}

void test_uniform_block_source_records_compact_binding() {
    const auto vs = uniform_block_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});
    test::require(
        result.vertex_uniform_blocks ==
                std::vector<LatteUniformBlockRef>{{3, 32}} &&
            result.vertex_glsl.find("b[0].x") != std::string::npos,
        "kcache sources map to compact uniform-block entries");
}

void test_execute_mask_control_flow_translates() {
    const auto vs = control_flow_vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    const std::array<uint32_t, 1> no_registers{};

    const auto result = translate_latte(LatteShaderInput{
        no_registers, vs, no_registers, ps, fs});
    test::require(
        result.vertex_glsl.find(
            "execStack[execStackIndex++] = execActive") !=
                std::string::npos &&
            result.vertex_glsl.find("execActive = pred0_0") !=
                std::string::npos &&
            result.vertex_glsl.find("PV.x = alu0_0") ==
                std::string::npos &&
            result.vertex_glsl.find("execActive = !execActive") !=
                std::string::npos &&
            result.vertex_spirv.front() == 0x07230203u,
        "execute-mask PUSH, ELSE, and POP compile to SPIR-V");
}

void test_vertex_semantic_table_maps_semantic_to_gpr_plus_one() {
    const auto vs = vertex_program();
    const auto ps = pixel_program();
    const auto fs = fetch_program();
    std::array<uint32_t, 19> vs_registers{};
    vs_registers[16] = 2;
    vs_registers[17] = 5;
    vs_registers[18] = 0;
    const std::array<uint32_t, 1> no_pixel_registers{};

    const auto result = translate_latte(LatteShaderInput{
        vs_registers, vs, no_pixel_registers, ps, fs});

    test::require(result.vertex_glsl.find("R[2] = vec4(a0.x") !=
                      std::string::npos,
                  "semantic table index plus one selects the destination GPR");
}
void test_unmapped_fetch_semantics_are_ignored() {
    auto fs = fetch_program();
    fs.resize(48);
    put_word(fs, 4, cf_normal(2, 3, 2));
    put_word(fs, 32, 0x1C00A001u);
    put_word(fs, 36, 0x27961001u);
    put_word(fs, 40, 0x000A0000u);
    const auto vs = vertex_program();
    const auto ps = pixel_program();
    std::array<uint32_t, 18> vs_registers{};
    vs_registers[16] = 1;
    vs_registers[17] = 0;
    const std::array<uint32_t, 1> no_pixel_registers{};

    bool filtered = false;
    try {
        const auto result = translate_latte(LatteShaderInput{
            vs_registers, vs, no_pixel_registers, ps, fs});
        filtered = result.vertex_inputs.size() == 1 &&
                   result.vertex_inputs[0].semantic == 0 &&
                   result.vertex_glsl.find("a1") == std::string::npos;
    } catch (const std::exception&) {
    }
    test::require(filtered,
                  "fetch attributes absent from the VS semantic table are ignored");
}

void test_vertex_fetch_endian_modes_match_cemu() {
    using nwii::runtime::decode_latte_vertex_word;
    constexpr uint32_t guest_word = 0x3F800000;
    test::require(
        decode_latte_vertex_word(guest_word, 0) == 0x0000803F &&
            decode_latte_vertex_word(guest_word, 1) == 0x00003F80 &&
            decode_latte_vertex_word(guest_word, 2) == 0x3F800000,
        "vertex words honor Latte SWAP_NONE, SWAP_U16, and SWAP_U32");
}

// Exports register 1 as a parameter, then register 0 as the position.
std::vector<uint8_t> parameter_export_vertex_program(uint32_t parameter) {
    std::vector<uint8_t> bytes(16);
    put_word(bytes, 0, cf_export(1, 2, parameter));
    put_word(bytes, 4, cf_export_word(false));
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(true));
    return bytes;
}

// Exports register 0 to colour target 0 and register 1 to target 1.
std::vector<uint8_t> two_target_pixel_program() {
    std::vector<uint8_t> bytes(16);
    put_word(bytes, 0, cf_export(0, 0, 0));
    put_word(bytes, 4, cf_export_word(false));
    put_word(bytes, 8, cf_export(1, 0, 1));
    put_word(bytes, 12, cf_export_word(true));
    return bytes;
}

bool has(const std::string& text, const char* part) {
    return text.find(part) != std::string::npos;
}

void test_vertex_stage_declares_a_uvec4_input_per_used_slot() {
    std::array<uint32_t, 20> regs{};
    regs[3] = 1;
    regs[4] = 4;
    regs[16] = 3;
    regs[17] = 5;
    regs[18] = 0xFF;
    regs[19] = 7;

    const auto result = translate_latte_vertex(
        regs, parameter_export_vertex_program(0));

    test::require(result.input_slots.size() == 2 &&
                      result.input_slots[0].slot == 0 &&
                      result.input_slots[0].semantic == 5 &&
                      result.input_slots[1].slot == 2 &&
                      result.input_slots[1].semantic == 7,
                  "used semantic table entries become input slots");
    test::require(has(result.glsl, "layout(location=0) in uvec4 a0;") &&
                      has(result.glsl, "layout(location=2) in uvec4 a2;") &&
                      !has(result.glsl, " a1;"),
                  "each used slot is one uvec4 input at its slot number");
    test::require(has(result.glsl, "R[1] = uintBitsToFloat(a0);") &&
                      has(result.glsl, "R[3] = uintBitsToFloat(a2);"),
                  "slot n moves its bits into register n plus one");
    test::require(result.spirv.front() == 0x07230203u,
                  "standalone vertex shader compiles to SPIR-V");
}

void test_vertex_parameter_export_goes_to_its_semantic_location() {
    std::array<uint32_t, 5> regs{};
    regs[3] = 1;
    regs[4] = 0x0000'0A09u;

    const auto result = translate_latte_vertex(
        regs, parameter_export_vertex_program(1));

    test::require(result.output_semantics == std::vector<uint32_t>{10},
                  "the result lists the exported semantic ids");
    test::require(has(result.glsl, "layout(location=10) out vec4 v10;") &&
                      has(result.glsl, "v10 = R[1];") &&
                      !has(result.glsl, "v1 "),
                  "parameter export 1 is written at its semantic id");
}

void test_pixel_inputs_link_by_semantic_and_flat() {
    std::array<uint32_t, 7> regs{};
    regs[2] = 2;
    regs[5] = 3;
    regs[6] = 9 | (2u << 8) | (1u << 10);

    const auto result =
        translate_latte_pixel(regs, two_target_pixel_program());

    test::require(result.inputs.size() == 2 &&
                      result.inputs[0].semantic == 3 &&
                      !result.inputs[0].flat &&
                      result.inputs[1].semantic == 9 &&
                      result.inputs[1].flat &&
                      result.inputs[1].default_value == 2,
                  "the result lists semantic, default selector and flat");
    test::require(has(result.glsl, "layout(location=3) in vec4 v3;") &&
                      has(result.glsl, "layout(location=9) in flat vec4 v9;"),
                  "inputs sit at their semantic id, flat when asked");
    test::require(has(result.glsl, "R[0] = v3;") &&
                      has(result.glsl, "R[1] = v9;"),
                  "input i lands in register i");
}

void test_every_exported_color_target_is_declared() {
    const std::array<uint32_t, 1> no_registers{};

    const auto result =
        translate_latte_pixel(no_registers, two_target_pixel_program());

    test::require(result.color_outputs == std::vector<uint32_t>{0, 1},
                  "the result lists both colour targets");
    test::require(has(result.glsl, "layout(location=0) out vec4 outColor0;") &&
                      has(result.glsl,
                          "layout(location=1) out vec4 outColor1;") &&
                      has(result.glsl, "outColor1 = R[1];"),
                  "every exported colour target is declared and written");
}

std::string stage_error_reason(bool vertex, uint32_t semantic) {
    std::array<uint32_t, 7> regs{};
    try {
        if (vertex) {
            regs[3] = 1;
            regs[4] = semantic;
            translate_latte_vertex(regs, parameter_export_vertex_program(0));
        } else {
            regs[2] = 1;
            regs[5] = semantic;
            translate_latte_pixel(regs, two_target_pixel_program());
        }
    } catch (const LatteShaderError& error) {
        return error.reason();
    }
    return {};
}

void test_semantic_ids_of_32_or_more_are_rejected() {
    test::require(stage_error_reason(true, 32) == "semantic id out of range",
                  "a vertex export at semantic 32 is an error");
    test::require(stage_error_reason(false, 32) == "semantic id out of range",
                  "a pixel input at semantic 32 is an error");
    test::require(stage_error_reason(true, 31).empty() &&
                      stage_error_reason(false, 31).empty(),
                  "semantic 31 is the last one accepted");
}

constexpr uint32_t kNoRegisterWords = 1;

// One ALU instruction followed by a position (vertex) or colour (pixel)
// export of register 0.
std::vector<uint8_t> single_alu_program(uint32_t w0, uint32_t w1,
                                        bool pixel = false) {
    std::vector<uint8_t> bytes(24);
    put_word(bytes, 0, 2);
    put_word(bytes, 4, (8u << 26) | 0x80000000u);
    put_word(bytes, 8, pixel ? cf_export(0, 0, 0) : cf_export(0, 1, 60));
    put_word(bytes, 12, cf_export_word(true));
    put_word(bytes, 16, w0 | 0x80000000u);
    put_word(bytes, 20, w1);
    return bytes;
}

// Source operands R1.<first> and R1.<second>.
uint32_t two_register_sources(uint32_t first, uint32_t second) {
    return 1u | (first << 10) | (1u << 13) | (second << 23);
}

std::string vertex_glsl_of(const std::vector<uint8_t>& program) {
    const std::array<uint32_t, kNoRegisterWords> no_registers{};
    return translate_latte_vertex(no_registers, program).glsl;
}

std::string pixel_glsl_of(const std::vector<uint8_t>& program) {
    const std::array<uint32_t, kNoRegisterWords> no_registers{};
    return translate_latte_pixel(no_registers, program).glsl;
}

std::string failure_reason_of(const std::vector<uint8_t>& program,
                              bool pixel) {
    try {
        static_cast<void>(pixel ? pixel_glsl_of(program)
                                : vertex_glsl_of(program));
    } catch (const LatteShaderError& error) {
        return error.reason();
    }
    return {};
}

void test_dot4_ieee_group_matches_dot4() {
    auto program = dot_vertex_program();
    for (uint32_t channel = 0; channel < 4; ++channel) {
        put_word(program, 44 + channel * 8,
                 (0x51u << 7) | ((channel == 0 ? 1u : 0u) << 4) |
                     (channel << 29));
    }

    const auto glsl = vertex_glsl_of(program);

    test::require(has(glsl, "float dotResult1 = (R[1].x * c[0].x) + "
                            "(R[1].y * c[0].y)") &&
                      has(glsl, "R[0].x = dotResult1"),
                  "DOT4_IEEE sums four lane products");
}

void test_dot4_result_is_scaled_and_clamped() {
    constexpr uint32_t kIeee = 1u << 7;
    constexpr uint32_t kTimesTwo = 1u << 5;
    constexpr uint32_t kClamp = 1u << 31;
    auto program = dot_vertex_program();
    for (uint32_t channel = 0; channel < 4; ++channel) {
        put_word(program, 44 + channel * 8,
                 alu_dot_word1(channel, channel == 0) | kIeee | kTimesTwo |
                     kClamp);
    }

    const auto glsl = vertex_glsl_of(program);

    test::require(has(glsl, "float dotResult1 = clamp(2.0 * ((R[1].x * "
                            "c[0].x) + ") &&
                      has(glsl, "(R[1].w * c[0].w)), 0.0, 1.0);"),
                  "a DOT4 result is scaled, then clamped");
}

void test_integer_and_set_operations_translate() {
    const uint32_t sources = two_register_sources(0, 1);
    struct Case {
        uint32_t opcode;
        const char* expected;
    };
    const Case cases[] = {
        {0x31, "floatBitsToUint(R[1].x) | floatBitsToUint(R[1].y)"},
        {0x32, "floatBitsToUint(R[1].x) ^ floatBitsToUint(R[1].y)"},
        {0x35, "floatBitsToUint(R[1].x) - floatBitsToUint(R[1].y)"},
        {0x36, "max(floatBitsToInt(R[1].x), floatBitsToInt(R[1].y))"},
        {0x39, "min(floatBitsToUint(R[1].x), floatBitsToUint(R[1].y))"},
        {0x0C, "intBitsToFloat((R[1].x == R[1].y ? -1 : 0))"},
        {0x0E, "intBitsToFloat((R[1].x >= R[1].y ? -1 : 0))"},
        {0x0F, "intBitsToFloat((R[1].x != R[1].y ? -1 : 0))"},
    };
    for (const auto& item : cases) {
        const auto glsl = vertex_glsl_of(
            single_alu_program(sources, (item.opcode << 7) | (1u << 4)));
        test::require(has(glsl, item.expected), item.expected);
    }
}

void test_unary_operations_translate() {
    struct Case {
        uint32_t opcode;
        const char* expected;
    };
    const Case cases[] = {
        {0x11, "trunc(R[1].x)"},
        {0x33, "~floatBitsToUint(R[1].x)"},
        {0x63, "log2(max(0.0, R[1].x))"},
        {0x6E, "sin(R[1].x * 6.2831853)"},
        {0x6F, "cos(R[1].x * 6.2831853)"},
    };
    for (const auto& item : cases) {
        const auto glsl = vertex_glsl_of(
            single_alu_program(1u, (item.opcode << 7) | (1u << 4)));
        test::require(has(glsl, item.expected), item.expected);
    }
}

void test_address_register_moves_and_relative_sources() {
    const auto floor_glsl =
        vertex_glsl_of(single_alu_program(1u, 0x16u << 7));
    test::require(has(floor_glsl,
                      "AR.x = int(clamp(floor(R[1].x), -256.0, 255.0));"),
                  "MOVA_FLOOR sets the address register");
    const auto int_glsl = vertex_glsl_of(single_alu_program(1u, 0x18u << 7));
    test::require(has(int_glsl,
                      "AR.x = clamp(floatBitsToInt(R[1].x), -256, 255);"),
                  "MOVA_INT sets the address register");

    const auto relative_source = vertex_glsl_of(single_alu_program(
        1u | (1u << 9), (0x19u << 7) | (1u << 4)));
    test::require(has(relative_source, "R[clamp(1 + AR.x, 0, 127)].x"),
                  "a relative source adds the address register");
    const auto relative_constant = vertex_glsl_of(single_alu_program(
        256u | (1u << 9) | (1u << 26), (0x19u << 7) | (1u << 4)));
    test::require(has(relative_constant, "c[clamp(0 + AR.y, 0, 255)].x"),
                  "an index mode selects the address register channel");
    const auto relative_destination = vertex_glsl_of(single_alu_program(
        1u, (0x19u << 7) | (1u << 4) | (3u << 21) | (1u << 28)));
    test::require(has(relative_destination, "R[clamp(3 + AR.x, 0, 127)].x ="),
                  "a relative destination adds the address register");
}

void test_float_and_integer_kills_discard() {
    const uint32_t sources = two_register_sources(0, 1);
    const auto float_kill = pixel_glsl_of(
        single_alu_program(sources, 0x2Du << 7, true));
    test::require(has(float_kill, "if (R[1].x > R[1].y) discard;"),
                  "KILLGT discards when the comparison holds");
    const auto int_kill = pixel_glsl_of(
        single_alu_program(sources, 0x48u << 7, true));
    test::require(has(int_kill,
                      "if (floatBitsToInt(R[1].x) >= floatBitsToInt(R[1].y)) "
                      "discard;"),
                  "KILLGE_INT compares as signed integers");
    test::require(failure_reason_of(
                      single_alu_program(sources, 0x2Cu << 7), false) ==
                      "kill in vertex shader",
                  "a kill in a vertex shader is an error");
}

std::string unsupported_op2_reason(uint32_t opcode) {
    return failure_reason_of(
        single_alu_program(two_register_sources(0, 1), opcode << 7), false);
}

void test_unsupported_alu_op_reports_its_opcode() {
    test::require(unsupported_op2_reason(0x7E) == "unsupported ALU op2 0x7e",
                  "an unknown two-operand opcode is named in the reason");
    test::require(unsupported_op2_reason(0x52) == "CUBE group without four lanes",
                  "CUBE needs its four lanes");
    bool located = false;
    try {
        static_cast<void>(vertex_glsl_of(single_alu_program(
            two_register_sources(0, 1), 0x7Eu << 7)));
    } catch (const LatteShaderError& error) {
        located = std::string{error.what()}.find("vertex byte 0x10 raw=") !=
                  std::string::npos;
    }
    test::require(located, "the message carries stage, offset and raw words");
}

std::vector<uint8_t> texture_program(uint32_t opcode, uint32_t w1 = 0xF00D1000u,
                                     uint32_t w2 = 0x10800000u) {
    auto bytes = pixel_program();
    put_word(bytes, 16, opcode);
    put_word(bytes, 20, w1);
    put_word(bytes, 24, w2);
    return bytes;
}

void test_sample_with_bias_adds_the_register_bias() {
    const auto glsl = pixel_glsl_of(texture_program(0x12));
    test::require(has(glsl, "texture(tex0, vec2(R[0].x, R[0].y), R[0].w)"),
                  "SAMPLE_LB passes the bias from the source register");
    const auto field = pixel_glsl_of(
        texture_program(0x10, 0xF00D1000u | (8u << 21)));
    test::require(has(field, "texture(tex0, vec2(R[0].x, R[0].y), 0.5)"),
                  "the instruction's LOD bias field is applied");
}

void test_sample_destination_swizzle_and_mask() {
    const uint32_t selections =
        (0u << 9) | (7u << 12) | (4u << 15) | (5u << 18);
    const auto glsl = pixel_glsl_of(
        texture_program(0x10, 0xF0000000u | selections));
    test::require(has(glsl, "R[0].x = t.x;") && !has(glsl, "R[0].y =") &&
                      has(glsl, "R[0].z = 0.0;") &&
                      has(glsl, "R[0].w = 1.0;"),
                  "a masked destination channel is left alone");
}

void test_sample_offsets_are_in_half_texels() {
    const uint32_t offsets = 2u | ((static_cast<uint32_t>(-2) & 0x1Fu) << 5);
    const auto glsl = pixel_glsl_of(
        texture_program(0x10, 0xF00D1000u, 0x10800000u | offsets));
    test::require(has(glsl, "textureOffset(tex0, vec2(R[0].x, R[0].y), "
                            "ivec2(1, -1))"),
                  "texture offsets become whole-texel constants");
    test::require(failure_reason_of(
                      texture_program(0x10, 0xF00D1000u, 0x10800001u),
                      true) == "odd texture offset",
                  "an offset of half a texel is an error");
}

void test_third_coordinate_tells_volumes_and_arrays_from_flat_textures() {
    using nwii::runtime::LatteSamplerKind;
    const std::array<uint32_t, kNoRegisterWords> registers{};
    constexpr uint32_t kSelectXyz = 0x688u << 20;
    const auto volume = translate_latte_pixel(
        registers, texture_program(0x10, 0xF00D1000u, kSelectXyz));
    test::require(volume.samplers.front().kind == LatteSamplerKind::Volume &&
                      has(volume.glsl, "uniform sampler3D volume0;") &&
                      has(volume.glsl,
                          "texture(volume0, vec3(R[0].x, R[0].y, R[0].z))"),
                  "a normalized third coordinate reads a volume");
    const auto layers = translate_latte_pixel(
        registers, texture_program(0x10, 0xB00D1000u, kSelectXyz));
    test::require(layers.samplers.front().kind == LatteSamplerKind::Array2D &&
                      has(layers.glsl, "uniform sampler2DArray layers0;"),
                  "an unnormalized third coordinate picks an array layer");
}

void test_unsupported_texture_forms_have_stable_reasons() {
    test::require(failure_reason_of(texture_program(0x04), true) ==
                      "unsupported TEX opcode 0x4",
                  "a texture size query is not translated");
    test::require(failure_reason_of(texture_program(0x06), true) ==
                      "unsupported TEX opcode 0x6",
                  "a level of detail query is not translated");
    test::require(failure_reason_of(texture_program(0x10, 0xD00D1000u),
                                    true) ==
                      "unnormalized texture coordinates",
                  "unnormalized coordinates are an error");
}

void test_pixel_position_and_linear_inputs() {
    std::array<uint32_t, 7> regs{};
    regs[2] = (1u << 8) | (0u << 10) | 2;
    regs[5] = 0xFF;
    regs[6] = 4 | (1u << 12);

    const auto result =
        translate_latte_pixel(regs, two_target_pixel_program());

    test::require(result.inputs[0].position && !result.inputs[1].position &&
                      result.inputs[1].linear,
                  "the position entry is not a vertex output");
    test::require(has(result.glsl, "R[0] = gl_FragCoord;") &&
                      has(result.glsl,
                          "layout(location=4) in noperspective vec4 v4;"),
                  "position comes from the fragment coordinate");

    regs[3] = 1u << 8;
    bool rejected = false;
    try {
        translate_latte_pixel(regs, two_target_pixel_program());
    } catch (const LatteShaderError& error) {
        rejected = error.reason() == "front face input";
    }
    test::require(rejected, "a front-face input is an error");
}

void test_export_swizzle_burst_and_mask() {
    auto masked = two_target_pixel_program();
    put_word(masked, 4, (cf_export_word(false) & ~0xFFFu) | 0u | (7u << 3) |
                            (5u << 6) | (3u << 9));
    const auto glsl = pixel_glsl_of(masked);
    test::require(has(glsl, "outColor0.x = t.x;") &&
                      !has(glsl, "outColor0.y =") &&
                      has(glsl, "outColor0.z = 1.0;") &&
                      has(glsl, "outColor0.w = t.w;"),
                  "export swizzle selects constants and honours the mask");

    std::vector<uint8_t> burst(8);
    put_word(burst, 0, cf_export(0, 0, 0));
    put_word(burst, 4, cf_export_word(true) | (1u << 17));
    const auto burst_glsl = pixel_glsl_of(burst);
    test::require(has(burst_glsl, "outColor0 = R[0];") &&
                      has(burst_glsl, "outColor1 = R[1];"),
                  "a burst export writes consecutive targets");
    test::require(has(burst_glsl, "if (execActive) {"),
                  "exports only run for active invocations");
}

void test_loop_runs_until_break() {
    std::vector<uint8_t> bytes(32);
    put_word(bytes, 4, cf_normal(0, 0x06, 1));
    put_word(bytes, 12, cf_normal(0, 0x09, 1));
    put_word(bytes, 20, cf_normal(0, 0x05, 1));
    put_word(bytes, 24, cf_export(0, 1, 60));
    put_word(bytes, 28, cf_export_word(true));

    const auto glsl = vertex_glsl_of(bytes);

    test::require(has(glsl, "int loopStack0 = execStackIndex;") &&
                      has(glsl, "while (execActive) {") &&
                      has(glsl, "execStackIndex = loopStack0; break;"),
                  "a loop repeats while active and break restores the stack");

    std::vector<uint8_t> stray(8);
    put_word(stray, 4, cf_normal(0, 0x09, 1));
    test::require(failure_reason_of(stray, false) == "loop break outside loop",
                  "a break needs an enclosing loop");
}


// A vertex shader whose only clause is the given fetch instruction, then a
// position export of register 0.
std::vector<uint8_t> vertex_fetch_program(uint32_t w0, uint32_t w1,
                                          uint32_t w2) {
    auto bytes = pixel_program();
    put_word(bytes, 8, cf_export(0, 1, 60));
    put_word(bytes, 16, w0);
    put_word(bytes, 20, w1);
    put_word(bytes, 24, w2);
    return bytes;
}

constexpr uint32_t kIdentityDestination =
    (0u << 9) | (1u << 12) | (2u << 15) | (3u << 18);

// Fetch of block `resource` at the element index in R1.x.
std::vector<uint8_t> block_fetch_program(uint32_t resource,
                                         uint32_t w1_extra = 1u << 21,
                                         uint32_t w2 = 1u << 19) {
    return vertex_fetch_program(0u | (2u << 5) | (resource << 8) | (1u << 16) |
                                    (15u << 26),
                                kIdentityDestination | w1_extra, w2);
}

std::string block_fetch_failure(const std::vector<uint8_t>& program) {
    return failure_reason_of(program, false);
}

void test_vertex_stage_reads_blocks_from_one_storage_buffer() {
    const auto result = translate_latte_vertex(
        std::array<uint32_t, kNoRegisterWords>{}, block_fetch_program(0x82));
    test::require(result.uniform_blocks == std::vector<uint32_t>{2},
                  "a computed block fetch lists its block id");
    test::require(has(result.glsl, "layout(std430, set=0, binding=0) "
                                   "readonly buffer VsBlocks { vec4 v[]; };"),
                  "the stage has one storage buffer for all its blocks");
    test::require(has(result.glsl, "ivec4 block_base[4]; vec4 clip_adjust; };") &&
                      has(result.glsl,
                          "R[0] = v[block_base[0][2] + "
                          "floatBitsToInt(R[1].x) + 0];") &&
                      !has(result.glsl, "swap32"),
                  "the block starts at its entry of the base table, unswapped");
    test::require(result.spirv.front() == 0x07230203u,
                  "a block fetch compiles to SPIR-V");
}

void test_static_block_reads_share_the_storage_buffer() {
    const auto result = translate_latte_vertex(
        std::array<uint32_t, kNoRegisterWords>{}, uniform_block_vertex_program());
    test::require(result.uniform_blocks == std::vector<uint32_t>{3} &&
                      has(result.glsl,
                          "v[block_base[0][3] + 32].x") &&
                      !has(result.glsl, "swap32"),
                  "a constant cache read is a word of its block as stored");
    const auto pixel = translate_latte_pixel(
        std::array<uint32_t, kNoRegisterWords>{},
        single_alu_program(two_register_sources(0, 1),
                           (0x00u << 7) | (1u << 4), true));
    test::require(pixel.uniform_blocks.empty() &&
                      !has(pixel.glsl, "readonly buffer"),
                  "a stage that reads no block declares no storage buffer");
}

void test_block_fetch_honours_the_instruction_format() {
    const auto swapped = vertex_glsl_of(block_fetch_program(
        0x81, (35u << 22) | (2u << 28), 1u << 19 | (2u << 16)));
    test::require(has(swapped, "swap32(v[block_base[0][1] + "),
                  "byte order 2 swaps each word");
    const auto halves = vertex_glsl_of(block_fetch_program(
        0x81, (35u << 22), 1u << 19 | (1u << 16)));
    test::require(has(halves, "swap16(v[block_base[0][1] + "),
                  "byte order 1 swaps the bytes of each half word");
    const auto raw = vertex_glsl_of(block_fetch_program(
        0x81, (35u << 22), (1u << 19) | 32u));
    test::require(has(raw, "R[0] = v[block_base[0][1] + "
                           "floatBitsToInt(R[1].x) + 2];"),
                  "byte order 0 reads the words as stored");

    const auto from_resource = vertex_glsl_of(block_fetch_program(
        0x81, (1u << 21) | (13u << 22), (1u << 19)));
    test::require(has(from_resource, "R[0] = v[block_base[0][1] + ") &&
                      !has(from_resource, "swap"),
                  "constant fields take the format from the resource");
    test::require(block_fetch_failure(block_fetch_program(
                      0x81, 13u << 22, 1u << 19)) == "block fetch format",
                  "a one word format is not a whole block element");
    test::require(block_fetch_failure(block_fetch_program(
                      0x81, (35u << 22), (1u << 19) | 8u)) ==
                      "block fetch offset",
                  "an offset inside an element is an error");
    test::require(block_fetch_failure(vertex_fetch_program(
                      (0x82u << 8) | (2u << 5) | (1u << 16) | (3u << 26),
                      kIdentityDestination | (1u << 21), 1u << 19)) ==
                      "block fetch size",
                  "a fetch of fewer than 16 bytes is an error");
    test::require(block_fetch_failure(vertex_fetch_program(
                      (0xA0u << 8) | (2u << 5) | (1u << 16) | (15u << 26),
                      kIdentityDestination | (1u << 21), 1u << 19)) ==
                      "vertex fetch of a non-block resource",
                  "a vertex buffer is not a uniform block");
    test::require(block_fetch_failure(vertex_fetch_program(
                      (0x82u << 8) | (1u << 5) | (1u << 16) | (15u << 26),
                      kIdentityDestination | (1u << 21), 1u << 19)) ==
                      "block fetch with an index offset",
                  "only the plain index fetch type is a block fetch");
}

constexpr uint32_t kOneChannelDestination = 0xF0000000u | (7u << 12) |
                                            (7u << 15) | (7u << 18);

void test_vertex_stage_adjusts_clip_space_depth() {
    std::array<uint32_t, 5> regs{};
    regs[3] = 1;
    const auto result =
        translate_latte_vertex(regs, parameter_export_vertex_program(0));
    test::require(has(result.glsl, "ivec4 block_base[4]; vec4 clip_adjust; };"),
                  "clip_adjust follows block_base in the vertex uniforms");
    const char* adjust =
        "gl_Position.z = gl_Position.z * clip_adjust.x + "
        "gl_Position.w * clip_adjust.y;\n}\n";
    test::require(result.glsl.size() > std::string{adjust}.size() &&
                      result.glsl.compare(
                          result.glsl.size() - std::string{adjust}.size(),
                          std::string::npos, adjust) == 0,
                  "the vertex shader ends by adjusting the depth");
}

// Exports register 0 to colour target `target` and nothing else.
std::vector<uint8_t> single_target_pixel_program(uint32_t target) {
    std::vector<uint8_t> bytes(8);
    put_word(bytes, 0, cf_export(0, 0, target));
    put_word(bytes, 4, cf_export_word(true));
    return bytes;
}

void test_pixel_stage_tests_alpha_of_colour_zero() {
    const std::array<uint32_t, kNoRegisterWords> regs{};
    const auto result =
        translate_latte_pixel(regs, single_target_pixel_program(0));
    test::require(has(result.glsl, "ivec4 block_base[4]; vec4 alpha_test; };"),
                  "alpha_test follows block_base in the pixel uniforms");
    const size_t write = result.glsl.find("outColor0 = R[0];");
    const size_t test_start = result.glsl.find("switch (int(alpha_test.x))");
    test::require(write != std::string::npos &&
                      test_start != std::string::npos && write < test_start &&
                      has(result.glsl, "case 4: pass = a > r; break;") &&
                      has(result.glsl, "if (!pass) discard;"),
                  "the test follows the exports and discards on failure");
    test::require(result.spirv.front() == 0x07230203u,
                  "a shader with the alpha test compiles to SPIR-V");

    const auto other =
        translate_latte_pixel(regs, single_target_pixel_program(1));
    test::require(has(other.glsl, "vec4 alpha_test; };") &&
                      !has(other.glsl, "discard"),
                  "a shader without colour 0 gets no alpha test");
}

void test_vertex_texture_sample_uses_an_explicit_level() {
    const auto zero = translate_latte_vertex(
        std::array<uint32_t, kNoRegisterWords>{},
        vertex_fetch_program(0x13u, 0xF00D1000u, 0x10800000u));
    test::require(zero.samplers == std::vector<nwii::runtime::LatteSamplerEntry>{
                                       {0, nwii::runtime::LatteSamplerKind::Plain2D}} &&
                      has(zero.glsl, "layout(set=0, binding=0) uniform "
                                     "sampler2D tex0;") &&
                      has(zero.glsl, "textureLod(tex0, vec2(R[0].x, R[0].y), "
                                     "0.0)"),
                  "a vertex sample reads a fixed level from set 0");
    const auto plain = vertex_glsl_of(
        vertex_fetch_program(0x10u, 0xF00D1000u, 0x10800000u));
    test::require(has(plain, "textureLod(tex0, vec2(R[0].x, R[0].y), 0.0)"),
                  "a plain vertex sample uses level zero");
    const auto level = vertex_glsl_of(
        vertex_fetch_program(0x11u, 0xF00D1000u, 0x10800000u));
    test::require(has(level, "textureLod(tex0, vec2(R[0].x, R[0].y), R[0].w)"),
                  "an explicit level comes from the source register");
    test::require(failure_reason_of(vertex_fetch_program(
                                        0x12u, 0xF00D1000u, 0x10800000u),
                                    false) ==
                      "vertex texture sample with a bias",
                  "a biased vertex sample is an error");
}

void test_depth_compare_sample_uses_a_shadow_sampler() {
    const uint32_t w2 = 0x10800000u | (3u << 29);
    const auto result = translate_latte_pixel(
        std::array<uint32_t, kNoRegisterWords>{},
        texture_program(0x18u, kOneChannelDestination, w2));
    test::require(result.samplers == std::vector<nwii::runtime::LatteSamplerEntry>{
                                         {0, nwii::runtime::LatteSamplerKind::DepthCompare2D}},
                  "the entry is a depth compare sampler");
    test::require(has(result.glsl, "layout(set=2, binding=0) uniform "
                                   "sampler2DShadow shadow0;") &&
                      has(result.glsl,
                          "vec4(texture(shadow0, vec3(R[0].x, R[0].y, "
                          "R[0].w)))"),
                  "the reference value is the source's fourth component");
    test::require(failure_reason_of(texture_program(0x18u, 0xF00D1000u, w2),
                                    true) ==
                      "depth compare result channel",
                  "only the first result channel is defined");

    // The same unit sampled both ways gets two entries.
    auto both = pixel_program();
    both.resize(48);
    put_word(both, 4, cf_normal(2, 1, 2));
    put_word(both, 16, 0x10u);
    put_word(both, 20, kOneChannelDestination);
    put_word(both, 24, 0x10800000u);
    put_word(both, 32, 0x18u);
    put_word(both, 36, kOneChannelDestination);
    put_word(both, 40, w2);
    const auto two = translate_latte_pixel(
        std::array<uint32_t, kNoRegisterWords>{}, both);
    test::require(two.samplers.size() == 2 &&
                      two.samplers[0].kind ==
                          nwii::runtime::LatteSamplerKind::Plain2D &&
                      two.samplers[1].kind ==
                          nwii::runtime::LatteSamplerKind::DepthCompare2D &&
                      has(two.glsl, "binding=1) uniform sampler2DShadow "
                                    "shadow0;"),
                  "a unit sampled in two kinds has two entries");
}

// R1 holds a direction; CUBE writes R2, which a sample then reads as
// (y, x, w); the result goes to colour target 0.
std::vector<uint8_t> cube_program(bool with_sample, uint32_t sample_opcode) {
    std::vector<uint8_t> bytes(72);
    put_word(bytes, 0, 3);
    put_word(bytes, 4, (8u << 26) | ((4u - 1) << 18) | 0x80000000u);
    put_word(bytes, 8, 7);
    put_word(bytes, 12, cf_normal(0, with_sample ? 1 : 0, 1));
    put_word(bytes, 16, cf_export(with_sample ? 3 : 2, 0, 0));
    put_word(bytes, 20, cf_export_word(true));
    const uint32_t first[4] = {2, 2, 0, 1};
    const uint32_t second[4] = {1, 0, 2, 2};
    for (uint32_t lane = 0; lane < 4; ++lane) {
        put_word(bytes, 24 + lane * 8,
                 1u | (first[lane] << 10) | (1u << 13) | (second[lane] << 23) |
                     (lane == 3 ? 0x80000000u : 0u));
        put_word(bytes, 28 + lane * 8,
                 (0x52u << 7) | (1u << 4) | (2u << 21) | (lane << 29));
    }
    put_word(bytes, 56, sample_opcode | (2u << 16));
    put_word(bytes, 60, 3u | 0xF0000000u | kIdentityDestination);
    put_word(bytes, 64, (1u << 20) | (0u << 23) | (3u << 26) | (3u << 29));
    return bytes;
}

// The same lookup after R1.w has chosen a cube map of the array.
std::vector<uint8_t> cube_array_program(uint32_t sample_opcode) {
    auto bytes = cube_program(true, sample_opcode);
    const std::vector<uint8_t> sample(bytes.end() - 16, bytes.end());
    put_word(bytes, 12, cf_normal(0, 1, 2));
    put_word(bytes, 56, 0x0Eu | (1u << 16));
    put_word(bytes, 60, 0xFFFu << 9);
    put_word(bytes, 64, 0x6DBu << 20);
    bytes.insert(bytes.end(), sample.begin(), sample.end());
    return bytes;
}

void test_cube_index_selects_from_a_cube_map_array() {
    const std::array<uint32_t, kNoRegisterWords> registers{};
    const auto result =
        translate_latte_pixel(registers, cube_array_program(0x10));
    test::require(
        result.samplers == std::vector<nwii::runtime::LatteSamplerEntry>{
                               {0, nwii::runtime::LatteSamplerKind::CubeArray}} &&
            has(result.glsl, "uniform samplerCubeArray cubeArray0;"),
        "a unit with a cube index is a cube map array");
    test::require(has(result.glsl, "cubeIndex0 = R[1].w;") &&
                      has(result.glsl,
                          "texture(cubeArray0, vec4(cubeDirection(R[2].y, "
                          "R[2].x, R[2].w), cubeIndex0))"),
                  "the index is the fourth coordinate of the lookup");
    test::require(has(translate_latte_pixel(registers, cube_array_program(0x11))
                          .glsl,
                      "textureLod(cubeArray0, "),
                  "a cube map array is sampled at a given level");
}

void test_cube_result_sampled_as_a_cube_map() {
    const auto result = translate_latte_pixel(
        std::array<uint32_t, kNoRegisterWords>{}, cube_program(true, 0x10));
    test::require(has(result.glsl,
                      "vec4 cubeResult0 = cubeLanes(vec3(R[1].x, R[1].y, "
                      "R[1].z));") &&
                      has(result.glsl, "R[2].x = cubeResult0.x;") &&
                      has(result.glsl, "R[2].w = cubeResult0.w;"),
                  "CUBE writes its four results to its lanes' channels");
    test::require(result.samplers == std::vector<nwii::runtime::LatteSamplerEntry>{
                                         {0, nwii::runtime::LatteSamplerKind::Cube}} &&
                      has(result.glsl, "uniform samplerCube cube0;") &&
                      has(result.glsl,
                          "texture(cube0, cubeDirection(R[2].y, R[2].x, "
                          "R[2].w))"),
                  "a coordinate made by CUBE is a cube map lookup");
    test::require(result.spirv.front() == 0x07230203u,
                  "a cube lookup compiles to SPIR-V");

    test::require(failure_reason_of(cube_program(false, 0x10), true) ==
                      "cube result not tied to a sample",
                  "a CUBE nothing samples is an error");
    test::require(failure_reason_of(cube_program(true, 0x12), true) ==
                      "cube sample form",
                  "a biased cube sample is an error");
}

void test_semantic_id_ff_is_unlinked() {
    std::array<uint32_t, 5> vertex_regs{};
    vertex_regs[3] = 1;
    vertex_regs[4] = 0xFFu;
    const auto vertex = translate_latte_vertex(
        vertex_regs, parameter_export_vertex_program(0));
    test::require(vertex.output_semantics.empty() &&
                      !has(vertex.glsl, "v255") && !has(vertex.glsl, "R[1];") &&
                      has(vertex.glsl, "gl_Position = R[0];"),
                  "an export to semantic 0xFF is dropped");

    std::array<uint32_t, 7> pixel_regs{};
    pixel_regs[2] = 2;
    pixel_regs[5] = 0xFFu | (1u << 8);
    pixel_regs[6] = 3;
    const auto pixel =
        translate_latte_pixel(pixel_regs, two_target_pixel_program());
    test::require(pixel.inputs.size() == 2 && pixel.inputs[0].semantic == 0xFF &&
                      has(pixel.glsl, "R[0] = vec4(0.0, 0.0, 0.0, 1.0);") &&
                      !has(pixel.glsl, "v255") &&
                      has(pixel.glsl, "layout(location=3) in vec4 v3;"),
                  "a pixel input with semantic 0xFF takes its default value");
}

void test_pixel_input_count_comes_from_the_interpolant_control() {
    std::array<uint32_t, 8> regs{};
    regs[2] = 1;
    regs[4] = 255;
    regs[5] = 3;
    regs[6] = 9;
    const auto result =
        translate_latte_pixel(regs, two_target_pixel_program());
    test::require(result.inputs.size() == 1 && result.inputs[0].semantic == 3,
                  "the count is the interpolant count of the control word");
}

void test_centroid_input_is_declared_centroid() {
    std::array<uint32_t, 7> regs{};
    regs[2] = 1;
    regs[5] = 6 | (1u << 11);
    const auto result =
        translate_latte_pixel(regs, two_target_pixel_program());
    test::require(result.inputs[0].centroid &&
                      has(result.glsl,
                          "layout(location=6) centroid in vec4 v6;"),
                  "SEL_CENTROID makes the input a centroid input");
}

void test_fetch4_gathers_in_the_one_stage_path() {
    const auto glsl = pixel_glsl_of(texture_program(0x0F));
    test::require(has(glsl, "textureGather(tex0, vec2(R[0].x, R[0].y)).zxyw"),
                  "FETCH4 gathers the four texels in hardware order");
    test::require(failure_reason_of(texture_program(0x0F, 0xF00D1000u,
                                                    0x10800001u),
                                    true) == "fetch4 with a texel offset",
                  "FETCH4 with an offset is an error");
}

void test_scalar_function_variants_differ_in_their_clamps() {
    struct Case {
        uint32_t opcode;
        const char* expected;
    };
    const Case cases[] = {
        {0x62, "max(log2(max(0.0, R[1].x)), -3.40282347E+38)"},
        {0x63, "log2(max(0.0, R[1].x))"},
        {0x64, "clamp(1.0 / R[1].x, -3.40282347E+38, 3.40282347E+38)"},
        {0x65, "flushInfinity(1.0 / R[1].x)"},
        {0x66, "(1.0 / R[1].x)"},
        {0x67, "clamp(1.0 / sqrt(R[1].x), -3.40282347E+38, 3.40282347E+38)"},
        {0x68, "flushInfinity(1.0 / sqrt(R[1].x))"},
        {0x69, "inversesqrt(R[1].x)"},
    };
    for (const auto& item : cases) {
        const auto glsl = vertex_glsl_of(
            single_alu_program(1u, (item.opcode << 7) | (1u << 4)));
        test::require(has(glsl, item.expected), item.expected);
    }
}

void test_multiply_returns_zero_for_a_zero_operand_unless_ieee() {
    const uint32_t sources = two_register_sources(0, 1);
    const auto legacy = vertex_glsl_of(
        single_alu_program(sources, (0x01u << 7) | (1u << 4)));
    test::require(has(legacy, "float mulLegacy(float a, float b)") &&
                      has(legacy, "mulLegacy(R[1].x, R[1].y)"),
                  "MUL gives zero when either operand is zero");
    const auto ieee = vertex_glsl_of(
        single_alu_program(sources, (0x02u << 7) | (1u << 4)));
    test::require(has(ieee, "R[1].x * R[1].y") && !has(ieee, "mulLegacy"),
                  "MUL_IEEE is the plain product");
    const uint32_t third_source = 1u | (2u << 10);
    const auto multiply_add = vertex_glsl_of(
        single_alu_program(sources, third_source | (0x10u << 13)));
    test::require(has(multiply_add, "mulLegacy(R[1].x, R[1].y) + R[1].z"),
                  "MULADD multiplies like MUL");
    const auto multiply_add_ieee = vertex_glsl_of(
        single_alu_program(sources, third_source | (0x14u << 13)));
    test::require(has(multiply_add_ieee, "R[1].x * R[1].y + R[1].z"),
                  "MULADD_IEEE is the plain product");
    auto dot = dot_vertex_program();
    const auto dot_glsl = vertex_glsl_of(dot);
    test::require(has(dot_glsl, "mulLegacy(") && has(dot_glsl, "dotResult"),
                  "DOT4 multiplies like MUL");
    for (uint32_t channel = 0; channel < 4; ++channel) {
        put_word(dot, 44 + channel * 8,
                 (0x51u << 7) | ((channel == 0 ? 1u : 0u) << 4) |
                     (channel << 29));
        put_word(dot, 76 + channel * 8,
                 (0x51u << 7) | ((channel == 1 ? 1u : 0u) << 4) |
                     (channel << 29));
    }
    test::require(!has(vertex_glsl_of(dot), "mulLegacy("),
                  "DOT4_IEEE multiplies plainly");
}

void test_move_to_address_register_leaves_its_value_behind() {
    const auto from_int = vertex_glsl_of(single_alu_program(1u, 0x18u << 7));
    test::require(has(from_int, "float alu0_0 = intBitsToFloat(clamp("),
                  "MOVA_INT leaves the integer in the previous value");
    const auto from_float = vertex_glsl_of(single_alu_program(1u, 0x16u << 7));
    test::require(has(from_float, "float alu0_0 = float(int(clamp(floor("),
                  "MOVA_FLOOR leaves the floored value as a float");
}

// Loop start, an ALU break clause with the given instruction, loop end and
// a position export.
std::vector<uint8_t> alu_break_program(uint32_t w0, uint32_t w1) {
    std::vector<uint8_t> bytes(40);
    put_word(bytes, 4, cf_normal(0, 0x06, 1));
    put_word(bytes, 8, 4);
    put_word(bytes, 12, (0x0Eu << 26) | 0x80000000u);
    put_word(bytes, 20, cf_normal(0, 0x05, 1));
    put_word(bytes, 24, cf_export(0, 1, 60));
    put_word(bytes, 28, cf_export_word(true));
    put_word(bytes, 32, w0 | 0x80000000u);
    put_word(bytes, 36, w1);
    return bytes;
}

void test_alu_break_leaves_the_loop_when_the_predicate_fails() {
    const auto glsl = vertex_glsl_of(
        alu_break_program(two_register_sources(0, 1), 0x20u << 7));
    test::require(has(glsl, "if (!pred0_0) { execStackIndex = loopStack0; "
                            "break; }"),
                  "ALU_BREAK leaves the loop when its predicate is false");
    test::require(failure_reason_of(alu_break_program(1u, 0x19u << 7),
                                    false) ==
                      "ALU break without a predicate",
                  "ALU_BREAK needs a predicate to test");
}

void test_gradients_difference_neighbouring_pixels() {
    const uint32_t selects = (0u << 20) | (1u << 23) | (4u << 26) | (4u << 29);
    const auto horizontal = pixel_glsl_of(
        texture_program(0x07, 0xF0000000u | kIdentityDestination, selects));
    test::require(has(horizontal,
                      "dFdxFine(vec4(R[0].x, R[0].y, 0.0, 0.0))"),
                  "GET_GRADIENTS_H is the horizontal difference");
    const auto vertical = pixel_glsl_of(
        texture_program(0x08, 0xF0000000u | kIdentityDestination, selects));
    test::require(has(vertical, "dFdyFine(vec4(R[0].x, R[0].y, 0.0, 0.0))"),
                  "GET_GRADIENTS_V is the vertical difference");
    test::require(failure_reason_of(vertex_fetch_program(
                                        0x07, 0xF0000000u, selects),
                                    false) ==
                      "gradient in a vertex shader",
                  "a vertex shader has no neighbouring pixels");
}

void test_unestablished_instructions_keep_their_reasons() {
    std::vector<uint8_t> ring(8);
    put_word(ring, 4, (0x26u << 23) | (1u << 28) | (1u << 21) | 0x80000000u);
    test::require(failure_reason_of(ring, false) ==
                      "unsupported CF opcode 0x26",
                  "the ring write is not translated");
}

} // namespace

int main() {
    test_reached_mov_sample_pipeline_translates_to_spirv();
    test_reached_literal_and_dot4_forms_translate();
    test_reached_alu_nop_continues_to_program_end();
    test_reached_title_arithmetic_and_fetch4_translate();
    test_reached_integer_alu_forms_translate();
    test_alu_group_commits_after_all_lanes_execute();
    test_transcendental_alu_output_uses_previous_scalar();
    test_reciprocal_square_root_translates();
    test_uniform_block_source_records_compact_binding();
    test_reached_title_alu_frontier_translates();
    test_sample_lz_translates();
    test_sample_l_translates();
    test_integer_kill_discards_fragment();
    test_execute_mask_control_flow_translates();
    test_vertex_semantic_table_maps_semantic_to_gpr_plus_one();
    test_unmapped_fetch_semantics_are_ignored();
    test_vertex_fetch_endian_modes_match_cemu();
    test_vertex_stage_declares_a_uvec4_input_per_used_slot();
    test_vertex_parameter_export_goes_to_its_semantic_location();
    test_pixel_inputs_link_by_semantic_and_flat();
    test_every_exported_color_target_is_declared();
    test_semantic_ids_of_32_or_more_are_rejected();
    test_dot4_ieee_group_matches_dot4();
    test_dot4_result_is_scaled_and_clamped();
    test_integer_and_set_operations_translate();
    test_unary_operations_translate();
    test_address_register_moves_and_relative_sources();
    test_float_and_integer_kills_discard();
    test_unsupported_alu_op_reports_its_opcode();
    test_sample_with_bias_adds_the_register_bias();
    test_sample_destination_swizzle_and_mask();
    test_sample_offsets_are_in_half_texels();
    test_third_coordinate_tells_volumes_and_arrays_from_flat_textures();
    test_unsupported_texture_forms_have_stable_reasons();
    test_pixel_position_and_linear_inputs();
    test_export_swizzle_burst_and_mask();
    test_loop_runs_until_break();
    test_vertex_stage_reads_blocks_from_one_storage_buffer();
    test_static_block_reads_share_the_storage_buffer();
    test_block_fetch_honours_the_instruction_format();
    test_vertex_stage_adjusts_clip_space_depth();
    test_pixel_stage_tests_alpha_of_colour_zero();
    test_vertex_texture_sample_uses_an_explicit_level();
    test_depth_compare_sample_uses_a_shadow_sampler();
    test_cube_result_sampled_as_a_cube_map();
    test_cube_index_selects_from_a_cube_map_array();
    test_semantic_id_ff_is_unlinked();
    test_pixel_input_count_comes_from_the_interpolant_control();
    test_centroid_input_is_declared_centroid();
    test_fetch4_gathers_in_the_one_stage_path();
    test_scalar_function_variants_differ_in_their_clamps();
    test_multiply_returns_zero_for_a_zero_operand_unless_ieee();
    test_move_to_address_register_leaves_its_value_behind();
    test_alu_break_leaves_the_loop_when_the_predicate_fails();
    test_gradients_difference_neighbouring_pixels();
    test_unestablished_instructions_keep_their_reasons();
}
