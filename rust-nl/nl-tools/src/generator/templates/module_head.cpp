#define NWIIU_STATIC_MODULE_BUILD
#include "nwiiu/static_module.h"

#include "runtime/cpu_context.h"
#include "runtime/executor.h"
#include "runtime/memory.h"
#include "nl_ppc.h"

#include <algorithm>
#include <cstdint>
#include <exception>
#include <limits>

nwii::runtime::NativeThunk find_recompiled_block(uint32_t address);
bool recompiled_hooks_resolved();

namespace {
nwii::runtime::CPUContext to_runtime(const nwiiu_static_cpu_state& source,
                                     uint64_t instruction_limit) {
    nwii::runtime::CPUContext result;
    std::copy_n(source.gpr, 32, result.gpr.begin());
    for (size_t index = 0; index < result.fpr.size(); ++index) {
        result.fpr[index][0] = source.fpr[index][0];
        result.fpr[index][1] = source.fpr[index][1];
    }
    std::copy_n(source.cr, 8, result.cr.begin());
    result.xer = source.xer;
    result.lr = source.lr;
    result.ctr = source.ctr;
    result.pc = source.pc;
    result.fpscr = source.fpscr;
    result.reservation_address = source.reservation_address;
    result.reservation_value = source.reservation_value;
    result.reservation_valid = source.reservation_valid != 0;
    result.instruction_count = source.instruction_count;
    result.native_instruction_endpoint =
        instruction_limit >
                std::numeric_limits<uint64_t>::max() - source.instruction_count
            ? std::numeric_limits<uint64_t>::max()
            : source.instruction_count + instruction_limit;
    return result;
}

void from_runtime(const nwii::runtime::CPUContext& source,
                  nwiiu_static_cpu_state& result) {
    std::copy(source.gpr.begin(), source.gpr.end(), result.gpr);
    for (size_t index = 0; index < source.fpr.size(); ++index) {
        result.fpr[index][0] = source.fpr[index][0];
        result.fpr[index][1] = source.fpr[index][1];
    }
    std::copy(source.cr.begin(), source.cr.end(), result.cr);
    result.xer = source.xer;
    result.lr = source.lr;
    result.ctr = source.ctr;
    result.pc = source.pc;
    result.fpscr = source.fpscr;
    result.reservation_address = source.reservation_address;
    result.reservation_value = source.reservation_value;
    result.reservation_valid = source.reservation_valid;
    result.instruction_count = source.instruction_count;
}

uint32_t run(nwiiu_static_cpu_state* cpu,
             const nwiiu_static_memory* memory,
             uint64_t instruction_limit) {
    if (cpu == nullptr || memory == nullptr || instruction_limit == 0) {
        return NWIIU_STATIC_RESULT_MISS;
    }
    const auto thunk = find_recompiled_block(cpu->pc);
    if (thunk == nullptr) {
        return NWIIU_STATIC_RESULT_MISS;
    }
    auto runtime_cpu = to_runtime(*cpu, instruction_limit);
    try {
        nwii::runtime::GuestMemory runtime_memory(
            nwii::runtime::GuestMemoryCallbacks{
                memory->context,     memory->read8,       memory->read16,
                memory->read32,      memory->read64,      memory->write8,
                memory->write16,     memory->write32,     memory->write64,
                memory->read_bytes, memory->write_bytes,
                static_cast<const uint8_t*>(memory->flat_base),
                memory->flat_size,
            });
        nl_ppc_set_patches(memory->patched_addresses, memory->patched_count);
        // Chain blocks inside the module. Returning after each one made the
        // host marshal the whole CPU state four times per block, twice on its
        // side and twice here, for an average of about thirty guest
        // instructions of work. Staying in until a miss or the budget runs out
        // amortises all four copies.
        const auto entry_count = runtime_cpu.instruction_count;
        auto next = thunk;
        while (next != nullptr) {
            const auto before = runtime_cpu.instruction_count;
            next(runtime_cpu, runtime_memory);
            if (runtime_cpu.instruction_count == before) {
                break;  // the block refused: a guard fired or the budget is out
            }
            if (runtime_cpu.instruction_count >= instruction_limit) {
                break;
            }
            next = find_recompiled_block(runtime_cpu.pc);
        }
        if (runtime_cpu.instruction_count == entry_count) {
            return NWIIU_STATIC_RESULT_MISS;
        }
        from_runtime(runtime_cpu, *cpu);
        return NWIIU_STATIC_RESULT_EXECUTED;
    } catch (const std::exception&) {
        from_runtime(runtime_cpu, *cpu);
        return NWIIU_STATIC_RESULT_FAULT;
    }
}

constexpr nwiiu_static_module kModule{
    NWIIU_STATIC_MODULE_ABI_VERSION,
    sizeof(nwiiu_static_module),
