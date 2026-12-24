#include "nwiiu/recomp/shader_identity.h"
#include "nwiiu/recomp/shader_translate.h"
#include "test_support.h"

namespace {
using namespace nwiiu::recomp;

void put_le32(std::vector<uint8_t>& bytes, size_t offset, uint32_t value) {
    for (size_t i = 0; i < 4; ++i) {
        bytes[offset + i] = static_cast<uint8_t>(value >> (8 * i));
    }
}

void put_be_word(std::vector<uint8_t>& regs, size_t index, uint32_t value) {
    for (size_t i = 0; i < 4; ++i) {
        regs[index * 4 + i] = static_cast<uint8_t>(value >> (24 - 8 * i));
    }
}

// One export of register 0, then end of program.
std::vector<uint8_t> export_program(uint32_t type, uint32_t base,
                                    uint32_t cf_opcode = 0x28) {
    std::vector<uint8_t> bytes(8);
    put_le32(bytes, 0, base | (type << 13));
    put_le32(bytes, 4,
             (cf_opcode << 23) | (1u << 28) | (1u << 21) | 0x80000000u |
                 (1u << 3) | (2u << 6) | (3u << 9));
    return bytes;
}

// ALU clause with one instruction of the given two-operand opcode, then a
// position export.
std::vector<uint8_t> alu_program(uint32_t op2) {
    std::vector<uint8_t> bytes(24);
    put_le32(bytes, 0, 2);
    put_le32(bytes, 4, (8u << 26) | 0x80000000u);
    put_le32(bytes, 8, 60u | (1u << 13));
    put_le32(bytes, 12,
             (0x28u << 23) | (1u << 28) | (1u << 21) | 0x80000000u |
                 (1u << 3) | (2u << 6) | (3u << 9));
    put_le32(bytes, 16, 0x80000000u);
    put_le32(bytes, 20, (op2 << 7) | (1u << 4));
    return bytes;
}

RawShader make_shader(Stage stage, std::vector<uint8_t> program,
                      uint32_t first_semantic_word = 0) {
    RawShader shader;
    shader.stage = stage;
    shader.regs.assign(stage == Stage::Vertex ? kVsRegsSize : kPsRegsSize, 0);
    if (stage == Stage::Vertex) {
        put_be_word(shader.regs, 3, 1);
        put_be_word(shader.regs, 4, first_semantic_word);
    } else {
        put_be_word(shader.regs, 2, 1);
        put_be_word(shader.regs, 5, first_semantic_word);
    }
    shader.program = std::move(program);
    shader.origin = "synthetic";
    return shader;
}

void test_coverage_groups_failures_by_reason() {
    const auto good_vertex = make_shader(Stage::Vertex, alu_program(0x00));
    std::vector<RawShader> corpus{
        good_vertex,
        good_vertex,  // the same ProgramId is translated once
        make_shader(Stage::Vertex, alu_program(0x7E), 1),
        make_shader(Stage::Vertex, alu_program(0x7E), 2),
        make_shader(Stage::Pixel, export_program(0, 0)),
        make_shader(Stage::Pixel, export_program(0, 0, 0x20), 3),
        make_shader(Stage::Pixel, export_program(0, 0), 40),
        make_shader(Stage::Pixel, export_program(0, 0), 0xFF),
    };

    const auto coverage = translate_corpus(corpus, 2);

    test::require(coverage.vertex.distinct == 3 &&
                      coverage.vertex.translated == 1 &&
                      coverage.vertex.failed == 2,
                  "vertex shaders are counted once per ProgramId");
    test::require(coverage.pixel.distinct == 4 &&
                      coverage.pixel.translated == 2 &&
                      coverage.pixel.failed == 2,
                  "pixel shaders are counted once per ProgramId");
    test::require(coverage.groups.size() == 3, "three distinct reasons");
    test::require(coverage.groups[0].reason == "unsupported ALU op2 0x7e" &&
                      coverage.groups[0].count == 2 &&
                      coverage.groups[0].vertex_count == 2 &&
                      coverage.groups[0].examples.size() == 2,
                  "the most frequent reason comes first, without offsets");
    test::require(coverage.groups[0].examples[0] ==
                      compute_program_id(Stage::Vertex, corpus[2].regs,
                                         corpus[2].program)
                          .hex(),
                  "examples are ProgramIds");
    test::require(coverage.groups[1].reason == "unsupported CF opcode 0x20" &&
                      coverage.groups[2].reason == "semantic id out of range" &&
                      coverage.groups[2].pixel_count == 1,
                  "less frequent reasons follow");
    test::require(coverage.pixel.semantic_out_of_range == 1 &&
                      coverage.pixel.highest_semantic == 40 &&
                      coverage.pixel.unused_semantic == 1,
                  "the highest semantic id is read from the registers");
}

void test_coverage_reports_resource_maxima() {
    std::vector<RawShader> corpus{
        make_shader(Stage::Vertex, alu_program(0x00)),
        make_shader(Stage::Pixel, export_program(0, 0)),
    };
    const auto coverage = translate_corpus(corpus, 1);
    test::require(coverage.pixel.most_color_outputs == 1 &&
                      coverage.pixel.most_samplers == 0 &&
                      coverage.vertex.sampling_shaders == 0,
                  "the maxima count what the shaders declare");
    test::require(coverage_report(coverage).find(
                      "resource maxima over translated shaders") !=
                      std::string::npos,
                  "the report has a maxima section");
}

void test_coverage_text_has_summary_and_groups() {
    std::vector<RawShader> corpus{
        make_shader(Stage::Vertex, alu_program(0x00)),
        make_shader(Stage::Pixel, export_program(0, 0, 0x20)),
    };

    const auto coverage = translate_corpus(corpus, 1);
    const std::string summary = coverage_summary(coverage);
    const std::string report = coverage_report(coverage);

    test::require(summary ==
                      "VS distinct=1 translated=1 failed=0  PS distinct=1 "
                      "translated=0 failed=1\n",
                  "summary line counts both stages");
    test::require(report.find("unsupported CF opcode 0x20") !=
                          std::string::npos &&
                      report.find("byte") == std::string::npos &&
                      report.find("highest semantic id") !=
                          std::string::npos,
                  "report lists reasons without locations");
}
}  // namespace

int main() {
    test_coverage_groups_failures_by_reason();
    test_coverage_reports_resource_maxima();
    test_coverage_text_has_summary_and_groups();
}
