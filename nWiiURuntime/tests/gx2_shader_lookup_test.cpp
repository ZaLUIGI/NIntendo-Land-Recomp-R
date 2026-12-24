#include "runtime/gx2_shader_lookup.h"
#include "test_support.h"

#include <cstdint>
#include <string>
#include <vector>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kStructureAddress = 0x10000000;
constexpr uint32_t kProgramAddress = 0x10002000;
constexpr uint32_t kRegionBytes = 0x4000;

void put_be32(std::vector<uint8_t>& bytes, size_t offset, uint32_t value) {
    for (int i = 0; i < 4; ++i) {
        bytes[offset + i] = static_cast<uint8_t>(value >> (24 - 8 * i));
    }
}

std::vector<uint8_t> sample_program() {
    std::vector<uint8_t> program(48);
    for (size_t i = 0; i < program.size(); ++i) {
        program[i] = static_cast<uint8_t>(i * 7 + 3);
    }
    return program;
}

// A shader structure at kStructureAddress: register block, size, pointer.
struct Layout {
    uint32_t regs_bytes;
    uint32_t size_offset;
    uint32_t pointer_offset;
    uint8_t stage;
};

constexpr Layout kVertex{kVertexShaderRegsBytes, kVertexShaderProgramSizeOffset,
                         kVertexShaderProgramPointerOffset,
                         kProgramStageVertex};
constexpr Layout kPixel{kPixelShaderRegsBytes, kPixelShaderProgramSizeOffset,
                        kPixelShaderProgramPointerOffset, kProgramStagePixel};

std::vector<uint8_t> structure_bytes(const Layout& layout, uint32_t size,
                                     uint32_t pointer) {
    std::vector<uint8_t> bytes(layout.pointer_offset + 0x40);
    for (uint32_t i = 0; i < layout.regs_bytes; ++i) {
        bytes[i] = static_cast<uint8_t>(i * 5 + 1);
    }
    put_be32(bytes, layout.size_offset, size);
    put_be32(bytes, layout.pointer_offset, pointer);
    return bytes;
}

GuestMemory memory_with(const std::vector<uint8_t>& structure,
                        const std::vector<uint8_t>& program) {
    GuestMemory memory;
    memory.map(kStructureAddress, kRegionBytes, {true, true, false});
    memory.write_bytes(kStructureAddress, structure, 0);
    memory.write_bytes(kProgramAddress, program, 0);
    return memory;
}

void check_stage(const Layout& layout, const char* name) {
    const auto program = sample_program();
    const auto structure = structure_bytes(
        layout, static_cast<uint32_t>(program.size()), kProgramAddress);
    const auto memory = memory_with(structure, program);

    GuestShader shader;
    std::string error;
    test::require(read_guest_shader(memory, layout.stage, kStructureAddress,
                                    shader, error),
                  name);
    const std::vector<uint8_t> regs(structure.begin(),
                                    structure.begin() + layout.regs_bytes);
    test::require(shader.id == latte_program_id(layout.stage, regs, program),
                  "the id is the hash of the register block and the program");
    test::require(shader.regs == regs && shader.program == program,
                  "the bytes that were hashed come back");
}

void test_vertex_and_pixel_ids_match_the_hash_of_their_bytes() {
    check_stage(kVertex, "a vertex shader structure is read");
    check_stage(kPixel, "a pixel shader structure is read");
}

void test_the_stage_is_part_of_the_id() {
    const auto program = sample_program();
    const auto memory = memory_with(
        structure_bytes(kPixel, static_cast<uint32_t>(program.size()),
                        kProgramAddress),
        program);
    GuestShader shader;
    std::string error;
    test::require(
        read_guest_shader(memory, kProgramStagePixel, kStructureAddress,
                          shader, error) &&
            shader.id != latte_program_id(kProgramStageVertex, shader.regs,
                                          shader.program),
        "the same bytes under the other stage have another id");
}

std::string failure(const Layout& layout, uint32_t size, uint32_t pointer,
                    uint32_t address = kStructureAddress) {
    const auto program = sample_program();
    const auto memory =
        memory_with(structure_bytes(layout, size, pointer), program);
    GuestShader shader;
    shader.program = {1, 2, 3};
    std::string error;
    test::require(!read_guest_shader(memory, layout.stage, address, shader,
                                     error) &&
                      shader.program == std::vector<uint8_t>{1, 2, 3},
                  "a bad structure fails and leaves the result alone");
    return error;
}

void test_bad_sizes_and_pointers_fail_cleanly() {
    for (const Layout& layout : {kVertex, kPixel}) {
        test::require(failure(layout, 0, kProgramAddress) ==
                          "shader program size is out of range",
                      "a zero size is refused");
        test::require(failure(layout, kMaxShaderProgramBytes + 1,
                              kProgramAddress) ==
                          "shader program size is out of range",
                      "a huge size is refused");
        test::require(failure(layout, 48, 0) ==
                          "shader program is not readable",
                      "a null program pointer is refused");
        test::require(failure(layout, 48, 0x20000000) ==
                          "shader program is not readable",
                      "an unmapped program pointer is refused");
        test::require(failure(layout, 0x8000, kProgramAddress) ==
                          "shader program is not readable",
                      "a program running past the mapping is refused");
        test::require(failure(layout, 0x10, 0xFFFFFFF8u) ==
                          "shader program is not readable",
                      "a program wrapping the address space is refused");
        test::require(failure(layout, 48, kProgramAddress, 0x30000000) ==
                          "shader structure is not readable",
                      "an unmapped structure is refused");
        test::require(failure(layout, 48, kProgramAddress,
                              kStructureAddress + kRegionBytes - 8) ==
                          "shader structure is not readable",
                      "a structure cut off by the end of memory is refused");
    }
    GuestShader shader;
    std::string error;
    test::require(!read_guest_shader(GuestMemory{}, 1, kStructureAddress,
                                     shader, error) &&
                      error == "unknown shader stage",
                  "a stage other than vertex or pixel is refused");
}
}  // namespace

int main() {
    test_vertex_and_pixel_ids_match_the_hash_of_their_bytes();
    test_the_stage_is_part_of_the_id();
    test_bad_sizes_and_pointers_fail_cleanly();
    return 0;
}
