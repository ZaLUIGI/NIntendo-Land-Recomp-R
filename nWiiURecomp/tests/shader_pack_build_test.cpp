#include "nwiiu/recomp/shader_identity.h"
#include "nwiiu/recomp/shader_pack_build.h"
#include "runtime/latte_program_id.h"
#include "runtime/latte_shader_pack.h"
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

RawShader make_shader(Stage stage, std::vector<uint8_t> program,
                      uint32_t first_semantic = 0) {
    RawShader shader;
    shader.stage = stage;
    shader.regs.assign(stage == Stage::Vertex ? 0xD0 : 0xA4, 0);
    if (stage == Stage::Vertex) {
        put_be_word(shader.regs, 3, 1);
        put_be_word(shader.regs, 4, first_semantic);
    } else {
        put_be_word(shader.regs, 2, 1);
        put_be_word(shader.regs, 5, first_semantic);
    }
    shader.program = std::move(program);
    shader.origin = "synthetic";
    return shader;
}

nwii::runtime::LatteProgramId runtime_id(const RawShader& shader) {
    return nwii::runtime::latte_program_id(static_cast<uint8_t>(shader.stage),
                                           shader.regs, shader.program);
}

void test_runtime_and_extractor_agree_on_the_program_id() {
    const auto vertex = make_shader(Stage::Vertex, export_program(1, 60));
    const auto pixel = make_shader(Stage::Pixel, export_program(0, 0), 5);
    for (const RawShader* shader : {&vertex, &pixel}) {
        const auto theirs =
            compute_program_id(shader->stage, shader->regs, shader->program);
        test::require(theirs.bytes == runtime_id(*shader),
                      "both sides hash the same bytes to the same id");
    }
}

void test_built_pack_finds_each_translated_shader() {
    const auto vertex = make_shader(Stage::Vertex, export_program(1, 60));
    const auto pixel = make_shader(Stage::Pixel, export_program(0, 0), 5);
    const auto broken = make_shader(Stage::Pixel, export_program(0, 0, 0x20));
    const std::vector<RawShader> corpus{pixel, vertex, vertex, broken};

    const ShaderPackBuild build = build_shader_pack(corpus, 2);
    test::require(build.distinct == 3 && build.written == 2 &&
                      build.failed == 1,
                  "the failed shader is counted and left out");
    test::require(shader_pack_summary(build) ==
                      "distinct=3 written=2 failed=1 bytes=" +
                          std::to_string(build.bytes.size()) + "\n",
                  "the summary line counts every outcome");

    nwii::runtime::LatteShaderPack pack;
    std::string error;
    test::require(pack.parse(build.bytes, error) && pack.size() == 2,
                  "the built pack parses");
    const auto found_vertex = pack.find_vertex(runtime_id(vertex));
    const auto found_pixel = pack.find_pixel(runtime_id(pixel));
    test::require(found_vertex && found_pixel &&
                      found_vertex->spirv[0] == 0x07230203u &&
                      found_pixel->inputs.size() == 1 &&
                      found_pixel->inputs[0].semantic == 5 &&
                      found_pixel->color_outputs.size() == 1,
                  "the lookups return the translated shaders");
    test::require(!pack.find_pixel(runtime_id(broken)),
                  "a shader that failed to translate is not in the pack");
}

}  // namespace

int main() {
    test_runtime_and_extractor_agree_on_the_program_id();
    test_built_pack_finds_each_translated_shader();
}
