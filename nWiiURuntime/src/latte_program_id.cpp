#include "runtime/latte_program_id.h"

#include "nl_shader.h"

namespace nwii::runtime {

LatteProgramId latte_program_id(uint8_t stage, std::span<const uint8_t> regs,
                                std::span<const uint8_t> program) {
    LatteProgramId id;
    nl_shader_program_id(stage, regs.data(), regs.size(), program.data(),
                         program.size(), id.data());
    return id;
}

}  // namespace nwii::runtime
