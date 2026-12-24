#pragma once

#include "nwiiu/recomp/shader_types.h"

#include <cstdint>
#include <string>
#include <vector>

namespace nwiiu::recomp {

struct ShaderPackBuild {
    std::vector<uint8_t> bytes;  // the pack file
    size_t distinct{};           // distinct vertex and pixel shaders seen
    size_t written{};
    size_t failed{};
};

// Translates every distinct ProgramId with the per-stage entry points and
// packs the ones that translate. `threads` of 0 means one per hardware thread.
ShaderPackBuild build_shader_pack(const std::vector<RawShader>& shaders,
                                  unsigned threads = 0);

std::string shader_pack_summary(const ShaderPackBuild& build);

}  // namespace nwiiu::recomp
