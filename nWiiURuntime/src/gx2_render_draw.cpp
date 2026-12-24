#include "gx2_render_internal.h"

#include "runtime/gx2_vertex_fetch.h"

#include <algorithm>

namespace nwii::runtime {
namespace {
// GX2FetchShader fields.
constexpr uint32_t kFetchSizeOffset = 0x08;
constexpr uint32_t kFetchProgramOffset = 0x0C;
constexpr uint32_t kFetchDivisorsOffset = 0x18;
constexpr uint32_t kMaxFetchBytes = 64u * 1024u;

// Everything one stage hands over, kept alive until the draw is recorded.
struct StageData {
    std::vector<NlBinding> bindings;
    PackedUniformBlocks blocks;
    NlStage stage{};
};

struct Streams {
    std::vector<std::vector<uint32_t>> words;
    std::vector<NlVertexStream> streams;
};

const CachedShader* find_shader(Gx2RenderBridge::State& state, uint8_t stage,
                                uint32_t address) {
    CachedShader& cached = state.shaders[{address, stage}];
    if (cached.frame != state.frame) {
        GuestShader shader;
        std::string error;
        cached = {};
        cached.frame = state.frame;
        if (!read_guest_shader(state.memory, stage, address, shader, error)) {
            state.skip("shader: " + error);
            return nullptr;
        }
        cached.id = shader.id;
        if (stage == kProgramStageVertex) {
            cached.vertex = state.pack.find_vertex(shader.id);
        } else {
            cached.pixel = state.pack.find_pixel(shader.id);
        }
    }
    if (!cached.vertex && !cached.pixel) {
        state.skip(stage == kProgramStageVertex
                       ? "vertex shader is not in the pack"
                       : "pixel shader is not in the pack");
        return nullptr;
    }
    return &cached;
}

const std::vector<LatteVertexInput>& fetch_inputs(Gx2RenderBridge::State& state,
                                                  uint32_t address) {
    CachedFetch& cached = state.fetches[address];
    if (cached.frame == state.frame) {
        return cached.inputs;
    }
    const uint32_t size = state.memory.read32(address + kFetchSizeOffset, 0);
    const uint32_t program =
        state.memory.read32(address + kFetchProgramOffset, 0);
    if (size > kMaxFetchBytes) {
        throw LatteShaderError("fetch shader is too large", "");
    }
    std::vector<uint8_t> bytes(size);
    state.memory.read_bytes(program, bytes, 0);
    cached.inputs = parse_fetch_shader(
        bytes, {state.memory.read32(address + kFetchDivisorsOffset, 0),
                state.memory.read32(address + kFetchDivisorsOffset + 4, 0)});
    cached.frame = state.frame;
    return cached.inputs;
}

// `count` elements starting at `first`, converted. Only the bytes they cover
// are read from the guest buffer.
bool convert_elements(Gx2RenderBridge::State& state,
                      const LatteVertexInput& input,
                      const Gx2AttribBufferState& buffer, uint32_t first,
                      uint32_t count, std::vector<uint32_t>& words) {
    if (!buffer.valid) {
        state.skip("an attribute buffer is not set");
        return false;
    }
    const uint64_t start = uint64_t{first} * buffer.stride;
    const uint64_t wanted = uint64_t{count - 1} * buffer.stride +
                            input.offset +
                            vertex_element_size(input.data_format);
    const uint64_t available = start < buffer.size ? buffer.size - start : 0;
    std::vector<uint8_t> bytes(std::min(wanted, available));
    if (!bytes.empty()) {
        state.memory.read_bytes(buffer.address + static_cast<uint32_t>(start),
                                bytes, 0);
    }
    std::string error;
    if (!convert_vertex_attribute(input, bytes, buffer.stride, 0, count, words,
                                  error)) {
        state.skip(error);
        return false;
    }
    return true;
}

// SDL steps an instance buffer once per instance, so a slower rate is spread
// out here.
bool convert_instances(Gx2RenderBridge::State& state,
                       const LatteVertexInput& input,
                       const Gx2AttribBufferState& buffer, uint32_t instances,
                       std::vector<uint32_t>& words) {
    const uint32_t last = vertex_element_index(input, 0, instances - 1);
    std::vector<uint32_t> elements;
    if (!convert_elements(state, input, buffer, 0, last + 1, elements)) {
        return false;
    }
    words.reserve(size_t{instances} * 4);
    for (uint32_t i = 0; i < instances; ++i) {
        const auto* element =
            elements.data() + size_t{vertex_element_index(input, 0, i)} * 4;
        words.insert(words.end(), element, element + 4);
    }
    return true;
}

bool is_integer(const LatteVertexInput& input) {
    const bool float_format =
        input.data_format == kVertexFormat16Float ||
        input.data_format == kVertexFormat32Float ||
        input.data_format == kVertexFormat16x2Float ||
        input.data_format == kVertexFormat11_11_10Float ||
        input.data_format == kVertexFormat32x2Float ||
        input.data_format == kVertexFormat16x4Float ||
        input.data_format == kVertexFormat32x4Float ||
        input.data_format == kVertexFormat32x3Float;
    return !float_format && input.num_format == kVertexNumInteger;
}

bool build_streams(Gx2RenderBridge::State& state, const DrawDescription& draw,
                   const LatteVertexShaderView& shader, Streams& result) {
    const auto& inputs = fetch_inputs(state, draw.fetch_shader_address);
    const auto match = match_vertex_inputs(shader.input_slots, inputs);
    const uint32_t first = draw.indices.min_index;
    const uint32_t count = draw.indices.max_index - first + 1;
    if (count > kMaxDrawVertices || draw.instance_count > kMaxDrawVertices) {
        state.skip("draw is too large");
        return false;
    }
    result.words.resize(shader.input_slots.size());
    for (size_t i = 0; i < shader.input_slots.size(); ++i) {
        const size_t attribute = match.attribute_for_slot[i];
        NlVertexStream stream{};
        stream.location = shader.input_slots[i].slot;
        std::vector<uint32_t>& words = result.words[i];
        if (attribute == kNoAttribute) {
            words.assign(size_t{count} * 4, 0);
        } else {
            const LatteVertexInput& input = inputs[attribute];
            if (input.buffer >= draw.attribute_buffers.size()) {
                state.skip("attribute buffer index is out of range");
                return false;
            }
            const auto& buffer = draw.attribute_buffers[input.buffer];
            stream.per_instance = input.per_instance;
            stream.integer = is_integer(input);
            const bool converted =
                input.per_instance
                    ? convert_instances(state, input, buffer,
                                        draw.instance_count, words)
                    : convert_elements(state, input, buffer, first, count,
                                       words);
            if (!converted) {
                return false;
            }
        }
        stream.words = words.data();
        stream.element_count = static_cast<uint32_t>(words.size() / 4);
        result.streams.push_back(stream);
    }
    return true;
}

NlSampler render_sampler(const SamplerState& sampler) {
    NlSampler result{};
    result.clamp[0] = static_cast<uint8_t>(sampler.clamp_x);
    result.clamp[1] = static_cast<uint8_t>(sampler.clamp_y);
    result.clamp[2] = static_cast<uint8_t>(sampler.clamp_z);
    result.min_linear = sampler.min_linear;
    result.mag_linear = sampler.mag_linear;
    result.mip_filter = static_cast<uint8_t>(sampler.mip_filter);
    result.compare = static_cast<uint8_t>(sampler.compare);
    result.max_anisotropy = sampler.max_anisotropy;
    result.min_lod = sampler.min_lod;
    result.max_lod = sampler.max_lod;
    result.lod_bias = sampler.lod_bias;
    return result;
}

template <typename View>
bool build_stage(
    Gx2RenderBridge::State& state, const View& view, const LatteProgramId& id,
    std::span<const uint32_t> textures, std::span<const uint32_t> samplers,
    const std::array<Gx2UniformBlockState, kUniformBlockCount>& blocks,
    StageData& data) {
    std::string error;
    std::vector<TextureBinding> bindings;
    if (!describe_textures(state.memory, textures, samplers, view.samplers,
                           bindings, error) ||
        !pack_uniform_blocks(state.memory, blocks, view.uniform_blocks,
                             data.blocks, error)) {
        state.skip(error);
        return false;
    }
    for (const TextureBinding& binding : bindings) {
        data.bindings.push_back({render_texture(state, binding),
                                 static_cast<uint32_t>(binding.kind),
                                 render_sampler(binding.sampler)});
    }
    NlShader& shader = data.stage.shader;
    shader.code = {view.spirv.data(), view.spirv.size()};
    std::copy(id.begin(), id.end(), shader.id);
    shader.sampler_count = static_cast<uint32_t>(view.samplers.size());
    shader.storage_count = view.uniform_blocks.empty() ? 0 : 1;
    std::copy(data.blocks.block_base.begin(), data.blocks.block_base.end(),
              data.stage.parameters.block_base);
    data.stage.blocks = data.blocks.bytes.data();
    data.stage.block_bytes = data.blocks.bytes.size();
    data.stage.bindings = data.bindings.data();
    data.stage.binding_count = static_cast<uint32_t>(data.bindings.size());
    return true;
}

NlStencilFace render_face(const StencilFace& face) {
    return {static_cast<uint8_t>(face.compare),
            static_cast<uint8_t>(face.pass),
            static_cast<uint8_t>(face.depth_fail),
            static_cast<uint8_t>(face.fail)};
}

NlPipelineState render_pipeline(const PipelineState& pipeline) {
    NlPipelineState result{};
    result.topology = static_cast<uint8_t>(pipeline.topology);
    result.cull = static_cast<uint8_t>(pipeline.cull);
    result.front_face = static_cast<uint8_t>(pipeline.front_face);
    result.fill = static_cast<uint8_t>(pipeline.fill);
    result.depth_bias = {pipeline.depth_bias.constant,
                         pipeline.depth_bias.slope, pipeline.depth_bias.clamp};
    result.depth_test = pipeline.depth_test;
    result.depth_write = pipeline.depth_write;
    result.depth_compare = static_cast<uint8_t>(pipeline.depth_compare);
    result.stencil_test = pipeline.stencil_test;
    result.stencil_front = render_face(pipeline.stencil_front);
    result.stencil_back = render_face(pipeline.stencil_back);
    result.stencil_compare_mask = pipeline.stencil_front.compare_mask;
    result.stencil_write_mask = pipeline.stencil_front.write_mask;
    for (size_t i = 0; i < pipeline.color.size(); ++i) {
        const ColorTargetState& target = pipeline.color[i];
        const BlendState& blend = target.blend;
        result.color[i] = {blend.enabled,
                           static_cast<uint8_t>(blend.color_source),
                           static_cast<uint8_t>(blend.color_destination),
                           static_cast<uint8_t>(blend.color_op),
                           static_cast<uint8_t>(blend.alpha_source),
                           static_cast<uint8_t>(blend.alpha_destination),
                           static_cast<uint8_t>(blend.alpha_op),
                           target.write_mask};
    }
    return result;
}

// Only the buffers the pixel shader writes are attached.
void set_targets(const DrawDescription& draw,
                 std::span<const uint32_t> outputs, NlDraw& result) {
    for (const uint32_t slot : outputs) {
        if (slot >= draw.color_targets.size() ||
            !draw.color_targets[slot].bound) {
            continue;
        }
        const RenderTargetView& view = draw.color_targets[slot];
        result.colors[slot] =
            render_image(view.surface, view.mip, view.first_slice);
    }
    if (draw.depth_target.bound) {
        const RenderTargetView& view = draw.depth_target;
        result.depth =
            render_image(view.surface, view.mip, view.first_slice);
        result.depth.depth = true;
    }
}

void set_fixed_values(const DrawDescription& draw, NlDraw& result) {
    result.pipeline = render_pipeline(draw.pipeline);
    result.rects = draw.indices.rect_list;
    result.instance_count = draw.instance_count;
    const Viewport& viewport = draw.viewport;
    const float values[6] = {viewport.x,         viewport.y,
                             viewport.width,     viewport.height,
                             viewport.min_depth, viewport.max_depth};
    std::copy(std::begin(values), std::end(values), result.viewport);
    result.scissor[0] = draw.scissor.x;
    result.scissor[1] = draw.scissor.y;
    result.scissor[2] = draw.scissor.width;
    result.scissor[3] = draw.scissor.height;
    std::copy(draw.blend_constant.begin(), draw.blend_constant.end(),
              result.blend_constant);
    result.stencil_reference = draw.stencil_reference_front;

    float* clip = result.vertex.parameters.values;
    clip[0] = draw.clip_adjust[0];
    clip[1] = draw.clip_adjust[1];
    float* alpha = result.pixel.parameters.values;
    alpha[0] = static_cast<float>(draw.alpha_test.compare);
    alpha[1] = draw.alpha_test.reference;
    result.vertex.registers = draw.vertex_constants.data();
    result.pixel.registers = draw.pixel_constants.data();
}

void submit_draw(Gx2RenderBridge::State& state, const DrawDescription& draw) {
    if (draw.indices.indices.empty() || draw.instance_count == 0) {
        return;
    }
    const CachedShader* vertex = find_shader(state, kProgramStageVertex,
                                             draw.vertex_shader_address);
    const CachedShader* pixel = nullptr;
    if (draw.pixel_shader_address != 0) {
        pixel = find_shader(state, kProgramStagePixel,
                            draw.pixel_shader_address);
        if (pixel == nullptr) {
            return;
        }
    }
    if (vertex == nullptr) {
        return;
    }
    Streams streams;
    StageData vertex_data;
    StageData pixel_data;
    if (!build_streams(state, draw, *vertex->vertex, streams) ||
        !build_stage(state, *vertex->vertex, vertex->id,
                     draw.vertex_texture_addresses,
                     draw.vertex_sampler_addresses, draw.vertex_uniform_blocks,
                     vertex_data) ||
        (pixel != nullptr &&
         !build_stage(state, *pixel->pixel, pixel->id,
                      draw.pixel_texture_addresses,
                      draw.pixel_sampler_addresses, draw.pixel_uniform_blocks,
                      pixel_data))) {
        return;
    }
    std::vector<uint32_t> indices = draw.indices.indices;
    for (uint32_t& index : indices) {
        index -= draw.indices.min_index;
    }
    NlDraw result{};
    result.vertex = vertex_data.stage;
    result.pixel = pixel_data.stage;
    set_fixed_values(draw, result);
    set_targets(draw,
                pixel != nullptr ? pixel->pixel->color_outputs
                                 : std::span<const uint32_t>{},
                result);
    result.streams = streams.streams.data();
    result.stream_count = static_cast<uint32_t>(streams.streams.size());
    result.indices = indices.data();
    result.index_count = static_cast<uint32_t>(indices.size());
    RenderError error;
    if (!nl_render_draw(state.renderer.get(), &result, error.data(),
                        error.size())) {
        state.skip(error.str());
        return;
    }
    ++state.drawn;
}
}  // namespace

void render_draw(Gx2RenderBridge::State& state, const Gx2State& gx2_state) {
    ++state.draws;
    // Large, so not on the stack.
    static thread_local DrawDescription draw;
    std::string error;
    if (!describe_draw(gx2_state, state.memory, draw, error)) {
        state.skip(error);
        return;
    }
    submit_draw(state, draw);
}

}  // namespace nwii::runtime
