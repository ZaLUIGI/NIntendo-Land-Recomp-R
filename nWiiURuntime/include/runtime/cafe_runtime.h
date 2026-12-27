#pragma once

#include "runtime/executor.h"
#include "runtime/gx2_runtime.h"
#include "runtime/rust_library.h"

#include <array>
#include <functional>
#include <map>
#include <memory>
#include <span>
#include <string>

struct NlSound;

namespace nwii::runtime {
class Machine;
class CafeRuntime {
public:
    explicit CafeRuntime(ExecutionImage& image);
    void attach_machine(Machine& machine) {
        machine_ = &machine;
        gx2_.attach_machine(machine);
    }
    // None for a runtime that only answers calls.
    Machine* machine() const { return machine_; }
    void register_handler(std::string module, std::string symbol,
                          HleHandler handler);
    void register_imports(Executor& executor) const;
    // One video frame's worth of the sound library's frames.
    void service_audio_frame();
    // Runs one of the sound library's 3 ms frames.
    void queue_audio_frame();
    // AXInit gives a 32 kHz renderer.
    static constexpr uint32_t kAudioRate = 32000;
    static constexpr size_t kAudioFrameSamples = kAudioRate * 3 / 1000 * 2;
    void capture_audio_frame(uint32_t data);
    void prepare_audio_frame(uint32_t data);
    bool pop_audio_frame(
        std::array<int16_t, kAudioFrameSamples>& samples);
    const NlSound* rust_sound() const { return sound_.get(); }
    void set_vpad_buttons(uint32_t buttons) {
        vpad_connected_ = true;
        vpad_buttons_ = buttons;
    }
    static constexpr size_t kVpadStatusSize = 0xAC;
    // Fills each GamePad reading, held buttons first; the pressed and released
    // words are worked out here.
    using VpadSource = std::function<void(std::span<uint8_t, kVpadStatusSize>)>;
    void set_vpad_source(VpadSource source) {
        vpad_source_ = std::move(source);
    }
    Gx2Runtime& gx2() { return gx2_; }
    const Gx2Runtime& gx2() const { return gx2_; }

private:
    struct FreeSound {
        void operator()(NlSound* sound) const;
    };

    static bool read_gamepad(void* context, uint8_t* bytes);

    ExecutionImage& image_;
    Machine* machine_{};
    bool vpad_connected_{};
    uint32_t vpad_buttons_{};
    VpadSource vpad_source_;
    RustLibrary system_;
    std::unique_ptr<NlSound, FreeSound> sound_;
    RustLibrary sound_calls_;
    Gx2Runtime gx2_;
    std::map<std::string, std::map<std::string, HleHandler>> handlers_;
};
} // namespace nwii::runtime
