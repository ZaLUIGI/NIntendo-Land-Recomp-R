#include "runtime/latte_shader_pack.h"
#include "test_support.h"

#include <algorithm>
#include <cstdint>
#include <string>
#include <vector>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kSpirvMagic = 0x07230203;

LatteProgramId make_id(uint8_t first) {
    LatteProgramId id{};
    id[0] = first;
    id[15] = static_cast<uint8_t>(first * 3);
    return id;
}

std::vector<uint32_t> fake_spirv(uint32_t tag) {
    return {kSpirvMagic, 0x00010000, 0, 8, 0, tag};
}

LatteVertexStage vertex_stage() {
    LatteVertexStage stage;
    stage.spirv = fake_spirv(1);
    stage.input_slots = {{0, 5}, {2, 7}};
    stage.output_semantics = {3, 9};
    stage.samplers = {{4, LatteSamplerKind::Plain2D}};
    stage.uniform_blocks = {1, 6};
    return stage;
}

LattePixelStage pixel_stage() {
    LattePixelStage stage;
    stage.spirv = fake_spirv(2);
    stage.inputs = {{3, 1, true, false, false, false},
                    {9, 0, false, true, true, false},
                    {0, 0, false, false, false, true}};
    stage.color_outputs = {0, 1};
    stage.samplers = {{0, LatteSamplerKind::Plain2D},
                      {0, LatteSamplerKind::DepthCompare2D},
                      {2, LatteSamplerKind::Cube}};
    stage.uniform_blocks = {2};
    return stage;
}

std::vector<uint8_t> sample_pack() {
    LatteShaderPackWriter writer;
    writer.add_pixel(make_id(9), pixel_stage());
    writer.add_vertex(make_id(4), vertex_stage());
    writer.add_vertex(make_id(200), LatteVertexStage{fake_spirv(3), {}, {}, {}, {}, {}, false});
    return writer.serialize();
}

bool parses(const std::vector<uint8_t>& bytes) {
    LatteShaderPack pack;
    std::string error;
    return pack.parse(bytes, error);
}

void put_word(std::vector<uint8_t>& bytes, size_t word, uint32_t value) {
    for (size_t i = 0; i < 4; ++i) {
        bytes[word * 4 + i] = static_cast<uint8_t>(value >> (8 * i));
    }
}

void test_pack_reads_back_what_was_written() {
    const auto bytes = sample_pack();
    LatteShaderPack pack;
    std::string error;
    test::require(pack.parse(bytes, error) && pack.size() == 3,
                  "a written pack parses");

    const auto vertex = pack.find_vertex(make_id(4));
    const auto expected = vertex_stage();
    test::require(vertex.has_value() &&
                      std::equal(vertex->spirv.begin(), vertex->spirv.end(),
                                 expected.spirv.begin(), expected.spirv.end()) &&
                      vertex->output_semantics.size() == 2 &&
                      vertex->output_semantics[1] == 9 &&
                      vertex->input_slots.size() == 2 &&
                      vertex->input_slots[1].slot == 2 &&
                      vertex->input_slots[1].semantic == 7 &&
                      vertex->samplers.size() == 1 &&
                      vertex->samplers[0] == expected.samplers[0] &&
                      vertex->uniform_blocks.size() == 2 &&
                      vertex->uniform_blocks[1] == 6,
                  "a vertex shader reads back equal");

    const auto pixel = pack.find_pixel(make_id(9));
    const auto wanted = pixel_stage();
    test::require(pixel.has_value() && pixel->inputs.size() == 3 &&
                      pixel->inputs[0].semantic == 3 &&
                      pixel->inputs[0].default_value == 1 &&
                      pixel->inputs[0].flat && !pixel->inputs[0].linear &&
                      pixel->inputs[1].linear && pixel->inputs[1].centroid &&
                      pixel->inputs[2].position &&
                      pixel->color_outputs.size() == 2 &&
                      pixel->samplers.size() == 3 &&
                      pixel->samplers[1] == wanted.samplers[1] &&
                      pixel->samplers[2].kind == LatteSamplerKind::Cube &&
                      pixel->uniform_blocks.size() == 1,
                  "a pixel shader reads back equal");
}

void test_lookup_hits_and_misses() {
    const auto bytes = sample_pack();
    LatteShaderPack pack;
    std::string error;
    test::require(pack.parse(bytes, error), "the pack parses");
    test::require(pack.find_vertex(make_id(200)).has_value() &&
                      pack.find_pixel(make_id(9)).has_value(),
                  "every stored id is found");
    test::require(!pack.find_vertex(make_id(5)).has_value() &&
                      !pack.find_pixel(make_id(5)).has_value(),
                  "an unknown id is a miss");
    test::require(!pack.find_pixel(make_id(4)).has_value() &&
                      !pack.find_vertex(make_id(9)).has_value(),
                  "an id is only found as the stage it was stored for");
}

void test_truncated_packs_are_rejected() {
    const auto bytes = sample_pack();
    bool all_rejected = true;
    for (size_t length = 0; length < bytes.size(); ++length) {
        const std::vector<uint8_t> shorter(bytes.begin(),
                                           bytes.begin() + length);
        all_rejected = all_rejected && !parses(shorter);
    }
    test::require(all_rejected, "every proper prefix of a pack is rejected");
    auto longer = bytes;
    longer.insert(longer.end(), 4, 0);
    test::require(!parses(longer), "trailing bytes are rejected");
}

void test_corrupted_packs_are_rejected() {
    const auto good = sample_pack();
    const struct {
        size_t word;
        uint32_t value;
        const char* what;
    } cases[] = {
        {0, 0x12345678, "a wrong magic"},
        {1, 1, "a pack made with older conventions"},
        {1, 4, "an unknown version"},
        {2, 0xFFFFFFFF, "a shader count past the file"},
        {2, 1u << 24, "an absurd shader count"},
        {3, 0, "a wrong file size"},
        {4 + 4, 7, "an unknown stage"},
        {4 + 5, 4, "an unaligned record offset"},
        {4 + 5, 0xFFFFFF00u, "a record offset past the file"},
        {4 + 5, 8, "a record offset inside the header"},
    };
    for (const auto& item : cases) {
        auto bytes = good;
        put_word(bytes, item.word, item.value);
        test::require(!parses(bytes), item.what);
    }

    auto unsorted = good;
    std::swap_ranges(unsorted.begin() + 16, unsorted.begin() + 32,
                     unsorted.begin() + 40);
    test::require(!parses(unsorted), "an unsorted index is rejected");

    const size_t first_record =
        (4 + 3 * 6) * sizeof(uint32_t);
    for (size_t count = 0; count < 6; ++count) {
        auto bytes = good;
        put_word(bytes, first_record / 4 + count, 0x7FFFFFFF);
        test::require(!parses(bytes), "a count past the file is rejected");
    }
    auto no_spirv = good;
    put_word(no_spirv, first_record / 4 + 6, 0);
    test::require(!parses(no_spirv), "a record without SPIR-V is rejected");
}

void test_flipping_any_byte_never_crashes() {
    const auto good = sample_pack();
    for (size_t i = 0; i < good.size(); ++i) {
        for (const uint8_t value : {uint8_t{0x00}, uint8_t{0xFF}}) {
            auto bytes = good;
            bytes[i] = value;
            LatteShaderPack pack;
            std::string error;
            if (pack.parse(bytes, error)) {
                for (uint8_t first = 0; first < 255; first += 17) {
                    static_cast<void>(pack.find_vertex(make_id(first)));
                    static_cast<void>(pack.find_pixel(make_id(first)));
                }
            }
        }
    }
    test::require(true, "damaged packs are parsed or refused without a crash");
}

void test_repeated_ids_cannot_be_written() {
    LatteShaderPackWriter writer;
    writer.add_vertex(make_id(1), vertex_stage());
    writer.add_pixel(make_id(1), pixel_stage());
    bool thrown = false;
    try {
        static_cast<void>(writer.serialize());
    } catch (const std::invalid_argument&) {
        thrown = true;
    }
    test::require(thrown, "two shaders with one id are refused");
}

void test_program_id_depends_on_stage_and_bytes() {
    const std::vector<uint8_t> regs(0xD0, 7);
    const std::vector<uint8_t> program{1, 2, 3, 4, 5, 6, 7, 8};
    const auto a = latte_program_id(kProgramStageVertex, regs, program);
    test::require(a == latte_program_id(kProgramStageVertex, regs, program),
                  "the id is repeatable");
    test::require(a != latte_program_id(kProgramStagePixel, regs, program),
                  "the stage is part of the id");
    auto other = program;
    other[3] ^= 1;
    test::require(a != latte_program_id(kProgramStageVertex, regs, other),
                  "the program is part of the id");
}

}  // namespace

int main() {
    test_pack_reads_back_what_was_written();
    test_lookup_hits_and_misses();
    test_truncated_packs_are_rejected();
    test_corrupted_packs_are_rejected();
    test_flipping_any_byte_never_crashes();
    test_repeated_ids_cannot_be_written();
    test_program_id_depends_on_stage_and_bytes();
    return 0;
}
