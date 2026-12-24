#pragma once

// Internal to the Latte shader translator: the per-stage GLSL body emitter.

#include "runtime/latte_shader.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <set>
#include <span>
#include <sstream>
#include <string>
#include <vector>

namespace nwii::runtime::latte {

inline constexpr std::array<const char*, 4> kChannel{"x", "y", "z", "w"};

uint32_t word(std::span<const uint8_t> bytes, size_t offset,
              const char* stage);
std::string hex(uint32_t value);
std::string selected(const std::string& value, uint32_t selection);
void add_unique(std::vector<uint32_t>& values, uint32_t value);

// Writes `value` (a vec4 expression) to the register channels the four
// selections choose; a masked selection leaves its channel alone.
void write_selected(std::ostringstream& output, const std::string& target,
                    const std::string& value, uint32_t selections);

// LOD bias field and half-texel offsets of a texture instruction as GLSL.
std::string lod_bias_text(uint32_t field);
std::string texel_offset_text(uint32_t w2, size_t offset, uint32_t w0,
                              const char* stage);

// GLSL name and type of the sampler variable for an entry.
std::string sampler_variable(const LatteSamplerEntry& entry);
const char* sampler_glsl_type(LatteSamplerKind kind);

inline constexpr uint32_t kTexVertexFetch = 0x00;
inline constexpr uint32_t kTexGetGradientsH = 0x07;
inline constexpr uint32_t kTexGetGradientsV = 0x08;
inline constexpr uint32_t kTexSetCubeIndex = 0x0E;
inline constexpr uint32_t kTexFetch4 = 0x0F;
inline constexpr uint32_t kTexSample = 0x10;
inline constexpr uint32_t kTexSampleLevel = 0x11;
inline constexpr uint32_t kTexSampleLevelBias = 0x12;
inline constexpr uint32_t kTexSampleLevelZero = 0x13;
inline constexpr uint32_t kTexSampleCompare = 0x18;

// Throws LatteShaderError; `where` is built from the stage and raw words.
[[noreturn]] void fail(const std::string& reason);
[[noreturn]] void fail(const std::string& reason, const char* stage,
                       size_t offset, uint32_t first, uint32_t second);

struct AluInstruction {
    uint32_t w0{};
    uint32_t w1{};
    size_t offset{};
};

// GLSL helper functions the emitted body can call.
enum Helper : uint32_t {
    kHelperByteSwap = 1u << 0,
    kHelperLegacyMultiply = 1u << 1,
    kHelperFlushInfinity = 1u << 2,
    kHelperCubeLanes = 1u << 3,
    kHelperCubeDirection = 1u << 4,
};

class Emitter {
public:
    Emitter(const char* stage, std::span<const uint8_t> program)
        : stage_(stage), program_(program) {}

    // Maps each vertex parameter export to the location of its semantic id
    // instead of its own index.
    void link_by_semantic(std::vector<uint32_t> param_semantics) {
        param_semantics_ = std::move(param_semantics);
        by_semantic_ = true;
    }

    // The conventions of the one-stage entry points: uniform blocks in one
    // storage buffer, sampler entries with a kind, and the hardware's
    // behaviour where the shared path approximates it.
    void use_stage_conventions() { per_stage_ = true; }

    void emit(std::ostringstream& output);

    // GLSL functions the emitted body calls; goes before main().
    std::string helper_functions() const;

    const std::vector<LatteSamplerEntry>& sampler_entries() const {
        return sampler_entries_;
    }
    std::vector<uint32_t> block_ids() const;
    bool computed_block_index() const { return computed_block_index_; }
    const std::vector<uint32_t>& samplers() const { return samplers_; }
    const std::vector<LatteUniformBlockRef>& uniform_blocks() const {
        return uniform_blocks_;
    }
    const std::vector<uint32_t>& output_semantics() const {
        return output_semantics_;
    }
    const std::vector<uint32_t>& color_outputs() const {
        return color_outputs_;
    }

private:
    bool is_pixel() const { return std::string{stage_} == "pixel"; }

    void emit_loop(std::ostringstream& output, uint32_t opcode,
                   size_t cf_offset, uint32_t w0, uint32_t w1);
    void emit_texture(std::ostringstream& output, uint32_t address,
                      uint32_t cf);
    std::string texture_fetch(size_t offset, uint32_t w0, uint32_t w1,
                              uint32_t w2);
    void check_sample_unit(size_t offset, uint32_t w0, uint32_t w1,
                           uint32_t w2) const;
    void check_sample_fields(size_t offset, uint32_t w0, uint32_t w1,
                             uint32_t w2) const;
    std::string stage_texture_fetch(size_t offset, uint32_t w0, uint32_t w1,
                                    uint32_t w2);
    void emit_cube_index(std::ostringstream& output, size_t offset,
                         uint32_t w0, uint32_t w1, uint32_t w2);
    std::string cube_sample(size_t offset, uint32_t w0, uint32_t w1,
                            uint32_t w2);
    std::string gradient_fetch(size_t offset, uint32_t w0, uint32_t w1,
                               uint32_t w2) const;
    std::string sampler_name(uint32_t unit, LatteSamplerKind kind);
    void emit_block_fetch(std::ostringstream& output, size_t offset,
                          uint32_t w0, uint32_t w1, uint32_t w2);
    std::string block_vector(uint32_t block, const std::string& vector);
    std::string block_word(uint32_t block, uint32_t vector, uint32_t channel);
    bool cube_channel_tainted(uint32_t gpr, uint32_t channel) const;
    bool source_from_cube(const AluInstruction& instruction,
                          uint32_t index) const;
    void emit_cube(std::ostringstream& output, std::ostringstream& writes,
                   const std::vector<AluInstruction>& group,
                   const std::vector<uint32_t>& literals, uint32_t group_id);
    void commit_cube_taint();
    void finish();
    void emit_export(std::ostringstream& output, uint32_t w0, uint32_t w1);
    void emit_one_export(std::ostringstream& output, uint32_t type,
                         uint32_t base, uint32_t gpr, uint32_t w1);
    void emit_alu(std::ostringstream& output, uint32_t cf0, uint32_t cf1);
    void emit_group(std::ostringstream& output,
                    const std::vector<AluInstruction>& group,
                    const std::vector<uint32_t>& literals);
    void emit_dot4(std::ostringstream& output, std::ostringstream& writes,
                   const std::vector<AluInstruction>& group,
                   const std::vector<uint32_t>& literals, uint32_t group_id);
    void emit_instruction(std::ostringstream& output,
                          std::ostringstream& writes,
                          const AluInstruction& instruction,
                          const std::vector<uint32_t>& literals,
                          uint32_t group_id, size_t index,
                          std::array<bool, 4>& used);
    void emit_kill(std::ostringstream& output, const std::string& condition);
    std::string destination(const AluInstruction& instruction) const;
    std::string multiply(const std::string& a, const std::string& b,
                         bool legacy);
    void record_register_taint(const AluInstruction& instruction,
                               bool derived);
    std::string op2_expression(uint32_t opcode, const std::string& a,
                               const std::string& b);
    std::string source(const AluInstruction& instruction, uint32_t index,
                       const std::vector<uint32_t>& literals);

    const char* stage_;
    std::span<const uint8_t> program_;
    std::vector<uint32_t> samplers_;
    std::array<uint32_t, 2> kcache_{};
    std::array<uint32_t, 2> kcache_banks_{};
    std::vector<LatteUniformBlockRef> uniform_blocks_;
    uint32_t group_index_{};
    uint32_t loop_count_{};
    std::vector<uint32_t> open_loops_;
    bool by_semantic_{};
    bool per_stage_{};
    std::vector<LatteSamplerEntry> sampler_entries_;
    std::vector<uint32_t> block_ids_;
    uint32_t helpers_used_{};
    bool computed_block_index_{};
    std::string last_predicate_;

    // Which register channels, and previous-value slots, hold a value derived
    // from a CUBE result; a texture coordinate made of such channels is a
    // cube map lookup.
    struct CubeTaint {
        std::array<std::array<bool, 4>, 128> registers{};
        std::array<bool, 4> previous_vector{};
        bool previous_scalar{};
    };
    enum class TaintTarget { Register, PreviousVector, PreviousScalar };
    struct TaintWrite {
        TaintTarget target{};
        uint32_t gpr{};
        uint32_t channel{};
        bool tainted{};
    };
    CubeTaint cube_taint_;
    std::vector<TaintWrite> pending_taint_;
    uint32_t cube_groups_{};
    uint32_t cube_samples_{};
    std::set<uint32_t> cube_index_units_;  // units read as cube map arrays
    std::vector<uint32_t> param_semantics_;
    std::vector<uint32_t> output_semantics_;
    std::vector<uint32_t> color_outputs_;
};

}  // namespace nwii::runtime::latte
