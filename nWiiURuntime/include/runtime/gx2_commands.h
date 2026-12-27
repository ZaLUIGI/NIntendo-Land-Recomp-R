#pragma once

#include <cstdint>
#include <string_view>

namespace nwii::runtime {
// True for the GX2 calls that write commands for the GPU, and so go into a
// display list while one is being recorded. The others act at once.
bool is_gx2_gpu_command(std::string_view symbol);
} // namespace nwii::runtime
