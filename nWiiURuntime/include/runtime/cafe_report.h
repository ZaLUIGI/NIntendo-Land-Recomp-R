#pragma once

#include <cstdint>
#include <string>

namespace nwii::runtime {
class CafeRuntime;
class GuestMemory;
struct CPUContext;

// A guest string, cut off at the first byte that cannot be read.
std::string guest_text(const GuestMemory& memory, uint32_t address);

// Expands the printf format in register r(3 + format_argument) with the
// variadic arguments that follow it.
std::string format_guest_text(const CPUContext& cpu, const GuestMemory& memory,
                              uint32_t format_argument);

// The return addresses saved in the stack frames, innermost first.
std::string guest_call_chain(const CPUContext& cpu, const GuestMemory& memory);

// The calls a program logs through, sent to the host's error stream.
void register_report_handlers(CafeRuntime& runtime);
} // namespace nwii::runtime
