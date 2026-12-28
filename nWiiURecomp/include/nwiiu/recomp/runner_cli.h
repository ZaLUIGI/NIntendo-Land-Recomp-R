#pragma once

#include "nwiiu/analyzer/game_config.h"
#include "runtime/executor.h"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <span>
#include <string>
#include <string_view>

namespace nwiiu::recomp {
// The profile without `--config`: WWHD's target and hooks, as in
// configs/analyze-default.toml.
const analyzer::GameConfig& builtin_profile();

struct RunnerOptions {
    std::filesystem::path input;
    std::filesystem::path title_root;
    std::optional<std::filesystem::path> save_root;
    std::optional<std::filesystem::path> shared_font;
    // Absent means the caller's built-in profile decides. The generated runner
    // ignores this: its profile is compiled in.
    std::optional<std::filesystem::path> config;
    uint64_t max_instructions{};
    bool trace{};
    bool window{};
    // Translated shaders, for a runner that draws with them.
    std::optional<std::filesystem::path> shader_pack;
};

RunnerOptions parse_runner_options(std::span<const std::string_view> args);
std::string format_stop(const nwii::runtime::ExecutionStop& stop);
std::string format_trace(const nwii::runtime::ExecutionStop& stop);
} // namespace nwiiu::recomp
