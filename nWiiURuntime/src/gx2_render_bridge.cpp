#include "gx2_helper_shaders.h"

#include "nl_draw.h"
#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/gx2_render_bridge.h"
#include "runtime/gx2_runtime.h"
#include "runtime/rust_library.h"

#include <shaderc/shaderc.hpp>

#include <array>
#include <exception>
#include <stdexcept>
#include <string_view>

namespace nwii::runtime {
namespace {
constexpr uint32_t kTvScanTarget = 1;

struct DisplayDeleter {
    void operator()(Display* display) const { nl_display_destroy(display); }
};
}  // namespace

struct Gx2RenderBridge::State {
    GuestMemory& memory;
    Gx2Runtime& gx2;
    CafeRuntime& cafe;
    std::unique_ptr<Display, DisplayDeleter> display{};
    bool sound{};
};

namespace {
std::vector<uint32_t> compile(const char* source, shaderc_shader_kind kind) {
    const shaderc::Compiler compiler;
    const auto result = compiler.CompileGlslToSpv(source, kind, "renderer");
    if (result.GetCompilationStatus() != shaderc_compilation_status_success) {
        throw std::runtime_error("cannot compile a renderer shader: " +
                                 result.GetErrorMessage());
    }
    return {result.cbegin(), result.cend()};
}

Display* create_display(const Gx2RenderOptions& options) {
    const auto vertex = compile(kSwizzleVertex, shaderc_glsl_vertex_shader);
    const auto fragment =
        compile(kSwizzleFragment, shaderc_glsl_fragment_shader);
    const auto block = compile(kBlockFragment, shaderc_glsl_fragment_shader);
    const auto empty = compile(kEmptyFragment, shaderc_glsl_fragment_shader);
    const std::u8string pack = options.shader_pack.u8string();
    const std::u8string root = options.title_root.u8string();
    NlDisplayConfig config{};
    config.shader_pack = reinterpret_cast<const uint8_t*>(pack.data());
    config.shader_pack_length = pack.size();
    NlRenderConfig& render = config.render;
    render.title_root = reinterpret_cast<const uint8_t*>(root.data());
    render.title_root_length = root.size();
    render.program_name =
        reinterpret_cast<const uint8_t*>(options.program_name.data());
    render.program_name_length = options.program_name.size();
    render.windows = options.windows;
    render.debug = options.debug;
    render.swizzle_vertex = {vertex.data(), vertex.size()};
    render.swizzle_fragment = {fragment.data(), fragment.size()};
    render.block_fragment = {block.data(), block.size()};
    render.empty_fragment = {empty.data(), empty.size()};
    std::array<uint8_t, 256> error{};
    Display* display = nl_display_create(&config, error.data(), error.size());
    if (display == nullptr) {
        throw std::runtime_error(reinterpret_cast<const char*>(error.data()));
    }
    return display;
}

template <std::size_t Count>
const uint32_t* arguments(const Gx2ScalarState<Count>& call) {
    return call.valid ? call.args.data() : nullptr;
}

NlStageState stage_state(
    const std::array<uint32_t, 1024>& registers,
    const std::array<uint32_t, 32>& textures,
    const std::array<uint32_t, 18>& samplers,
    const uint8_t* texture_bytes,
    const uint8_t* sampler_bytes,
    const std::array<Gx2UniformBlockState, 16>& blocks) {
    NlStageState stage{registers.data(), textures.data(), samplers.data(),
                       texture_bytes, sampler_bytes, {}};
    for (size_t i = 0; i < blocks.size(); ++i) {
        stage.blocks[i] = {blocks[i].valid, blocks[i].address, blocks[i].size};
    }
    return stage;
}

NlDrawState draw_state(const Gx2Runtime& runtime, const Gx2State& gx2) {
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
        gx2.vertex_sampler_addresses, runtime.texture_snapshot(false),
        runtime.sampler_snapshot(false), gx2.vertex_uniform_blocks);
    draw.pixel = stage_state(
        gx2.pixel_uniform_registers, gx2.pixel_texture_addresses,
        gx2.pixel_sampler_addresses, runtime.texture_snapshot(true),
        runtime.sampler_snapshot(true), gx2.pixel_uniform_blocks);
    return draw;
}

// A fault while Rust reads is answered there, so the call always succeeds.
template <typename Function>
void with_console(Gx2RenderBridge::State& state, Function function) {
    call_with_console(state.memory, nullptr, [&](const NlConsole& console) {
        function(console);
        return true;
    });
}

void draw(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const NlDrawState flat = draw_state(state.gx2, gx2);
    with_console(state, [&](const NlConsole& console) {
        nl_display_draw(state.display.get(), &console, &flat,
                        gx2.vertex_shader_address, gx2.pixel_shader_address);
    });
}

void scan_out(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const bool tv = gx2.last_scan_copy.args[1] == kTvScanTarget;
    const Gx2ScanBufferState& scan =
        tv ? gx2.tv_scan_buffer : gx2.drc_scan_buffer;
    if (!scan.valid) {
        return;
    }
    with_console(state, [&](const NlConsole& console) {
        nl_display_scan_out(state.display.get(), &console,
                            gx2.last_scan_copy.args[0], tv ? 0 : 1, scan.width,
                            scan.height);
    });
}

void play_sound(Gx2RenderBridge::State& state) {
    if (!state.sound) {
        return;
    }
    for (uint32_t due = nl_display_sound_frames_due(state.display.get());
         due > 0; --due) {
        state.cafe.queue_audio_frame();
    }
    std::array<int16_t, CafeRuntime::kAudioFrameSamples> samples;
    while (state.cafe.pop_audio_frame(samples)) {
        nl_display_play_audio(state.display.get(), samples.data(),
                              samples.size(), CafeRuntime::kAudioRate);
    }
}

void on_event(void* context, Gx2Event event, const Gx2State& gx2) {
    auto& state = *static_cast<Gx2RenderBridge::State*>(context);
    Display* display = state.display.get();
    try {
        switch (event) {
        case Gx2Event::draw:
            draw(state, gx2);
            break;
        case Gx2Event::clear_color:
            with_console(state, [&](const NlConsole& console) {
                nl_display_clear_color(display, &console,
                                       gx2.last_color_clear.args.data());
            });
            break;
        case Gx2Event::clear_depth_stencil:
            with_console(state, [&](const NlConsole& console) {
                nl_display_clear_depth(
                    display, &console,
                    gx2.last_depth_stencil_clear.args.data());
            });
            break;
        case Gx2Event::copy_surface:
            with_console(state, [&](const NlConsole& console) {
                nl_display_copy_surface(display, &console,
                                        gx2.last_surface_copy.args.data());
            });
            break;
        case Gx2Event::copy_scan_buffer:
            scan_out(state, gx2);
            break;
        case Gx2Event::swap_scan_buffers:
            nl_display_swap(display);
            // Textures are hashed afresh each frame, so the list is not needed.
            state.gx2.take_texture_invalidates();
            play_sound(state);
            break;
        }
    } catch (const std::exception& error) {
        // A picture with something missing beats a stopped game.
        const std::string_view reason = error.what();
        nl_display_skip(display,
                        {reinterpret_cast<const uint8_t*>(reason.data()),
                         reason.size()});
    }
}
}  // namespace

Gx2RenderBridge::Gx2RenderBridge(ExecutionImage& image, CafeRuntime& cafe,
                                 const Gx2RenderOptions& options)
    : state_(new State{image.memory, cafe.gx2(), cafe}) {
    state_->display.reset(create_display(options));
    if (options.windows) {
        cafe.set_vpad_source(
            [display = state_->display.get()](
                std::span<uint8_t, CafeRuntime::kVpadStatusSize> status) {
                nl_display_read_gamepad(display, status.data());
            });
        state_->sound = true;
    }
    state_->gx2.attach_event_callback(state_.get(), &on_event, true);
}

Gx2RenderBridge::~Gx2RenderBridge() {
    state_->cafe.set_vpad_source({});
    state_->gx2.attach_event_callback(nullptr, nullptr);
}

bool Gx2RenderBridge::pump_events() {
    play_sound(*state_);
    return nl_display_pump_events(state_->display.get());
}

bool Gx2RenderBridge::read_screen(uint32_t screen, std::vector<uint8_t>& rgba,
                                  uint32_t& width, uint32_t& height) {
    Display* display = state_->display.get();
    if (!nl_display_screen_size(display, screen, &width, &height)) {
        return false;
    }
    rgba.resize(size_t{width} * height * 4);
    return nl_display_read_screen(display, screen, rgba.data(), rgba.size());
}

uint64_t Gx2RenderBridge::frame_count() const {
    return nl_display_frame_count(state_->display.get());
}

std::string Gx2RenderBridge::summary() const {
    const NlText text = nl_display_summary(state_->display.get());
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}

}  // namespace nwii::runtime
