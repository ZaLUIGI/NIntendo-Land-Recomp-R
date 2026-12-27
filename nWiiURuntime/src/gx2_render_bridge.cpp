#include "gx2_helper_shaders.h"

#include "nl_draw.h"
#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/gx2_render_bridge.h"
#include "runtime/gx2_runtime.h"

#include <algorithm>
#include <array>
#include <exception>
#include <stdexcept>
#include <string_view>

namespace nwii::runtime {
namespace {
struct BridgeDeleter {
    void operator()(NlBridge* bridge) const { nl_bridge_destroy(bridge); }
};

NlText as_text(std::string_view text) {
    return {reinterpret_cast<const uint8_t*>(text.data()), text.size()};
}

NlText as_text(std::u8string_view text) {
    return {reinterpret_cast<const uint8_t*>(text.data()), text.size()};
}

std::string as_string(NlText text) {
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}
}  // namespace

// The events and the display are handled in rust-nl/nl-draw.
struct Gx2RenderBridge::State {
    CafeRuntime& cafe;
    std::unique_ptr<NlBridge, BridgeDeleter> bridge{};
    // Why the last sound frame failed: it cannot unwind through the caller.
    std::exception_ptr sound_fault{};
    std::string sound_reason{};
};

namespace {
bool queue_frame(void* context, NlText* reason) {
    auto& state = *static_cast<Gx2RenderBridge::State*>(context);
    try {
        state.cafe.queue_audio_frame();
        return true;
    } catch (const std::exception& error) {
        state.sound_reason = error.what();
        state.sound_fault = std::current_exception();
    } catch (...) {
        state.sound_reason.clear();
        state.sound_fault = std::current_exception();
    }
    *reason = as_text(std::string_view{state.sound_reason});
    return false;
}

bool take_frame(void* context, int16_t* out) {
    auto& state = *static_cast<Gx2RenderBridge::State*>(context);
    std::array<int16_t, CafeRuntime::kAudioFrameSamples> samples;
    if (!state.cafe.pop_audio_frame(samples)) {
        return false;
    }
    std::copy(samples.begin(), samples.end(), out);
    return true;
}
}  // namespace

Gx2RenderBridge::Gx2RenderBridge(ExecutionImage&, CafeRuntime& cafe,
                                 const Gx2RenderOptions& options)
    : state_(new State{cafe}) {
    const std::u8string pack = options.shader_pack.u8string();
    const std::u8string root = options.title_root.u8string();
    NlBridgeConfig config{};
    config.shader_pack = as_text(pack);
    config.title_root = as_text(root);
    config.program_name = as_text(std::string_view{options.program_name});
    config.windows = options.windows;
    config.debug = options.debug;
    config.swizzle_vertex = as_text(std::string_view{kSwizzleVertex});
    config.swizzle_fragment = as_text(std::string_view{kSwizzleFragment});
    config.block_fragment = as_text(std::string_view{kBlockFragment});
    config.empty_fragment = as_text(std::string_view{kEmptyFragment});
    config.sound = {state_.get(), &queue_frame, &take_frame,
                    CafeRuntime::kAudioFrameSamples, CafeRuntime::kAudioRate};
    state_->bridge.reset(
        nl_bridge_create(cafe.gx2().native_handle(), &config));
    const std::string failure =
        as_string(nl_bridge_failure(state_->bridge.get()));
    if (!failure.empty()) {
        throw std::runtime_error(failure);
    }
    if (options.windows) {
        cafe.set_vpad_source(
            [bridge = state_->bridge.get()](
                std::span<uint8_t, CafeRuntime::kVpadStatusSize> status) {
                nl_bridge_read_gamepad(bridge, status.data());
            });
    }
}

Gx2RenderBridge::~Gx2RenderBridge() { state_->cafe.set_vpad_source({}); }

bool Gx2RenderBridge::pump_events() {
    state_->sound_fault = nullptr;
    const bool open = nl_bridge_pump_events(state_->bridge.get());
    if (state_->sound_fault) {
        std::rethrow_exception(state_->sound_fault);
    }
    return open;
}

bool Gx2RenderBridge::read_screen(uint32_t screen, std::vector<uint8_t>& rgba,
                                  uint32_t& width, uint32_t& height) {
    NlBridge* bridge = state_->bridge.get();
    if (!nl_bridge_screen_size(bridge, screen, &width, &height)) {
        return false;
    }
    rgba.resize(size_t{width} * height * 4);
    return nl_bridge_read_screen(bridge, screen, rgba.data(), rgba.size());
}

uint64_t Gx2RenderBridge::frame_count() const {
    return nl_bridge_frame_count(state_->bridge.get());
}

std::string Gx2RenderBridge::summary() const {
    return as_string(nl_bridge_summary(state_->bridge.get()));
}

}  // namespace nwii::runtime
