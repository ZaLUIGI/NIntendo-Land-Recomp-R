#pragma once

#include "runtime/cafe_abi.h"

#include <array>
#include <cstdint>

namespace nwii::runtime {
class CafeRuntime;
class Machine;
struct ExecutionImage;
class GuestMemory;
struct CPUContext;

// Per-core locked cache areas with a block allocator; DMA copies at once.
class CafeLockedCache {
public:
    explicit CafeLockedCache(ExecutionImage& image);
    CafeLockedCache(const CafeLockedCache&) = delete;
    CafeLockedCache& operator=(const CafeLockedCache&) = delete;
    CafeLockedCache(CafeLockedCache&&) = delete;
    CafeLockedCache& operator=(CafeLockedCache&&) = delete;

    void attach_machine(Machine& machine) { machine_ = &machine; }
    void register_handlers(CafeRuntime& runtime);

private:
    static constexpr uint32_t kBlockCount =
        abi::kLockedCacheSize / abi::kLockedCacheGranularity;
    enum class BlockUse : uint8_t { free, reserved, last_of_allocation };

    using CoreBlocks = std::array<BlockUse, kBlockCount>;

    CoreBlocks& current_blocks(CPUContext& cpu);
    uint32_t core_base() const;
    uint32_t allocate(CPUContext& cpu, uint32_t size);
    void deallocate(CPUContext& cpu, uint32_t address);
    uint32_t unallocated_bytes(CPUContext& cpu);
    void copy_blocks(CPUContext& cpu);

    GuestMemory& memory_;
    Machine* machine_{};
    std::array<CoreBlocks, abi::kLockedCacheCoreCount> blocks_{};
};
} // namespace nwii::runtime
