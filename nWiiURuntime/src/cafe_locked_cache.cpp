#include "runtime/cafe_locked_cache.h"

#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/machine.h"

#include <algorithm>
#include <vector>

namespace nwii::runtime {
CafeLockedCache::CafeLockedCache(ExecutionImage& image)
    : memory_(image.memory) {
    for (uint32_t core = 0; core < abi::kLockedCacheCoreCount; ++core) {
        memory_.map(abi::kLockedCacheBase +
                        core * abi::kLockedCacheCoreStride,
                    abi::kLockedCacheSize, {true, true, false});
    }
}

CafeLockedCache::CoreBlocks& CafeLockedCache::current_blocks(CPUContext& cpu) {
    if (machine_ == nullptr) {
        throw GuestFault("locked cache requires Cafe scheduler", cpu.pc, 4,
                         cpu.pc, MemoryAccess::read);
    }
    return blocks_[machine_->current_core_id()];
}

uint32_t CafeLockedCache::core_base() const {
    return abi::kLockedCacheBase +
           machine_->current_core_id() * abi::kLockedCacheCoreStride;
}

uint32_t CafeLockedCache::allocate(CPUContext& cpu, uint32_t size) {
    if (size == 0 || size > abi::kLockedCacheSize) {
        return 0;
    }
    auto& blocks = current_blocks(cpu);
    const uint32_t wanted = (size + abi::kLockedCacheGranularity - 1) /
                            abi::kLockedCacheGranularity;
    for (uint32_t first = 0; first + wanted <= kBlockCount; ++first) {
        const auto start = blocks.begin() + first;
        if (std::any_of(start, start + wanted, [](BlockUse use) {
                return use != BlockUse::free;
            })) {
            continue;
        }
        std::fill(start, start + wanted - 1, BlockUse::reserved);
        blocks[first + wanted - 1] = BlockUse::last_of_allocation;
        return core_base() + first * abi::kLockedCacheGranularity;
    }
    return 0;
}

void CafeLockedCache::deallocate(CPUContext& cpu, uint32_t address) {
    auto& blocks = current_blocks(cpu);
    const uint32_t base = core_base();
    if (address < base || address >= base + abi::kLockedCacheSize ||
        (address - base) % abi::kLockedCacheGranularity != 0) {
        return;
    }
    uint32_t index = (address - base) / abi::kLockedCacheGranularity;
    if (blocks[index] == BlockUse::free ||
        (index > 0 && blocks[index - 1] == BlockUse::reserved)) {
        return;
    }
    for (; index < kBlockCount; ++index) {
        const BlockUse use = blocks[index];
        blocks[index] = BlockUse::free;
        if (use == BlockUse::last_of_allocation) {
            break;
        }
    }
}

uint32_t CafeLockedCache::unallocated_bytes(CPUContext& cpu) {
    const auto& blocks = current_blocks(cpu);
    const auto used = std::count_if(blocks.begin(), blocks.end(),
                                    [](BlockUse use) {
                                        return use != BlockUse::free;
                                    });
    return static_cast<uint32_t>(kBlockCount - used) *
           abi::kLockedCacheGranularity;
}

void CafeLockedCache::copy_blocks(CPUContext& cpu) {
    uint32_t blocks = cpu.gpr[5];
    if (blocks == 0) {
        blocks = abi::kLockedCacheMaxDmaBlocks;
    }
    const uint32_t destination = cpu.gpr[3];
    const uint32_t source = cpu.gpr[4];
    const uint32_t size = blocks * abi::kLockedCacheDmaBlockSize;
    memory_.validate_range(source, size, cpu.pc, MemoryAccess::read);
    memory_.validate_range(destination, size, cpu.pc, MemoryAccess::write);
    std::vector<uint8_t> bytes(size);
    memory_.read_bytes(source, bytes, cpu.pc);
    memory_.write_bytes(destination, bytes, cpu.pc);
}

void CafeLockedCache::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "LCGetMaxSize", [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = abi::kLockedCacheSize;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCAlloc", [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = allocate(cpu, cpu.gpr[3]);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCDealloc", [this](CPUContext& cpu, GuestMemory&) {
            deallocate(cpu, cpu.gpr[3]);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCGetUnallocated",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = unallocated_bytes(cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCEnableDMA", [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCDisableDMA", [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCLoadDMABlocks",
        [this](CPUContext& cpu, GuestMemory&) {
            copy_blocks(cpu);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCStoreDMABlocks",
        [this](CPUContext& cpu, GuestMemory&) {
            copy_blocks(cpu);
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "LCWaitDMAQueue", [](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = 0;
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
