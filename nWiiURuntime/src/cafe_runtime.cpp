#include "runtime/cafe_runtime.h"
#include "nl_sound.h"
#include "nl_system.h"
#include "runtime/gx2_commands.h"
#include "runtime/machine.h"

#include <stdexcept>
#include <utility>

#ifdef NWIIU_NL_CORE
#include "nl_core.h"
#endif

namespace nwii::runtime {
static_assert(CafeRuntime::kAudioFrameSamples == NL_SOUND_FRAME_SAMPLES);

namespace {
#ifdef NWIIU_NL_CORE
constexpr NlMiiSource kAccountMii = &nl_account_mii;
#else
constexpr NlMiiSource kAccountMii = nullptr;
#endif
} // namespace

CafeRuntime::CafeRuntime(ExecutionImage& image)
    : image_(image), system_(nl_system_new(kAccountMii, {this, read_gamepad})),
      sound_(nl_sound_new()), sound_calls_(nl_sound_library(sound_.get())),
      gx2_(image) {
    system_.register_handlers(*this);
    sound_calls_.register_handlers(*this);
    gx2_.register_handlers(*this);
}

void CafeRuntime::FreeSound::operator()(NlSound* sound) const {
    nl_sound_free(sound);
}

bool CafeRuntime::read_gamepad(void* context, uint8_t* bytes) {
    const auto& runtime = *static_cast<const CafeRuntime*>(context);
    const std::span<uint8_t, kVpadStatusSize> status{bytes, kVpadStatusSize};
    if (runtime.vpad_source_) {
        runtime.vpad_source_(status);
        return true;
    }
    if (!runtime.vpad_connected_) {
        return false;
    }
    for (size_t byte = 0; byte < 4; ++byte) {
        status[byte] =
            static_cast<uint8_t>(runtime.vpad_buttons_ >> (24 - byte * 8));
    }
    // Nothing touches the screen: both coordinates are unusable.
    status[0x59] = status[0x61] = status[0x69] = 3;
    status[0xA1] = 4;
    return true;
}

void CafeRuntime::prepare_audio_frame(uint32_t data) {
    call_with_console(image_.memory, machine_, [&](const NlConsole& console) {
        return nl_sound_before_callback(sound_.get(), &console, data);
    });
}

void CafeRuntime::capture_audio_frame(uint32_t data) {
    call_with_console(image_.memory, machine_, [&](const NlConsole& console) {
        return nl_sound_after_callback(sound_.get(), &console, data);
    });
}

bool CafeRuntime::pop_audio_frame(
    std::array<int16_t, kAudioFrameSamples>& samples) {
    return nl_sound_take_frame(sound_.get(), samples.data());
}

bool CafeRuntime::sound_protected() const {
    return nl_sound_is_protected(sound_.get());
}

void CafeRuntime::queue_audio_frame() {
    if (machine_ == nullptr) {
        return;
    }
    call_with_console(image_.memory, machine_, [&](const NlConsole& console) {
        return nl_sound_start_frame(sound_.get(), &console);
    });
}

void CafeRuntime::service_audio_frame() {
    // A video frame lasts 50/9 of these.
    audio_phase_ += 50;
    while (audio_phase_ >= 9) {
        audio_phase_ -= 9;
        queue_audio_frame();
    }
}

void CafeRuntime::register_handler(std::string module, std::string symbol,
                                   HleHandler handler) {
    const bool records_display_command =
        module == "gx2" && is_gx2_gpu_command(symbol);
    if (records_display_command) {
        const uint32_t command =
            gx2_.register_display_list_handler(symbol, handler);
        handler = [this, command, handler = std::move(handler)](
                      CPUContext& cpu, GuestMemory& memory) {
            const CPUContext recorded = cpu;
            if (gx2_.record_display_list_command(command, recorded)) {
                return HleAction::return_to_lr;
            }
            return handler(cpu, memory);
        };
    }
    auto module_it = handlers_.try_emplace(std::move(module)).first;
    const auto [handler_it, inserted] =
        module_it->second.emplace(std::move(symbol), std::move(handler));
    if (!inserted) {
        throw std::invalid_argument("Cafe handler pair already registered: " +
                                    module_it->first + "::" +
                                    handler_it->first);
    }
}

void CafeRuntime::register_imports(Executor& executor) const {
    for (const auto& [address, target] : image_.imports) {
        const auto module = handlers_.find(target.module);
        if (module == handlers_.end()) {
            continue;
        }
        const auto handler = module->second.find(target.symbol);
        if (handler != module->second.end()) {
            executor.register_hle(address, handler->second);
        }
    }
}
} // namespace nwii::runtime
