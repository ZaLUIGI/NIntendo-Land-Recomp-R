#pragma once

// Finding a shader program's identity from the GX2 shader structure the game
// hands to GX2SetVertexShader or GX2SetPixelShader.

#include "runtime/latte_program_id.h"
#include "runtime/memory.h"

#include <cstdint>
#include <string>
#include <vector>

namespace nwii::runtime {

// GX2VertexShader: the register block, then the program size and pointer.
inline constexpr uint32_t kVertexShaderRegsBytes = 0xD0;
inline constexpr uint32_t kVertexShaderProgramSizeOffset = 0xD0;
inline constexpr uint32_t kVertexShaderProgramPointerOffset = 0xD4;

// GX2PixelShader, the same way.
inline constexpr uint32_t kPixelShaderRegsBytes = 0xA4;
inline constexpr uint32_t kPixelShaderProgramSizeOffset = 0xA4;
inline constexpr uint32_t kPixelShaderProgramPointerOffset = 0xA8;

// The largest program a shader structure may declare.
inline constexpr uint32_t kMaxShaderProgramBytes = 4u * 1024u * 1024u;

struct GuestShader {
    LatteProgramId id{};
    std::vector<uint8_t> regs;     // the register block, big-endian as stored
    std::vector<uint8_t> program;  // the microcode, as stored
};

// `stage` is kProgramStageVertex or kProgramStagePixel. The structure and the
// program it points to are untrusted: on any bad size or unmapped range this
// returns false, says why in `error` and leaves `shader` alone.
bool read_guest_shader(const GuestMemory& memory, uint8_t stage,
                       uint32_t address, GuestShader& shader,
                       std::string& error);

}  // namespace nwii::runtime
