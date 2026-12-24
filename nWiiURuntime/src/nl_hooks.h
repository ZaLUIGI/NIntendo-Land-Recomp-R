#pragma once

#include "runtime/executor.h"

// Trampolines into the Nintendo Land core in rust-nl. Each hands the core the
// guest's registers and memory and takes the registers back.
namespace nwii::runtime {
void core_frame_tick(CPUContext& cpu, GuestMemory& memory);
void core_gamepad_read(CPUContext& cpu, GuestMemory& memory);
void core_remote_read(CPUContext& cpu, GuestMemory& memory);
} // namespace nwii::runtime
