#include "runtime/cafe_video_interface.h"

#include "runtime/cpu_context.h"
#include "runtime/memory.h"

#include <string>

namespace nwii::runtime {
void CafeVideoInterface::fault(const CPUContext& cpu, const char* what,
                               uint32_t value) const {
    throw GuestFault(std::string{"video interface "} + what + " " +
                         std::to_string(value),
                     value, 4, cpu.pc, MemoryAccess::read);
}

uint32_t CafeVideoInterface::direct_index(const CPUContext& cpu,
                                          uint32_t interface,
                                          uint32_t offset) const {
    if (interface != kDirectInterfaceId) {
        fault(cpu, "interface", interface);
    }
    if (offset % 2 != 0 || offset / 2 >= kRegisterCount) {
        fault(cpu, "register offset", offset);
    }
    return offset / 2;
}

uint32_t CafeVideoInterface::window_index(const CPUContext& cpu) const {
    if ((window_control_ & kWindowOpenBit) == 0) {
        fault(cpu, "data window closed, interface", cpu.gpr[3]);
    }
    if (window_index_ >= kRegisterCount) {
        fault(cpu, "register index", window_index_);
    }
    return window_index_;
}

uint16_t CafeVideoInterface::read_direct(const CPUContext& cpu) {
    return registers_[direct_index(cpu, cpu.gpr[3], cpu.gpr[4])];
}

void CafeVideoInterface::write_direct(const CPUContext& cpu) {
    registers_[direct_index(cpu, cpu.gpr[4], cpu.gpr[5])] =
        static_cast<uint16_t>(cpu.gpr[3]);
}

uint32_t CafeVideoInterface::read_window(const CPUContext& cpu) {
    switch (cpu.gpr[4]) {
    case kDataRegister:
        return registers_[window_index(cpu)];
    case kIndexRegister:
        return window_index_;
    case kControlRegister:
        return window_control_;
    default:
        fault(cpu, "window register", cpu.gpr[4]);
    }
}

void CafeVideoInterface::write_window(const CPUContext& cpu) {
    const uint32_t value = cpu.gpr[5];
    switch (cpu.gpr[4]) {
    case kDataRegister:
        registers_[window_index(cpu)] = static_cast<uint16_t>(value);
        return;
    case kIndexRegister:
        window_index_ = value;
        return;
    case kControlRegister:
        window_control_ = value;
        return;
    default:
        fault(cpu, "window register", cpu.gpr[4]);
    }
}
} // namespace nwii::runtime
