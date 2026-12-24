#pragma once

// The identity of a shader program: a hash of its stage, register block and
// microcode that does not depend on where the guest loaded it.

#include <array>
#include <cstdint>
#include <span>

namespace nwii::runtime {

using LatteProgramId = std::array<uint8_t, 16>;

// Stage numbers as the hash encodes them.
inline constexpr uint8_t kProgramStageVertex = 0;
inline constexpr uint8_t kProgramStagePixel = 2;

// `regs` is the pointer-free prefix of the shader descriptor (0xD0 bytes for a
// vertex shader, 0xA4 for a pixel shader) with every word big-endian.
LatteProgramId latte_program_id(uint8_t stage, std::span<const uint8_t> regs,
                                std::span<const uint8_t> program);

}  // namespace nwii::runtime
