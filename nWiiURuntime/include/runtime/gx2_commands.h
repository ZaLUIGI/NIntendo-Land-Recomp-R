#pragma once

#include <cstdint>
#include <string_view>

namespace nwii::runtime {
// True for the GX2 calls that write commands for the GPU, and so go into a
// display list while one is being recorded. The others act at once.
bool is_gx2_gpu_command(std::string_view symbol);

// Size of the structure a command's first argument points to, or 0. The guest
// may reuse that memory as soon as the call returns.
uint32_t gx2_command_struct_size(std::string_view symbol);
} // namespace nwii::runtime
