#pragma once

// Latte (R700) shader translation: R700 microcode -> GLSL 4.50 -> SPIR-V
// (shaderc). Unsupported instructions throw LatteShaderError: a short stable
// reason first, then the stage, instruction offset and raw words.

#include <array>
#include <cstdint>
#include <span>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace nwii::runtime {

struct LatteVertexInput {
    uint32_t semantic{};      // fetch-shader SEMANTIC_ID (GLSL in location)
    uint32_t buffer{};        // GX2 attribute buffer slot
    uint32_t offset{};        // byte offset within the vertex
    uint32_t data_format{};   // SQ_DATA_FORMAT
    uint32_t num_format{};    // SQ_NUM_FORMAT (norm/int/scaled)
    bool is_signed{};         // FORMAT_COMP_SIGNED
    std::array<uint32_t, 4> dst_sel{};  // SQ_SEL destination swizzle
    uint32_t endian{};        // SQ_ENDIAN swap applied by the fetch
    bool per_instance{};      // steps with the instance, not the vertex
    uint32_t step_rate{1};    // instances per element when per_instance
};

struct LatteShaderInput {
    // Register arrays are host-endian words decoded from the big-endian
    // GX2VertexShader/GX2PixelShader `regs` blobs.
    std::span<const uint32_t> vs_regs;
    std::span<const uint8_t> vs_program;
    std::span<const uint32_t> ps_regs;
    std::span<const uint8_t> ps_program;
    std::span<const uint8_t> fetch_program;
};

struct LatteUniformBlockRef {
    uint32_t block{};
    uint32_t vector{};

    bool operator==(const LatteUniformBlockRef&) const = default;
};

struct LatteTranslation {
    std::vector<uint32_t> vertex_spirv;
    std::vector<uint32_t> fragment_spirv;
    std::vector<LatteVertexInput> vertex_inputs;
    std::vector<uint32_t> ps_sampler_slots;  // reached PS texture resource ids
    std::vector<LatteUniformBlockRef> vertex_uniform_blocks;
    std::vector<LatteUniformBlockRef> fragment_uniform_blocks;
    std::string vertex_glsl;    // diagnostics / tests
    std::string fragment_glsl;  // diagnostics / tests
};

class LatteShaderError : public std::runtime_error {
public:
    LatteShaderError(std::string reason, const std::string& where)
        : std::runtime_error(where.empty() ? reason
                                           : reason + " (" + where + ")"),
          reason_(std::move(reason)) {}

    const std::string& reason() const { return reason_; }

private:
    std::string reason_;
};

// Result of translating one vertex shader on its own. Inputs are
// `layout(location = slot) in uvec4`: the four 32-bit words the fetch shader
// leaves in the attribute's register, converted and swizzled already.
struct LatteVertexSlot {
    uint32_t slot{};      // index in the SQ_VTX_SEMANTIC table, GLSL location
    uint32_t semantic{};  // semantic id stored in that table entry
};

enum class LatteSamplerKind : uint8_t {
    Plain2D,
    DepthCompare2D,  // sampler2DShadow
    Cube,            // samplerCube
    CubeArray,       // samplerCubeArray
    Volume,          // sampler3D
    Array2D,         // sampler2DArray
};

// A texture unit seen through one sampler kind; a unit sampled in two kinds
// has two entries. The binding is the entry's index in the stage's list.
struct LatteSamplerEntry {
    uint32_t unit{};
    LatteSamplerKind kind{};

    bool operator==(const LatteSamplerEntry&) const = default;
};

struct LatteVertexStage {
    std::vector<uint32_t> spirv;
    std::string glsl;  // diagnostics / tests
    std::vector<LatteVertexSlot> input_slots;
    std::vector<uint32_t> output_semantics;  // parameter exports, by location
    std::vector<LatteSamplerEntry> samplers;
    std::vector<uint32_t> uniform_blocks;    // block ids read, ascending
    bool computed_block_index{};             // some block read uses a fetch
};

struct LattePixelInput {
    uint32_t semantic{};       // SPI_PS_INPUT_CNTL SEMANTIC, GLSL location
    uint32_t default_value{};  // SPI_PS_INPUT_CNTL DEFAULT_VAL
    bool flat{};
    bool linear{};    // SEL_LINEAR: interpolated without perspective
    bool centroid{};  // SEL_CENTROID
    bool position{};  // not a vertex output: the fragment position
};

struct LattePixelStage {
    std::vector<uint32_t> spirv;
    std::string glsl;  // diagnostics / tests
    std::vector<LattePixelInput> inputs;     // input i lands in register i
    std::vector<uint32_t> color_outputs;     // exported colour targets
    std::vector<LatteSamplerEntry> samplers;
    std::vector<uint32_t> uniform_blocks;    // block ids read, ascending
    bool computed_block_index{};             // some block read uses a fetch
};

uint32_t decode_latte_vertex_word(uint32_t word, uint32_t endian);

// SDL_GPU SPIR-V binding conventions used by the emitted GLSL:
//   VS uniforms:  layout(std140, set=1, binding=0) uniform VsRegs {vec4 c[256];}
//   PS uniforms:  layout(std140, set=3, binding=0) uniform PsRegs {vec4 c[256];}
//   PS samplers:  layout(set=2, binding=<index into ps_sampler_slots>)
LatteTranslation translate_latte(const LatteShaderInput& input);

// Bindings and uniforms of the one-stage entry points (SDL_GPU conventions):
//   VS uniforms:  layout(std140, set=1, binding=0) uniform VsRegs
//                 {vec4 c[256];}
//                 layout(std140, set=1, binding=1) uniform VsDraw
//                 {ivec4 block_base[4]; vec4 clip_adjust;}
//   PS uniforms:  layout(std140, set=3, binding=0) uniform PsRegs
//                 {vec4 c[256];}
//                 layout(std140, set=3, binding=1) uniform PsDraw
//                 {ivec4 block_base[4]; vec4 alpha_test;}
//   c            the stage's register constants, as the guest set them
//   block_base   first vec4 of block k in the stage's block buffer, at
//                [k / 4][k % 4]
//   clip_adjust  the vertex shader ends with
//                z = z * clip_adjust.x + w * clip_adjust.y, so the renderer
//                picks the depth convention per draw
//   alpha_test   x is the compare function (0 never, 1 less, 2 equal,
//                3 less or equal, 4 greater, 5 not equal, 6 greater or
//                equal, 7 always), y the reference; a fragment whose colour 0
//                alpha fails is discarded, and a shader that exports no
//                colour 0 is not tested
//   samplers:     VS set=0, PS set=2, binding = index into `samplers`
//   uniform blocks: one read-only storage buffer of vec4 holding every block
//                 the stage reads, VS set=0 (VsBlocks), PS set=2 (PsBlocks),
//                 binding = number of sampler entries. The buffer holds the
//                 blocks' bytes exactly as they sit in guest memory, so a
//                 word is read with no swap; a fetch's own byte-order field
//                 is applied on top of that.
//   vertex inputs: `layout(location = slot) in uvec4`, the four register
//                 words of the attribute
//   varyings:     location = semantic id, in the vertex outputs and the pixel
//                 inputs; pixel colour targets at location = target

// One stage at a time, from the stage's register block and program alone.
// Vertex outputs and pixel inputs both sit at `location = semantic id`, so the
// stages link without knowing each other; the uniform and sampler bindings are
// the ones above. Register arrays are host-endian words.
LatteVertexStage translate_latte_vertex(std::span<const uint32_t> regs,
                                        std::span<const uint8_t> program);
LattePixelStage translate_latte_pixel(std::span<const uint32_t> regs,
                                      std::span<const uint8_t> program);

}  // namespace nwii::runtime
