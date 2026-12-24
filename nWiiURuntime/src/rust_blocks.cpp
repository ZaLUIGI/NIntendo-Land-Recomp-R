// What recompiled code calls in the runtime, declared in nl-ppc/src/host.rs.
#include "runtime/cpu_context.h"
#include "runtime/executor.h"
#include "runtime/memory.h"

#include <cstddef>
#include <type_traits>

namespace nwii::runtime {
// Recompiled code reads these fields itself, so nl-ppc declares them again.
struct RustLayout {
    static_assert(std::is_standard_layout_v<GuestMemory>);
    static_assert(offsetof(GuestMemory, flat_base_) == 0);
    static_assert(sizeof(MemoryAccess) == sizeof(uint32_t));
    static_assert(offsetof(CPUContext, fpr) == 128);
    static_assert(offsetof(CPUContext, cr) == 640);
    static_assert(offsetof(CPUContext, xer) == 648);
    static_assert(offsetof(CPUContext, lr) == 652);
    static_assert(offsetof(CPUContext, ctr) == 656);
    static_assert(offsetof(CPUContext, pc) == 660);
    static_assert(offsetof(CPUContext, fpscr) == 664);
    static_assert(offsetof(CPUContext, reservation_address) == 668);
    static_assert(offsetof(CPUContext, reservation_value) == 672);
    static_assert(offsetof(CPUContext, reservation_valid) == 676);
    static_assert(offsetof(CPUContext, instruction_count) == 680);
    static_assert(offsetof(CPUContext, native_instruction_endpoint) == 688);
    static_assert(offsetof(CPUContext, native_executor) == 696);
};
}

using nwii::runtime::Executor;
using nwii::runtime::GuestMemory;
using nwii::runtime::MemoryAccess;

extern "C" {
uint8_t nl_ppc_read8(const GuestMemory& memory, uint32_t address, uint32_t pc) {
    return memory.read8(address, pc);
}

uint16_t nl_ppc_read16(const GuestMemory& memory, uint32_t address,
                       uint32_t pc) {
    return memory.read16(address, pc);
}

uint32_t nl_ppc_read32(const GuestMemory& memory, uint32_t address,
                       uint32_t pc) {
    return memory.read32(address, pc);
}

uint64_t nl_ppc_read64(const GuestMemory& memory, uint32_t address,
                       uint32_t pc) {
    return memory.read64(address, pc);
}

void nl_ppc_write8(GuestMemory& memory, uint32_t address, uint8_t value,
                   uint32_t pc) {
    memory.write8(address, value, pc);
}

void nl_ppc_write16(GuestMemory& memory, uint32_t address, uint16_t value,
                    uint32_t pc) {
    memory.write16(address, value, pc);
}

void nl_ppc_write32(GuestMemory& memory, uint32_t address, uint32_t value,
                    uint32_t pc) {
    memory.write32(address, value, pc);
}

void nl_ppc_write64(GuestMemory& memory, uint32_t address, uint64_t value,
                    uint32_t pc) {
    memory.write64(address, value, pc);
}

void nl_ppc_check(const GuestMemory& memory, uint32_t address, uint32_t size,
                  uint32_t pc, MemoryAccess access) {
    memory.validate_range(address, size, pc, access);
}

bool nl_ppc_is_patched(const Executor& executor, uint32_t address) {
    return executor.is_patched(address);
}

void nl_ppc_register(Executor& executor, uint32_t address, uint64_t count,
                     nwii::runtime::NativeThunk thunk) {
    executor.register_native(address, count, thunk);
}

[[noreturn]] void nl_ppc_fault(const char* reason, uint32_t address,
                               uint32_t width, uint32_t pc,
                               MemoryAccess access) {
    throw nwii::runtime::GuestFault(reason, address, width, pc, access);
}
}
