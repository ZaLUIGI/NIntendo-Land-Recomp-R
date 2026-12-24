#include "gx2_render_internal.h"

#include "nl_draw.h"
#include "runtime/rust_library.h"

namespace nwii::runtime {
namespace {
static_assert(sizeof(LatteVertexSlot) == sizeof(NlVertexSlot));
static_assert(sizeof(LatteSamplerEntry) == sizeof(NlSamplerUse));
// The renderer reads the sampler kinds by number.
static_assert(static_cast<int>(LatteSamplerKind::Array2D) == 5);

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

template <typename View>
NlStageShader stage_shader(const View& view, const LatteProgramId& id) {
    NlStageShader shader{};
    shader.code = {view.spirv.data(), view.spirv.size()};
    std::copy(id.begin(), id.end(), shader.id);
    shader.samplers =
        reinterpret_cast<const NlSamplerUse*>(view.samplers.data());
    shader.sampler_count = view.samplers.size();
    shader.blocks = view.uniform_blocks.data();
    shader.block_count = view.uniform_blocks.size();
    return shader;
}

NlStageShader vertex_stage(const CachedShader& cached) {
    const LatteVertexShaderView& view = *cached.vertex;
    NlStageShader shader = stage_shader(view, cached.id);
    shader.inputs =
        reinterpret_cast<const NlVertexSlot*>(view.input_slots.data());
    shader.input_count = view.input_slots.size();
    return shader;
}

NlStageShader pixel_stage(const CachedShader& cached) {
    const LattePixelShaderView& view = *cached.pixel;
    NlStageShader shader = stage_shader(view, cached.id);
    shader.outputs = view.color_outputs.data();
    shader.output_count = view.color_outputs.size();
    return shader;
}

template <std::size_t Count>
const uint32_t* arguments(const Gx2ScalarState<Count>& call) {
    return call.valid ? call.args.data() : nullptr;
}

NlStageState stage_state(
    const std::array<uint32_t, 1024>& registers,
    const std::array<uint32_t, 32>& textures,
    const std::array<uint32_t, 18>& samplers,
    const std::array<Gx2UniformBlockState, 16>& blocks) {
    NlStageState stage{registers.data(), textures.data(), samplers.data(), {}};
    for (size_t i = 0; i < blocks.size(); ++i) {
        stage.blocks[i] = {blocks[i].valid, blocks[i].address, blocks[i].size};
    }
    return stage;
}

NlDrawState draw_state(const Gx2State& gx2) {
    const Gx2DrawState& last = gx2.last_draw;
    NlDrawState draw{};
    draw.primitive = last.mode;
    draw.count = last.count;
    draw.indexed = last.indexed;
    draw.index_type = last.index_type;
    draw.indices = last.indices;
    draw.base_vertex = last.offset;
    draw.instances = last.instances;
    draw.fetch_shader = gx2.fetch_shader_address;
    draw.depth_buffer = gx2.depth_buffer_address;
    draw.restart_index = arguments(gx2.primitive_restart_index);
    draw.depth_stencil = arguments(gx2.depth_stencil);
    draw.stencil_mask = arguments(gx2.stencil_mask);
    draw.polygon_control = arguments(gx2.polygon_control);
    draw.polygon_offset = gx2.polygon_offset.args.data();
    draw.color_control = arguments(gx2.color_control);
    draw.channel_masks = arguments(gx2.target_channel_masks);
    draw.blend_constant = arguments(gx2.blend_constant);
    draw.alpha_test = arguments(gx2.alpha_test);
    draw.viewport = arguments(gx2.viewport);
    draw.scissor = arguments(gx2.scissor);
    for (size_t i = 0; i < gx2.color_buffers.size(); ++i) {
        draw.color_buffers[i] = arguments(gx2.color_buffers[i]);
        draw.blend_controls[i] = arguments(gx2.blend_controls[i]);
    }
    for (size_t i = 0; i < gx2.attribute_buffers.size(); ++i) {
        const Gx2AttribBufferState& buffer = gx2.attribute_buffers[i];
        draw.attribute_buffers[i] = {buffer.address, buffer.size,
                                     buffer.stride};
    }
    draw.vertex = stage_state(
        gx2.vertex_uniform_registers, gx2.vertex_texture_addresses,
        gx2.vertex_sampler_addresses, gx2.vertex_uniform_blocks);
    draw.pixel = stage_state(
        gx2.pixel_uniform_registers, gx2.pixel_texture_addresses,
        gx2.pixel_sampler_addresses, gx2.pixel_uniform_blocks);
    return draw;
}

void note_skip(void* context, NlText reason) {
    static_cast<Gx2RenderBridge::State*>(context)->skip(
        {reinterpret_cast<const char*>(reason.bytes), reason.length});
}

template <typename Function>
void with_drawer(Gx2RenderBridge::State& state, Function function) {
    call_with_console(state.memory, nullptr, [&](const NlConsole& console) {
        const NlDrawHost host{state.drawer.get(), state.renderer.get(),
                              &console, &state, &note_skip};
        function(host);
        return true;
    });
}
}  // namespace

uint64_t render_texture(Gx2RenderBridge::State& state,
                        const NlSurface& surface, uint32_t mip,
                        uint32_t slice) {
    uint64_t texture = 0;
    with_drawer(state, [&](const NlDrawHost& host) {
        texture = nl_drawer_texture(&host, &surface, mip, slice);
    });
    return texture;
}

void render_draw(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    ++state.draws;
    if (gx2.vertex_shader_address == 0) {
        state.skip("no vertex shader is set");
        return;
    }
    const CachedShader* vertex =
        find_shader(state, kProgramStageVertex, gx2.vertex_shader_address);
    const bool has_pixel = gx2.pixel_shader_address != 0;
    const CachedShader* pixel =
        has_pixel ? find_shader(state, kProgramStagePixel,
                                gx2.pixel_shader_address)
                  : nullptr;
    if (vertex == nullptr || (has_pixel && pixel == nullptr)) {
        return;
    }
    const NlDrawState draw = draw_state(gx2);
    const NlStageShader vertex_shader = vertex_stage(*vertex);
    const NlStageShader pixel_shader =
        has_pixel ? pixel_stage(*pixel) : NlStageShader{};
    with_drawer(state, [&](const NlDrawHost& host) {
        if (nl_drawer_draw(&host, &draw, &vertex_shader,
                           has_pixel ? &pixel_shader : nullptr)) {
            ++state.drawn;
        }
    });
}

}  // namespace nwii::runtime
