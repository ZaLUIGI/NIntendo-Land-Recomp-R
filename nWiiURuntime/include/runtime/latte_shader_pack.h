#pragma once

// A pack of translated Latte shaders: SPIR-V and the lists a renderer needs to
// bind it, found again by the ProgramId of the guest shader. The file layout is
// described in rust-nl/nl-shader/src/pack.rs.

#include "runtime/latte_program_id.h"
#include "runtime/latte_shader.h"

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <vector>

struct NlShaderPack;
struct NlShaderPackWriter;

namespace nwii::runtime {

// The spans point into the pack.
struct LatteVertexShaderView {
    std::span<const uint32_t> spirv;
    std::vector<LatteVertexSlot> input_slots;
    std::span<const uint32_t> output_semantics;
    std::vector<LatteSamplerEntry> samplers;
    std::span<const uint32_t> uniform_blocks;
};

struct LattePixelShaderView {
    std::span<const uint32_t> spirv;
    std::vector<LattePixelInput> inputs;
    std::span<const uint32_t> color_outputs;
    std::vector<LatteSamplerEntry> samplers;
    std::span<const uint32_t> uniform_blocks;
};

class LatteShaderPackWriter {
public:
    LatteShaderPackWriter();

    // The ids must differ; serialize() rejects a repeat.
    void add_vertex(const LatteProgramId& id, const LatteVertexStage& stage);
    void add_pixel(const LatteProgramId& id, const LattePixelStage& stage);

    std::vector<uint8_t> serialize() const;

private:
    struct Free {
        void operator()(NlShaderPackWriter* writer) const;
    };
    std::unique_ptr<NlShaderPackWriter, Free> writer_;
};

class LatteShaderPack {
public:
    // Every size and offset is checked; on failure `error` says why and the
    // pack stays empty.
    bool parse(std::span<const uint8_t> bytes, std::string& error);
    bool load_file(const std::filesystem::path& path, std::string& error);

    size_t size() const;
    std::optional<LatteVertexShaderView>
    find_vertex(const LatteProgramId& id) const;
    std::optional<LattePixelShaderView>
    find_pixel(const LatteProgramId& id) const;

private:
    struct Free {
        void operator()(NlShaderPack* pack) const;
    };
    std::unique_ptr<NlShaderPack, Free> pack_;
};

}  // namespace nwii::runtime
