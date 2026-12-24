#pragma once

// Joins a title to the windows, sound and controls in rust-nl/nl-render.

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

namespace nwii::runtime {
class CafeRuntime;
struct ExecutionImage;

struct Gx2RenderOptions {
    std::filesystem::path shader_pack;
    std::filesystem::path title_root;
    std::string program_name;
    bool windows{true};
    bool debug{};
};

class Gx2RenderBridge {
public:
    // Takes over the runtime's GX2 events and, with windows, its GamePad and
    // TV sound. Throws when the pack or the device cannot be had.
    Gx2RenderBridge(ExecutionImage& image, CafeRuntime& cafe,
                    const Gx2RenderOptions& options);
    ~Gx2RenderBridge();
    Gx2RenderBridge(const Gx2RenderBridge&) = delete;
    Gx2RenderBridge& operator=(const Gx2RenderBridge&) = delete;

    // False once a window has been asked to close.
    bool pump_events();

    // Screen 0 is the TV, 1 the GamePad. `rgba` gets rows from the top; false
    // while nothing has been shown there.
    bool read_screen(uint32_t screen, std::vector<uint8_t>& rgba,
                     uint32_t& width, uint32_t& height);

    uint64_t frame_count() const;
    // Frames, draws and what was skipped, one line each.
    std::string summary() const;

    struct State;

private:
    std::unique_ptr<State> state_;
};

}  // namespace nwii::runtime
