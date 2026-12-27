// The sound frames of a CafeRuntime.
#include "runtime/cafe_runtime.h"

#include "nl_sound.h"

namespace nwii::runtime {
static_assert(CafeRuntime::kAudioFrameSamples == NL_SOUND_FRAME_SAMPLES);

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

void CafeRuntime::queue_audio_frame() {
    if (machine_ == nullptr) {
        return;
    }
    call_with_console(image_.memory, machine_, [&](const NlConsole& console) {
        return nl_sound_start_frame(sound_.get(), &console);
    });
}

void CafeRuntime::service_audio_frame() {
    nl_sound_video_frame(sound_.get());
    // One at a time, so that those left after an exception stay due.
    while (nl_sound_take_due_frame(sound_.get())) {
        queue_audio_frame();
    }
}
} // namespace nwii::runtime
