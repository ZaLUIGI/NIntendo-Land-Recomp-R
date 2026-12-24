#pragma once

#include "nwiiu/recomp/shader_types.h"

#include <cstdint>
#include <string>
#include <vector>

namespace nwiiu::recomp {

struct StageCoverage {
    size_t distinct{};
    size_t translated{};
    size_t failed{};
    uint32_t highest_semantic{};     // the unused marker 0xFF excluded
    size_t semantic_out_of_range{};  // shaders naming an id >= 32, not 0xFF
    size_t unused_semantic{};        // shaders naming the unused marker

    // Over the shaders that translated.
    size_t most_samplers{};
    size_t plain_samplers{};
    size_t depth_compare_samplers{};
    size_t cube_samplers{};
    size_t layered_samplers{};
    size_t most_blocks{};
    size_t computed_block_shaders{};
    size_t most_color_outputs{};
    size_t most_input_slots{};
    size_t sampling_shaders{};
};

struct FailureGroup {
    std::string reason;
    size_t count{};
    size_t vertex_count{};
    size_t pixel_count{};
    std::vector<std::string> examples;  // ProgramIds, at most three
};

struct TranslateCoverage {
    StageCoverage vertex;
    StageCoverage pixel;
    std::vector<FailureGroup> groups;  // most frequent first
};

// Translates every distinct ProgramId once with the per-stage entry points.
// `threads` of 0 means one per hardware thread.
TranslateCoverage translate_corpus(const std::vector<RawShader>& shaders,
                                   unsigned threads = 0);

// The distinct vertex and pixel shaders of a corpus, first of each ProgramId;
// `ids` receives their hex ProgramIds in the same order.
std::vector<const RawShader*>
distinct_shaders(const std::vector<RawShader>& shaders,
                 std::vector<std::string>& ids);

std::vector<uint32_t> register_words(const std::vector<uint8_t>& regs);

std::string coverage_summary(const TranslateCoverage& coverage);
std::string coverage_report(const TranslateCoverage& coverage);

}  // namespace nwiiu::recomp
