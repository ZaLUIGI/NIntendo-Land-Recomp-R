#pragma once

// What one recorded GX2 draw asks for, in terms any PC graphics API can take.
// Nothing here decodes textures or translates shaders.

#include "runtime/gx2_runtime.h"
#include "runtime/gx2_texture_data.h"
#include "runtime/latte_shader.h"

#include <array>
#include <cstdint>
#include <span>
#include <string>
#include <vector>

namespace nwii::runtime {

inline constexpr uint32_t kColorTargetCount = 8;
inline constexpr uint32_t kUniformBlockCount = 16;
// The largest vertex or index count one draw may ask for.
inline constexpr uint32_t kMaxDrawVertices = 1u << 22;
inline constexpr uint32_t kMaxUniformBlockBytes = 64u * 1024u;

// GX2PrimitiveMode values.
enum class GuestPrimitive : uint32_t {
    Points = 1,
    Lines = 2,
    LineStrip = 3,
    Triangles = 4,
    TriangleFan = 5,
    TriangleStrip = 6,
    Rects = 0x11,
    LineLoop = 0x12,
    Quads = 0x13,
    QuadStrip = 0x14,
};

// GX2IndexType values. The first two are little-endian.
inline constexpr uint32_t kIndexU16Little = 0;
inline constexpr uint32_t kIndexU32Little = 1;
inline constexpr uint32_t kIndexU16 = 4;
inline constexpr uint32_t kIndexU32 = 9;

// Strips, fans, loops and quads all become lists.
enum class Topology : uint8_t { PointList, LineList, TriangleList };

struct HostIndices {
    Topology topology{};
    // Vertex numbers, the draw's base vertex already added.
    std::vector<uint32_t> indices;
    uint32_t min_index{};  // both zero when there are no indices
    uint32_t max_index{};
    // A rectangle is three vertices and only that half is indexed; the fourth
    // corner has to be made by the backend.
    bool rect_list{};
};

enum class CullMode : uint8_t { None, Front, Back, FrontAndBack };
enum class FrontFace : uint8_t { CounterClockwise, Clockwise };
enum class FillMode : uint8_t { Point, Line, Fill };

// The hardware numbering, which the enumerators follow.
enum class CompareOp : uint8_t {
    Never, Less, Equal, LessEqual, Greater, NotEqual, GreaterEqual, Always,
};

enum class StencilOp : uint8_t {
    Keep, Zero, Replace, IncrementClamp, DecrementClamp, Invert,
    IncrementWrap, DecrementWrap,
};

enum class BlendFactor : uint8_t {
    Zero, One, SrcColor, InvSrcColor, SrcAlpha, InvSrcAlpha, DstAlpha,
    InvDstAlpha, DstColor, InvDstColor, SrcAlphaSaturate, BothSrcAlpha,
    BothInvSrcAlpha, ConstantColor, InvConstantColor, Src1Color,
    InvSrc1Color, Src1Alpha, InvSrc1Alpha, ConstantAlpha, InvConstantAlpha,
};

enum class BlendOp : uint8_t { Add, Subtract, Min, Max, ReverseSubtract };

// GX2's logic op that just copies the source, so no logic op at all.
inline constexpr uint8_t kLogicOpCopy = 0xCC;

struct StencilFace {
    CompareOp compare{CompareOp::Always};
    StencilOp pass{StencilOp::Keep};
    StencilOp depth_fail{StencilOp::Keep};
    StencilOp fail{StencilOp::Keep};
    uint8_t compare_mask{};
    uint8_t write_mask{};

    bool operator==(const StencilFace&) const = default;
};

struct BlendState {
    bool enabled{};
    BlendFactor color_source{BlendFactor::One};
    BlendFactor color_destination{BlendFactor::Zero};
    BlendOp color_op{};
    BlendFactor alpha_source{BlendFactor::One};
    BlendFactor alpha_destination{BlendFactor::Zero};
    BlendOp alpha_op{};

    bool operator==(const BlendState&) const = default;
};

struct ColorTargetState {
    bool bound{};
    uint32_t format{};  // GX2 surface format
    uint32_t aa{};
    uint8_t write_mask{};  // bit 0 red to bit 3 alpha
    BlendState blend;

    bool operator==(const ColorTargetState&) const = default;
};

// Everything a backend bakes into a pipeline, apart from the shaders. State
// that is switched off holds its default, so equal pipelines compare equal.
struct DepthBias {
    float constant{};
    float slope{};
    float clamp{};

    bool operator==(const DepthBias&) const = default;
};

struct PipelineState {
    Topology topology{};
    CullMode cull{};
    FrontFace front_face{};
    FillMode fill{FillMode::Fill};
    DepthBias depth_bias;
    bool depth_test{};
    bool depth_write{};
    CompareOp depth_compare{CompareOp::Always};
    bool stencil_test{};
    StencilFace stencil_front;
    StencilFace stencil_back;
    bool logic_op_enabled{};
    uint8_t logic_op{kLogicOpCopy};
    // Colour 0 of the pixel shader goes to every target.
    bool multiwrite{};
    std::array<ColorTargetState, kColorTargetCount> color{};
    bool depth_bound{};
    uint32_t depth_format{};
    uint32_t depth_aa{};

    bool operator==(const PipelineState&) const = default;
};

struct Viewport {
    float x{};
    float y{};
    float width{};
    float height{};
    float min_depth{};
    float max_depth{1.0f};
};

struct Scissor {
    uint32_t x{};
    uint32_t y{};
    uint32_t width{};
    uint32_t height{};
};

struct AlphaTest {
    CompareOp compare{CompareOp::Always};
    float reference{};
};

// The part of a colour or depth buffer that is rendered to. Unbound when the
// draw cannot touch it.
struct RenderTargetView {
    bool bound{};
    uint32_t address{};  // of the GX2ColorBuffer or GX2DepthBuffer
    GuestSurface surface;
    uint32_t mip{};
    uint32_t first_slice{};
    uint32_t slice_count{};
};

struct DrawDescription {
    PipelineState pipeline;
    HostIndices indices;
    uint32_t instance_count{};

    Viewport viewport;
    Scissor scissor;
    std::array<float, 4> blend_constant{};
    uint8_t stencil_reference_front{};
    uint8_t stencil_reference_back{};
    AlphaTest alpha_test;
    // The vertex shader ends with z = z * x + w * y.
    std::array<float, 2> clip_adjust{};

    std::array<RenderTargetView, kColorTargetCount> color_targets{};
    RenderTargetView depth_target;

    uint32_t vertex_shader_address{};
    uint32_t pixel_shader_address{};
    uint32_t fetch_shader_address{};
    std::array<Gx2AttribBufferState, 16> attribute_buffers{};
    std::array<uint32_t, 1024> vertex_constants{};
    std::array<uint32_t, 1024> pixel_constants{};
    // Inputs of describe_textures and pack_uniform_blocks for each stage.
    std::array<uint32_t, 32> vertex_texture_addresses{};
    std::array<uint32_t, 32> pixel_texture_addresses{};
    std::array<uint32_t, 18> vertex_sampler_addresses{};
    std::array<uint32_t, 18> pixel_sampler_addresses{};
    std::array<Gx2UniformBlockState, kUniformBlockCount>
        vertex_uniform_blocks{};
    std::array<Gx2UniformBlockState, kUniformBlockCount>
        pixel_uniform_blocks{};
};

// Describes the last draw of `state`. Guest data is untrusted: on anything
// unreadable or unsupported this returns false and says why in `error`.
bool describe_draw(const Gx2State& state, const GuestMemory& memory,
                   DrawDescription& description, std::string& error);

bool build_host_indices(const GuestMemory& memory, const Gx2DrawState& draw,
                        uint32_t restart_index, HostIndices& result,
                        std::string& error);

// SQ_TEX_CLAMP numbering.
enum class ClampMode : uint8_t {
    Wrap, Mirror, ClampToEdge, MirrorOnceToEdge, ClampHalfBorder,
    MirrorOnceHalfBorder, ClampToBorder, MirrorOnceBorder,
};
enum class MipFilter : uint8_t { None, Point, Linear };
enum class BorderColor : uint8_t {
    TransparentBlack, OpaqueBlack, OpaqueWhite, Register,
};

struct SamplerState {
    ClampMode clamp_x{};
    ClampMode clamp_y{};
    ClampMode clamp_z{};
    bool min_linear{};
    bool mag_linear{};
    MipFilter mip_filter{};
    uint32_t max_anisotropy{1};
    float min_lod{};
    float max_lod{};
    float lod_bias{};
    CompareOp compare{};  // used by depth-compare sampling only
    BorderColor border{};

    bool operator==(const SamplerState&) const = default;
};

SamplerState decode_sampler(const std::array<uint32_t, 3>& words);

enum class ComponentSelect : uint8_t { Red, Green, Blue, Alpha, Zero, One };

struct TextureBinding {
    uint32_t unit{};
    LatteSamplerKind kind{};
    bool bound{};  // false when the game set no texture on the unit
    uint32_t address{};  // of the GX2Texture
    GuestSurface surface;
    uint32_t first_mip{};
    uint32_t mip_count{};
    uint32_t first_slice{};
    uint32_t slice_count{};
    std::array<ComponentSelect, 4> swizzle{};
    SamplerState sampler;  // default when the unit has no sampler
};

// The bindings of one stage, in the order of its sampler list, which is the
// binding order. Pass the stage's address arrays from Gx2State.
bool describe_textures(const GuestMemory& memory,
                       std::span<const uint32_t> texture_addresses,
                       std::span<const uint32_t> sampler_addresses,
                       std::span<const LatteSamplerEntry> entries,
                       std::vector<TextureBinding>& bindings,
                       std::string& error);

struct PackedUniformBlocks {
    // Guest bytes as they are, each block starting on a vec4.
    std::vector<uint8_t> bytes;
    // Where block k starts, in vec4s.
    std::array<int32_t, kUniformBlockCount> block_base{};
};

// `block_ids` is the stage's list of the blocks it reads.
bool pack_uniform_blocks(
    const GuestMemory& memory,
    const std::array<Gx2UniformBlockState, kUniformBlockCount>& blocks,
    std::span<const uint32_t> block_ids, PackedUniformBlocks& packed,
    std::string& error);

}  // namespace nwii::runtime
