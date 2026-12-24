#include "runtime/gx2_draw_description.h"
#include "test_support.h"

#include <bit>
#include <cstdint>
#include <string>
#include <vector>

namespace {
using namespace nwii::runtime;
using Indices = std::vector<uint32_t>;

constexpr uint32_t kBase = 0x10000000;
constexpr uint32_t kMapped = 0x10000;
constexpr uint32_t kColor = kBase + 0x1000;
constexpr uint32_t kDepth = kBase + 0x2000;
constexpr uint32_t kTexture = kBase + 0x3000;
constexpr uint32_t kSampler = kBase + 0x4000;
constexpr uint32_t kIndexData = kBase + 0x5000;
constexpr uint32_t kBlockData = kBase + 0x6000;
constexpr uint32_t kUnmapped = 0x20000000;

void put32(GuestMemory& memory, uint32_t address, uint32_t value) {
    memory.write32(address, value, 0);
}

HostIndices build(GuestMemory& memory, const Gx2DrawState& draw,
                  uint32_t restart = 0xFFFFFFFFu) {
    HostIndices result;
    std::string error;
    test::require(build_host_indices(memory, draw, restart, result, error),
                  error);
    return result;
}

Gx2DrawState auto_draw(uint32_t mode, uint32_t count, uint32_t offset = 0) {
    return {true, false, mode, count, 0, 0, offset, 1};
}

Gx2DrawState indexed_draw(uint32_t mode, uint32_t count, uint32_t type) {
    return {true, true, mode, count, type, kIndexData, 0, 1};
}

void index_conversion(GuestMemory& memory) {
    test::require(build(memory, auto_draw(5, 5)).indices ==
                      Indices{1, 2, 0, 2, 3, 0, 3, 4, 0},
                  "fan");
    const HostIndices quads = build(memory, auto_draw(0x13, 9, 10));
    test::require(quads.indices == Indices{10, 11, 12, 10, 12, 13, 14, 15,
                                           16, 14, 16, 17},
                  "quads with base vertex, spare vertex dropped");
    test::require(quads.min_index == 10 && quads.max_index == 17, "range");
    test::require(build(memory, auto_draw(0x14, 6)).indices ==
                      Indices{0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5},
                  "quad strip");
    test::require(build(memory, auto_draw(6, 4)).indices ==
                      Indices{0, 1, 2, 1, 3, 2},
                  "triangle strip");
    test::require(build(memory, auto_draw(0x12, 3)).indices ==
                      Indices{0, 1, 1, 2, 2, 0},
                  "line loop");
    const HostIndices rect = build(memory, auto_draw(0x11, 3));
    test::require(rect.rect_list && rect.indices == Indices{0, 1, 2}, "rect");

    // 16-bit big-endian strip cut in two by the restart index.
    const std::vector<uint16_t> strip{7, 8, 9, 0xFFFF, 1, 2, 3};
    for (size_t i = 0; i < strip.size(); ++i) {
        memory.write16(kIndexData + 2 * static_cast<uint32_t>(i), strip[i], 0);
    }
    test::require(build(memory, indexed_draw(6, 7, kIndexU16)).indices ==
                      Indices{7, 8, 9, 1, 2, 3},
                  "restart");
    // The same halfwords read as little-endian have their bytes swapped.
    test::require(
        build(memory, indexed_draw(4, 3, kIndexU16Little)).indices ==
            Indices{0x0700, 0x0800, 0x0900},
        "16-bit little-endian");
    put32(memory, kIndexData, 0x01020304);
    test::require(build(memory, indexed_draw(1, 1, kIndexU32)).indices ==
                      Indices{0x01020304},
                  "32-bit big-endian");
    test::require(
        build(memory, indexed_draw(1, 1, kIndexU32Little)).indices ==
            Indices{0x04030201},
        "32-bit little-endian");

    HostIndices unused;
    std::string error;
    Gx2DrawState bad = indexed_draw(4, 3, kIndexU16);
    bad.indices = kUnmapped;
    test::require(!build_host_indices(memory, bad, 0, unused, error) &&
                      error == "index buffer is not readable",
                  "bad index address");
    test::require(!build_host_indices(memory, auto_draw(99, 3), 0, unused,
                                      error),
                  "unknown primitive");
}

void put_surface(GuestMemory& memory, uint32_t address, uint32_t format) {
    put32(memory, address + kSurfaceDimOffset, kDimTexture2D);
    put32(memory, address + kSurfaceWidthOffset, 64);
    put32(memory, address + kSurfaceHeightOffset, 32);
    put32(memory, address + kSurfaceDepthOffset, 1);
    put32(memory, address + kSurfaceMipLevelsOffset, 1);
    put32(memory, address + kSurfaceFormatOffset, format);
}

Gx2State draw_state() {
    Gx2State state;
    state.last_draw = auto_draw(4, 3);
    state.vertex_shader_address = kBase;
    state.viewport = {true,
                      {std::bit_cast<uint32_t>(0.0f),
                       std::bit_cast<uint32_t>(0.0f),
                       std::bit_cast<uint32_t>(64.0f),
                       std::bit_cast<uint32_t>(32.0f),
                       std::bit_cast<uint32_t>(0.0f),
                       std::bit_cast<uint32_t>(1.0f)}};
    return state;
}

void register_decoding(GuestMemory& memory) {
    put_surface(memory, kColor, 0x1A);
    put32(memory, kColor + 0x7C, 1);
    put_surface(memory, kDepth, 0x11);
    put32(memory, kDepth + 0x7C, 1);

    Gx2State state = draw_state();
    state.color_buffers[0] = {true, {kColor, 0}};
    state.color_buffers[1] = {true, {kColor, 1}};
    state.depth_buffer_address = kDepth;
    state.depth_stencil = {true, {1, 0, 3, 1, 0, 2, 2, 3, 5, 0, 0, 0, 0}};
    state.stencil_mask = {true, {0x0F, 0xF0, 0x80, 1, 2, 3}};
    state.polygon_control = {true, {1, 0, 1, 0, 2, 2, 1, 1, 0}};
    state.polygon_offset = {
        true,
        {std::bit_cast<uint32_t>(-40.0f), std::bit_cast<uint32_t>(-3.0f), 0, 0,
         std::bit_cast<uint32_t>(0.5f)}};
    state.color_control = {true, {0xCC, 2, 0, 1}};
    state.blend_controls[1] = {true, {1, 4, 5, 0, 0, 1, 1, 3}};
    state.target_channel_masks = {true, {0x7, 0xF, 0, 0, 0, 0, 0, 0}};
    state.alpha_test = {true, {1, 4, std::bit_cast<uint32_t>(0.5f)}};

    DrawDescription draw;
    std::string error;
    test::require(describe_draw(state, memory, draw, error), error);
    const PipelineState& pipeline = draw.pipeline;
    test::require(pipeline.depth_test && !pipeline.depth_write &&
                      pipeline.depth_compare == CompareOp::LessEqual,
                  "depth");
    test::require(
        pipeline.stencil_front ==
            StencilFace{CompareOp::Equal, StencilOp::Replace,
                        StencilOp::IncrementClamp, StencilOp::Invert, 0x0F,
                        0xF0},
        "stencil front");
    test::require(pipeline.stencil_back == pipeline.stencil_front &&
                      draw.stencil_reference_back == 0x80,
                  "one-sided stencil");
    test::require(pipeline.cull == CullMode::Back &&
                      pipeline.front_face == FrontFace::Clockwise &&
                      pipeline.fill == FillMode::Fill,
                  "polygons");
    test::require(pipeline.depth_bias == DepthBias{-3.0f, -2.5f, 0.5f},
                  "polygon offset");
    test::require(pipeline.color[0].write_mask == 0x7 &&
                      !pipeline.color[0].blend.enabled,
                  "target 0 does not blend");
    const BlendState& blend = pipeline.color[1].blend;
    test::require(blend.enabled &&
                      blend.alpha_source == BlendFactor::SrcAlpha &&
                      blend.alpha_destination == BlendFactor::InvSrcAlpha &&
                      blend.alpha_op == BlendOp::Add,
                  "alpha follows colour without separate blend");
    test::require(pipeline.depth_bound && pipeline.depth_format == 0x11 &&
                      draw.color_targets[0].surface.description.width == 64,
                  "targets");
    test::require(draw.alpha_test.compare == CompareOp::Greater &&
                      draw.alpha_test.reference == 0.5f,
                  "alpha test");
    test::require(draw.clip_adjust[0] == 0.5f && draw.clip_adjust[1] == 0.5f,
                  "clip");

    DrawDescription again;
    state.alpha_test.args[0] = 0;
    state.color_control.args[3] = 0;
    test::require(describe_draw(state, memory, again, error), error);
    test::require(again.alpha_test.compare == CompareOp::Always,
                  "alpha test off");
    test::require(again.pipeline.color[0].write_mask == 0 &&
                      again.pipeline != draw.pipeline,
                  "colour writes off");
    state.color_buffers[0].args[0] = kUnmapped;
    test::require(describe_draw(state, memory, again, error) &&
                      !again.color_targets[0].bound,
                  "a target without writes is not read");

    state.depth_buffer_address = kUnmapped;
    test::require(!describe_draw(state, memory, again, error) &&
                      error.rfind("depth target:", 0) == 0,
                  "bad depth buffer");
    test::require(!describe_draw(Gx2State{}, memory, again, error) &&
                      error == "no draw is recorded",
                  "no draw");
}

void textures_and_samplers(GuestMemory& memory) {
    put_surface(memory, kTexture, 0x1A);
    put32(memory, kTexture + 0x78, 5);           // more mips than there are
    put32(memory, kTexture + 0x80, 1);
    put32(memory, kTexture + 0x84, 0x02010005);  // blue, green, red, one
    // Mirror, edge, border; linear magnify, point minify, linear mips,
    // aniso 4, white border, less-or-equal compare.
    put32(memory, kSampler,
          1u | 2u << 3 | 6u << 6 | 1u << 9 | 2u << 17 | 2u << 19 | 2u << 22 |
              3u << 26);
    // Minimum 1, maximum 2.5, bias -1.
    put32(memory, kSampler + 4, 64u | 160u << 10 | 0xFC0u << 20);

    std::array<uint32_t, 32> textures{};
    std::array<uint32_t, 18> samplers{};
    textures[2] = kTexture;
    samplers[2] = kSampler;
    const std::vector<LatteSamplerEntry> entries{
        {2, LatteSamplerKind::Plain2D}, {3, LatteSamplerKind::Cube}};
    std::vector<TextureBinding> bindings;
    std::string error;
    test::require(describe_textures(memory, textures, samplers, entries,
                                    bindings, error),
                  error);
    const TextureBinding& bound = bindings[0];
    test::require(bound.bound && bound.mip_count == 1 && !bindings[1].bound,
                  "bound units");
    test::require(
        bound.swizzle == std::array{ComponentSelect::Blue,
                                    ComponentSelect::Green,
                                    ComponentSelect::Red,
                                    ComponentSelect::One},
        "swizzle");
    const SamplerState& sampler = bound.sampler;
    test::require(sampler.clamp_x == ClampMode::Mirror &&
                      sampler.clamp_y == ClampMode::ClampToEdge &&
                      sampler.clamp_z == ClampMode::ClampToBorder,
                  "clamps");
    test::require(sampler.mag_linear && !sampler.min_linear &&
                      sampler.mip_filter == MipFilter::Linear &&
                      sampler.max_anisotropy == 4,
                  "filters");
    test::require(sampler.border == BorderColor::OpaqueWhite &&
                      sampler.compare == CompareOp::LessEqual,
                  "border and compare");
    test::require(sampler.min_lod == 1.0f && sampler.max_lod == 2.5f &&
                      sampler.lod_bias == -1.0f,
                  "lod");

    textures[2] = kUnmapped;
    test::require(!describe_textures(memory, textures, samplers, entries,
                                     bindings, error) &&
                      error.rfind("texture unit 2:", 0) == 0,
                  "bad texture");
}

void uniform_blocks(GuestMemory& memory) {
    put32(memory, kBlockData, 0x11223344);
    put32(memory, kBlockData + 0x100, 0x55667788);
    std::array<Gx2UniformBlockState, 16> blocks{};
    blocks[1] = {true, kBlockData, 20};
    blocks[6] = {true, kBlockData + 0x100, 16};
    const std::vector<uint32_t> ids{1, 6};
    PackedUniformBlocks packed;
    std::string error;
    test::require(pack_uniform_blocks(memory, blocks, ids, packed, error),
                  error);
    test::require(packed.bytes.size() == 48 && packed.block_base[1] == 0 &&
                      packed.block_base[6] == 2,
                  "offsets");
    test::require(packed.bytes[0] == 0x11 && packed.bytes[32] == 0x55,
                  "bytes are not swapped");

    const std::vector<uint32_t> missing{2};
    test::require(!pack_uniform_blocks(memory, blocks, missing, packed,
                                       error) &&
                      error == "uniform block 2 is not bound",
                  "unbound block");
    blocks[1].address = kUnmapped;
    test::require(!pack_uniform_blocks(memory, blocks, ids, packed, error),
                  "bad block address");
}
}  // namespace

int main() {
    nwii::runtime::GuestMemory memory;
    memory.map(kBase, kMapped, {true, true, false});
    index_conversion(memory);
    register_decoding(memory);
    textures_and_samplers(memory);
    uniform_blocks(memory);
}
