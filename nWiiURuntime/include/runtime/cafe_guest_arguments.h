#pragma once

#include "runtime/cpu_context.h"
#include "runtime/memory.h"

#include <array>
#include <bit>
#include <cstdint>

namespace nwii::runtime {
using Vec3 = std::array<float, 3>;
// The x, y and z axes of an orientation, as 36 consecutive big-endian floats.
using Direction = std::array<Vec3, 3>;

inline float float_argument(const CPUContext& cpu, uint32_t fpr) {
    return static_cast<float>(std::bit_cast<double>(cpu.fpr[fpr][0]));
}

inline void return_float(CPUContext& cpu, float value) {
    cpu.fpr[1][0] = std::bit_cast<uint64_t>(static_cast<double>(value));
}

inline Direction read_direction(GuestMemory& memory, uint32_t address,
                                uint32_t pc) {
    Direction direction;
    for (uint32_t axis = 0; axis < direction.size(); ++axis) {
        for (uint32_t part = 0; part < direction[axis].size(); ++part) {
            direction[axis][part] = std::bit_cast<float>(
                memory.read32(address + (axis * 3 + part) * 4, pc));
        }
    }
    return direction;
}
} // namespace nwii::runtime
