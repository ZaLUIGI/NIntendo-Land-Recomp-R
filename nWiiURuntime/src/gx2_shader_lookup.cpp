#include "runtime/gx2_shader_lookup.h"

namespace nwii::runtime {
namespace {
constexpr uint32_t kNoProgramCounter = 0;

struct StageLayout {
    uint32_t regs_bytes;
    uint32_t size_offset;
    uint32_t pointer_offset;
};

bool layout_of(uint8_t stage, StageLayout& layout) {
    if (stage == kProgramStageVertex) {
        layout = {kVertexShaderRegsBytes, kVertexShaderProgramSizeOffset,
                  kVertexShaderProgramPointerOffset};
        return true;
    }
    if (stage == kProgramStagePixel) {
        layout = {kPixelShaderRegsBytes, kPixelShaderProgramSizeOffset,
                  kPixelShaderProgramPointerOffset};
        return true;
    }
    return false;
}

bool read_range(const GuestMemory& memory, uint32_t address, uint32_t size,
                std::vector<uint8_t>& bytes) {
    if (static_cast<uint64_t>(address) + size > uint64_t{1} << 32) {
        return false;
    }
    bytes.resize(size);
    try {
        memory.read_bytes(address, bytes, kNoProgramCounter);
    } catch (const GuestFault&) {
        return false;
    }
    return true;
}
}  // namespace

bool read_guest_shader(const GuestMemory& memory, uint8_t stage,
                       uint32_t address, GuestShader& shader,
                       std::string& error) {
    StageLayout layout{};
    if (!layout_of(stage, layout)) {
        error = "unknown shader stage";
        return false;
    }
    const uint32_t descriptor_bytes = layout.pointer_offset + 4;
    std::vector<uint8_t> descriptor;
    if (!read_range(memory, address, descriptor_bytes, descriptor)) {
        error = "shader structure is not readable";
        return false;
    }
    const auto word_at = [&](uint32_t offset) {
        return static_cast<uint32_t>(descriptor[offset]) << 24 |
               static_cast<uint32_t>(descriptor[offset + 1]) << 16 |
               static_cast<uint32_t>(descriptor[offset + 2]) << 8 |
               static_cast<uint32_t>(descriptor[offset + 3]);
    };
    const uint32_t program_size = word_at(layout.size_offset);
    const uint32_t program_address = word_at(layout.pointer_offset);
    if (program_size == 0 || program_size > kMaxShaderProgramBytes) {
        error = "shader program size is out of range";
        return false;
    }
    std::vector<uint8_t> program;
    if (program_address == 0 ||
        !read_range(memory, program_address, program_size, program)) {
        error = "shader program is not readable";
        return false;
    }
    descriptor.resize(layout.regs_bytes);
    shader.id = latte_program_id(stage, descriptor, program);
    shader.regs = std::move(descriptor);
    shader.program = std::move(program);
    return true;
}

}  // namespace nwii::runtime
