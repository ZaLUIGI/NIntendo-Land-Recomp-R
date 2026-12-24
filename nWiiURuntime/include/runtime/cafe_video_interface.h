#pragma once

#include <array>
#include <cstdint>

namespace nwii::runtime {
struct CPUContext;

// Legacy video interface registers, kept as plain storage with no side effects.
class CafeVideoInterface {
public:
    static constexpr uint32_t kDirectInterfaceId = 0;
    static constexpr uint32_t kWindowInterfaceId = 3;

    uint16_t read_direct(const CPUContext& cpu);
    void write_direct(const CPUContext& cpu);
    uint32_t read_window(const CPUContext& cpu);
    void write_window(const CPUContext& cpu);

private:
    static constexpr uint32_t kRegisterCount = 64;
    static constexpr uint32_t kDataRegister = 0;
    static constexpr uint32_t kIndexRegister = 2;
    static constexpr uint32_t kControlRegister = 3;
    static constexpr uint32_t kWindowOpenBit = 1;

    [[noreturn]] void fault(const CPUContext& cpu, const char* what,
                            uint32_t value) const;
    uint32_t direct_index(const CPUContext& cpu, uint32_t interface,
                          uint32_t offset) const;
    uint32_t window_index(const CPUContext& cpu) const;

    std::array<uint16_t, kRegisterCount> registers_{};
    uint32_t window_control_{};
    uint32_t window_index_{};
};
} // namespace nwii::runtime
