#pragma once

// A pack of translated Latte shaders: SPIR-V and the lists a renderer needs to
// bind it, found again by the ProgramId of the guest shader.
//
// Layout, every integer a little-endian 32-bit word:
//   header   magic, version, shader count, file size in bytes
//   index    per shader, ascending by id: 16 id bytes, stage, record offset
//   records  per shader: the counts of spirv words, vertex input slots,
//            exports (output semantics of a vertex shader, colour targets of
//            a pixel shader), pixel inputs, samplers and blocks, then the
//            arrays in that order (slot and semantic pairs; pixel input
//            semantic and flags; sampler unit and kind)

#include "runtime/latte_program_id.h"
#include "runtime/latte_shader.h"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <vector>

namespace nwii::runtime {

struct LatteVertexShaderView {
    std::span<const uint32_t> spirv;
    std::span<const LatteVertexSlot> input_slots;
    std::span<const uint32_t> output_semantics;
    std::span<const LatteSamplerEntry> samplers;
    std::span<const uint32_t> uniform_blocks;
};

struct LattePixelShaderView {
    std::span<const uint32_t> spirv;
    std::span<const LattePixelInput> inputs;
    std::span<const uint32_t> color_outputs;
    std::span<const LatteSamplerEntry> samplers;
    std::span<const uint32_t> uniform_blocks;
};

class LatteShaderPackWriter {
public:
    // The ids must differ; serialize() rejects a repeat.
    void add_vertex(const LatteProgramId& id, const LatteVertexStage& stage);
    void add_pixel(const LatteProgramId& id, const LattePixelStage& stage);

    std::vector<uint8_t> serialize() const;

private:
    struct Entry {
        LatteProgramId id{};
        uint8_t stage{};
        std::vector<uint32_t> spirv;
        std::vector<uint32_t> slots;      // slot, semantic pairs
        std::vector<uint32_t> exports;    // output semantics or colour targets
        std::vector<uint32_t> inputs;     // semantic, flags pairs
        std::vector<uint32_t> samplers;   // unit, kind pairs
        std::vector<uint32_t> blocks;
    };
    std::vector<Entry> entries_;
};

class LatteShaderPack {
public:
    LatteShaderPack() = default;
    // The records view into `words_`, so a copy would point at the original.
    LatteShaderPack(const LatteShaderPack&) = delete;
    LatteShaderPack& operator=(const LatteShaderPack&) = delete;
    LatteShaderPack(LatteShaderPack&&) = default;
    LatteShaderPack& operator=(LatteShaderPack&&) = default;

    // Every size and offset is checked; on failure `error` says why and the
    // pack stays empty.
    bool parse(std::span<const uint8_t> bytes, std::string& error);
    bool load_file(const std::filesystem::path& path, std::string& error);

    size_t size() const { return records_.size(); }
    std::optional<LatteVertexShaderView>
    find_vertex(const LatteProgramId& id) const;
    std::optional<LattePixelShaderView>
    find_pixel(const LatteProgramId& id) const;

private:
    struct Record {
        LatteProgramId id{};
        uint8_t stage{};
        std::span<const uint32_t> spirv;
        std::vector<LatteVertexSlot> slots;
        std::vector<uint32_t> exports;
        std::vector<LattePixelInput> inputs;
        std::vector<LatteSamplerEntry> samplers;
        std::vector<uint32_t> blocks;
    };
    const Record* find(const LatteProgramId& id, uint8_t stage) const;

    std::vector<uint32_t> words_;  // the file, so SPIR-V can be viewed in place
    std::vector<Record> records_;  // ascending by id
};

}  // namespace nwii::runtime
