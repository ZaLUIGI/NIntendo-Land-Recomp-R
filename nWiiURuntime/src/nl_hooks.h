#pragma once

#include "runtime/executor.h"

#include <cstdint>
#include <span>

// Trampolines into the Nintendo Land core in rust-nl. Each hands the core the
// guest's registers and memory and takes the registers back.
namespace nwii::runtime {
void core_frame_tick(CPUContext& cpu, GuestMemory& memory);
void core_gamepad_read(CPUContext& cpu, GuestMemory& memory);
void core_remote_read(CPUContext& cpu, GuestMemory& memory);
bool core_account_mii(std::span<uint8_t, 96> mii);
} // namespace nwii::runtime
