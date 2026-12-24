#include "gx2_render_internal.h"

#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/gx2_runtime.h"

#include <shaderc/shaderc.hpp>

#include <algorithm>
#include <bit>
#include <chrono>
#include <exception>
#include <sstream>
#include <stdexcept>

namespace nwii::runtime {
namespace {
// View fields after the GX2Surface in GX2ColorBuffer and GX2DepthBuffer.
constexpr uint32_t kViewMipOffset = 0x74;
constexpr uint32_t kViewSliceOffset = 0x78;
constexpr uint32_t kTvScanTarget = 1;
constexpr uint32_t kClearDepthFlag = 1;
constexpr uint32_t kClearStencilFlag = 2;
constexpr std::chrono::milliseconds kSoundFrame{3};
// A longer stall than this is dropped, not caught up with.
constexpr int64_t kMostSoundFrames = 16;

// Copies a texture with its channels picked by a uniform.
constexpr const char* kSwizzleVertex = R"(#version 450
void main() {
    vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2);
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
)";
constexpr const char* kSwizzleFragment = R"(#version 450
layout(set = 2, binding = 0) uniform sampler2D source;
layout(std140, set = 3, binding = 0) uniform Pick {
    uvec4 select;
    vec4 size_and_level;
};
layout(location = 0) out vec4 color;
void main() {
    vec4 t = textureLod(source, gl_FragCoord.xy / size_and_level.xy,
                        size_and_level.z);
    float from[6] = float[6](t.r, t.g, t.b, t.a, 0.0, 1.0);
    color = vec4(from[select.x], from[select.y], from[select.z],
                 from[select.w]);
}
)";
constexpr const char* kEmptyFragment = "#version 450\nvoid main() {}\n";

std::vector<uint32_t> compile(const char* source, shaderc_shader_kind kind) {
    const shaderc::Compiler compiler;
    const auto result = compiler.CompileGlslToSpv(source, kind, "renderer");
    if (result.GetCompilationStatus() != shaderc_compilation_status_success) {
        throw std::runtime_error("cannot compile a renderer shader: " +
                                 result.GetErrorMessage());
    }
    return {result.cbegin(), result.cend()};
}

Renderer* create_renderer(const Gx2RenderOptions& options) {
    const auto vertex = compile(kSwizzleVertex, shaderc_glsl_vertex_shader);
    const auto fragment =
        compile(kSwizzleFragment, shaderc_glsl_fragment_shader);
    const auto empty = compile(kEmptyFragment, shaderc_glsl_fragment_shader);
    const std::u8string root = options.title_root.u8string();
    NlRenderConfig config{};
    config.title_root = reinterpret_cast<const uint8_t*>(root.data());
    config.title_root_length = root.size();
    config.program_name =
        reinterpret_cast<const uint8_t*>(options.program_name.data());
    config.program_name_length = options.program_name.size();
    config.windows = options.windows;
    config.debug = options.debug;
    config.swizzle_vertex = {vertex.data(), vertex.size()};
    config.swizzle_fragment = {fragment.data(), fragment.size()};
    config.empty_fragment = {empty.data(), empty.size()};
    RenderError error;
    Renderer* renderer = nl_render_create(&config, error.data(), error.size());
    if (renderer == nullptr) {
        throw std::runtime_error("cannot start the renderer: " + error.str());
    }
    return renderer;
}

struct TargetView {
    GuestSurface surface;
    uint32_t mip{};
    uint32_t slice{};
};

bool read_target(Gx2RenderBridge::State& state, uint32_t address,
                 TargetView& view) {
    std::string error;
    if (!read_guest_surface(state.memory, address, view.surface, error)) {
        state.skip(error);
        return false;
    }
    view.mip = state.memory.read32(address + kViewMipOffset, 0);
    view.slice = state.memory.read32(address + kViewSliceOffset, 0);
    return true;
}

void clear_color(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const auto& args = gx2.last_color_clear.args;
    TargetView view;
    if (!read_target(state, args[0], view)) {
        return;
    }
    const NlImage image = render_image(view.surface, view.mip, view.slice);
    float color[4];
    for (size_t i = 0; i < 4; ++i) {
        color[i] = std::bit_cast<float>(args[i + 1]);
    }
    RenderError error;
    if (!nl_render_clear_color(state.renderer.get(), &image, color,
                               error.data(), error.size())) {
        state.skip("clear: " + error.str());
    }
}

void clear_depth(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const auto& args = gx2.last_depth_stencil_clear.args;
    TargetView view;
    if (!read_target(state, args[0], view)) {
        return;
    }
    NlImage image = render_image(view.surface, view.mip, view.slice);
    image.depth = true;
    RenderError error;
    if (!nl_render_clear_depth(
            state.renderer.get(), &image, std::bit_cast<float>(args[1]),
            static_cast<uint8_t>(args[2]), (args[3] & kClearDepthFlag) != 0,
            (args[3] & kClearStencilFlag) != 0, error.data(), error.size())) {
        state.skip("clear: " + error.str());
    }
}

void copy_surface(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const auto& args = gx2.last_surface_copy.args;
    GuestSurface source;
    GuestSurface destination;
    std::string read_error;
    if (!read_guest_surface(state.memory, args[0], source, read_error) ||
        !read_guest_surface(state.memory, args[3], destination, read_error)) {
        state.skip("copy: " + read_error);
        return;
    }
    const NlImage from = render_image(source, args[1], args[2]);
    const NlImage to = render_image(destination, args[4], args[5]);
    RenderError error;
    if (!nl_render_copy_surface(state.renderer.get(), &from, &to, error.data(),
                                error.size())) {
        state.skip("copy: " + error.str());
    }
}

// The colour buffer is looked up as a texture, whether it was drawn on the GPU
// or filled by the game.
void scan_out(Gx2RenderBridge::State& state, const Gx2State& gx2) {
    const uint32_t target = gx2.last_scan_copy.args[1];
    const Gx2ScanBufferState& scan = target == kTvScanTarget
                                         ? gx2.tv_scan_buffer
                                         : gx2.drc_scan_buffer;
    TargetView view;
    if (!scan.valid || !read_target(state, gx2.last_scan_copy.args[0], view)) {
        return;
    }
    TextureBinding binding;
    binding.bound = true;
    binding.kind = LatteSamplerKind::Plain2D;
    binding.surface = view.surface;
    binding.first_mip = view.mip;
    binding.mip_count = 1;
    binding.first_slice = view.slice;
    binding.slice_count = 1;
    binding.swizzle = {ComponentSelect::Red, ComponentSelect::Green,
                       ComponentSelect::Blue, ComponentSelect::Alpha};
    const uint64_t texture = render_texture(state, binding);
    RenderError error;
    if (!nl_render_scan_out(state.renderer.get(),
                            target == kTvScanTarget ? 0 : 1, texture,
                            scan.width, scan.height, error.data(),
                            error.size())) {
        state.skip("scan-out: " + error.str());
    }
}

// Sound follows the host's clock, so the frame rate does not change its pace.
void play_sound(Gx2RenderBridge::State& state) {
    if (!state.sound) {
        return;
    }
    const auto due =
        (std::chrono::steady_clock::now() - state.sound_time) / kSoundFrame;
    state.sound_time += due * kSoundFrame;
    for (int64_t i = 0; i < std::min<int64_t>(due, kMostSoundFrames); ++i) {
        state.cafe.queue_audio_frame();
    }
    std::array<int16_t, CafeRuntime::kAudioFrameSamples> samples;
    while (state.cafe.pop_audio_frame(samples)) {
        nl_render_play_audio(state.renderer.get(), samples.data(),
                             samples.size(), CafeRuntime::kAudioRate);
    }
}

void swap(Gx2RenderBridge::State& state) {
    nl_render_swap(state.renderer.get());
    // Textures are hashed afresh each frame, so the list is not needed.
    state.gx2.take_texture_invalidates();
    ++state.frame;
}

void on_event(void* context, Gx2Event event, const Gx2State& gx2) {
    auto& state = *static_cast<Gx2RenderBridge::State*>(context);
    try {
        switch (event) {
        case Gx2Event::draw:
            render_draw(state, gx2);
            break;
        case Gx2Event::clear_color:
            clear_color(state, gx2);
            break;
        case Gx2Event::clear_depth_stencil:
            clear_depth(state, gx2);
            break;
        case Gx2Event::copy_surface:
            copy_surface(state, gx2);
            break;
        case Gx2Event::copy_scan_buffer:
            scan_out(state, gx2);
            break;
        case Gx2Event::swap_scan_buffers:
            swap(state);
            play_sound(state);
            break;
        }
    } catch (const std::exception& error) {
        // A picture with something missing beats a stopped game.
        state.skip(error.what());
    }
}
}  // namespace

Gx2RenderBridge::Gx2RenderBridge(ExecutionImage& image, CafeRuntime& cafe,
                                 const Gx2RenderOptions& options)
    : state_(new State{image.memory, cafe.gx2(), cafe}) {
    std::string error;
    if (!state_->pack.load_file(options.shader_pack, error)) {
        throw std::runtime_error("cannot load the shader pack: " + error);
    }
    state_->renderer.reset(create_renderer(options));
    if (options.windows) {
        cafe.set_vpad_source(
            [renderer = state_->renderer.get()](
                std::span<uint8_t, CafeRuntime::kVpadStatusSize> status) {
                nl_render_read_gamepad(renderer, status.data());
            });
        state_->sound = true;
        state_->sound_time = std::chrono::steady_clock::now();
    }
    state_->gx2.attach_event_callback(state_.get(), &on_event, true);
}

Gx2RenderBridge::~Gx2RenderBridge() {
    state_->cafe.set_vpad_source({});
    state_->gx2.attach_event_callback(nullptr, nullptr);
}

bool Gx2RenderBridge::pump_events() {
    play_sound(*state_);
    return nl_render_pump_events(state_->renderer.get());
}

bool Gx2RenderBridge::read_screen(uint32_t screen, std::vector<uint8_t>& rgba,
                                  uint32_t& width, uint32_t& height) {
    Renderer* renderer = state_->renderer.get();
    if (!nl_render_screen_size(renderer, screen, &width, &height)) {
        return false;
    }
    rgba.resize(size_t{width} * height * 4);
    RenderError error;
    return nl_render_read_screen(renderer, screen, rgba.data(), rgba.size(),
                                 error.data(), error.size());
}

uint64_t Gx2RenderBridge::frame_count() const { return state_->frame - 1; }

std::string Gx2RenderBridge::summary() const {
    std::ostringstream output;
    output << "Frames: " << frame_count() << '\n'
           << "Draws: " << state_->drawn << " of " << state_->draws << '\n';
    for (const auto& [reason, count] : state_->skipped) {
        output << "Skipped " << count << ": " << reason << '\n';
    }
    return output.str();
}

}  // namespace nwii::runtime
