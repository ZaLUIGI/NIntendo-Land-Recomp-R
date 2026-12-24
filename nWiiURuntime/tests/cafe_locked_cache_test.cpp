#include "runtime/cafe_abi.h"
#include "runtime/machine.h"
#include "test_support.h"

#include <array>
#include <cstdint>
#include <string_view>

namespace {
using nwii::runtime::ExecutionImage;
using nwii::runtime::Machine;
using nwii::runtime::StopCategory;
namespace abi = nwii::runtime::abi;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kImportBase = 0xC0001000;

constexpr std::array<std::string_view, 9> kImports{
    "LCGetMaxSize",  "LCAlloc",       "LCDealloc",
    "LCGetUnallocated", "LCEnableDMA", "LCDisableDMA",
    "LCLoadDMABlocks", "LCStoreDMABlocks", "LCWaitDMAQueue",
};
constexpr uint32_t kGetMaxSize = kImportBase;
constexpr uint32_t kAlloc = kImportBase + 4;
constexpr uint32_t kDealloc = kImportBase + 8;
constexpr uint32_t kGetUnallocated = kImportBase + 12;
constexpr uint32_t kEnableDma = kImportBase + 16;
constexpr uint32_t kDisableDma = kImportBase + 20;
constexpr uint32_t kLoadBlocks = kImportBase + 24;
constexpr uint32_t kStoreBlocks = kImportBase + 28;
constexpr uint32_t kWaitQueue = kImportBase + 32;

ExecutionImage make_image() {
    ExecutionImage image;
    image.stack_base = 0x4FF00000;
    image.stack_top = 0x50000000;
    image.memory.map(kReturn, 0x20, {true, false, true},
                     {reinterpret_cast<const uint8_t*>(
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"),
                      0x20});
    image.memory.map(kData, 0x2000, {true, true, false});
    for (size_t index = 0; index < kImports.size(); ++index) {
        image.imports.emplace(
            kImportBase + static_cast<uint32_t>(index) * 4,
            nwii::runtime::ImportTarget{"coreinit",
                                        std::string{kImports[index]}});
    }
    return image;
}

// Calls an import from the main thread, which runs on `core`.
uint32_t call(Machine& machine, uint32_t core, uint32_t address,
              std::array<uint32_t, 3> args = {}) {
    machine.set_thread_affinity(machine.main_thread_address(), 1u << core);
    auto& cpu = machine.main_context();
    cpu.running = true;
    cpu.pc = address;
    cpu.lr = kReturn;
    for (size_t index = 0; index < args.size(); ++index) {
        cpu.gpr[index + 3] = args[index];
    }
    const auto stop = machine.run(1, 1);
    test::require(stop.category == StopCategory::instruction_budget,
                  "locked cache call returns to the guest");
    return cpu.gpr[3];
}

constexpr uint32_t core_base(uint32_t core) {
    return abi::kLockedCacheBase + core * abi::kLockedCacheCoreStride;
}

void test_cache_areas_are_mapped_for_every_core() {
    auto image = make_image();
    Machine machine(image);
    for (uint32_t core = 0; core < 3; ++core) {
        image.memory.write32(core_base(core), 0x11223344 + core, 0);
        image.memory.write32(core_base(core) + abi::kLockedCacheSize - 4, 1,
                             0);
        test::require(image.memory.read32(core_base(core), 0) ==
                          0x11223344 + core,
                      "each core has a writable locked cache area");
    }
    test::require(call(machine, 0, kGetMaxSize) == 0x4000,
                  "LCGetMaxSize is the size of one cache");
}

void test_lc_alloc_rounds_up_and_reuses_freed_blocks() {
    auto image = make_image();
    Machine machine(image);
    test::require(call(machine, 0, kAlloc, {1}) == core_base(0),
                  "LCAlloc starts at the cache base");
    test::require(call(machine, 0, kAlloc, {0x201}) == core_base(0) + 0x200,
                  "LCAlloc places the next block after the first");
    test::require(call(machine, 0, kGetUnallocated) == 0x4000 - 0x600,
                  "allocations take whole 512-byte blocks");
    call(machine, 0, kDealloc, {core_base(0)});
    test::require(call(machine, 0, kAlloc, {0x200}) == core_base(0),
                  "LCDealloc frees a block for reuse");
    test::require(call(machine, 0, kAlloc, {0x400}) == core_base(0) + 0x600,
                  "a block that does not fit the gap goes after it");
    test::require(call(machine, 0, kAlloc, {0}) == 0 &&
                      call(machine, 0, kAlloc, {0x4001}) == 0,
                  "LCAlloc rejects an empty or oversized request");
}

void test_lc_alloc_exhaustion_and_free() {
    auto image = make_image();
    Machine machine(image);
    test::require(call(machine, 1, kAlloc, {0x4000}) == core_base(1),
                  "one allocation can take the whole cache");
    test::require(call(machine, 1, kAlloc, {1}) == 0 &&
                      call(machine, 1, kGetUnallocated) == 0,
                  "LCAlloc fails when the cache is used up");
    call(machine, 1, kDealloc, {core_base(1)});
    test::require(call(machine, 1, kGetUnallocated) == 0x4000,
                  "freeing the only allocation empties the cache");
}

void test_lc_allocation_state_is_per_core() {
    auto image = make_image();
    Machine machine(image);
    call(machine, 0, kAlloc, {0x1000});
    test::require(call(machine, 1, kGetUnallocated) == 0x4000 &&
                      call(machine, 2, kAlloc, {0x200}) == core_base(2) &&
                      call(machine, 1, kAlloc, {0x200}) == core_base(1),
                  "each core allocates from its own cache");
    test::require(call(machine, 0, kGetUnallocated) == 0x3000,
                  "an allocation on another core leaves this core alone");
}

void test_lc_dealloc_ignores_addresses_that_start_no_allocation() {
    auto image = make_image();
    Machine machine(image);
    call(machine, 0, kAlloc, {0x400});
    call(machine, 0, kDealloc, {core_base(0) + 0x200});
    call(machine, 0, kDealloc, {core_base(0) + 0x10});
    call(machine, 0, kDealloc, {core_base(1)});
    call(machine, 0, kDealloc, {core_base(0) + 0x800});
    test::require(call(machine, 0, kGetUnallocated) == 0x4000 - 0x400,
                  "LCDealloc leaves the cache alone for a bad address");
}

void test_lc_dma_copies_blocks_both_ways() {
    auto image = make_image();
    Machine machine(image);
    for (uint32_t offset = 0; offset < 0x1000; ++offset) {
        image.memory.write8(kData + offset, static_cast<uint8_t>(offset * 7),
                            0);
    }
    call(machine, 0, kLoadBlocks, {core_base(0), kData, 2});
    bool loaded = true;
    for (uint32_t offset = 0; offset < 64; ++offset) {
        loaded = loaded && image.memory.read8(core_base(0) + offset, 0) ==
                               static_cast<uint8_t>(offset * 7);
    }
    test::require(loaded && image.memory.read8(core_base(0) + 64, 0) == 0,
                  "LCLoadDMABlocks copies whole 32-byte blocks into the cache");

    call(machine, 0, kStoreBlocks, {kData + 0x1000, core_base(0), 1});
    test::require(image.memory.read32(kData + 0x1000, 0) ==
                      image.memory.read32(core_base(0), 0) &&
                      image.memory.read32(kData + 0x101C, 0) ==
                          image.memory.read32(core_base(0) + 0x1C, 0) &&
                      image.memory.read32(kData + 0x1020, 0) == 0,
                  "LCStoreDMABlocks copies blocks from the cache to memory");

    call(machine, 0, kLoadBlocks, {core_base(0), kData, 0});
    test::require(image.memory.read8(core_base(0) + 0xFFF, 0) ==
                      image.memory.read8(kData + 0xFFF, 0) &&
                      image.memory.read8(core_base(0) + 0x1000, 0) == 0,
                  "a block count of zero transfers 128 blocks");
}

void test_lc_dma_faults_outside_mapped_memory() {
    auto image = make_image();
    Machine machine(image);
    auto& cpu = machine.main_context();
    cpu.running = true;
    cpu.pc = kLoadBlocks;
    cpu.lr = kReturn;
    cpu.gpr[3] = core_base(0);
    cpu.gpr[4] = 0x70000000;
    cpu.gpr[5] = 1;
    test::require(machine.run(1, 1).category == StopCategory::guest_fault,
                  "LCLoadDMABlocks faults on an unmapped source");
}

void test_lc_dma_queue_and_enable_calls_return_at_once() {
    auto image = make_image();
    Machine machine(image);
    test::require(call(machine, 0, kEnableDma) == 1 &&
                      call(machine, 0, kWaitQueue, {1}) == 0 &&
                      call(machine, 0, kDisableDma) == 1,
                  "DMA enable, wait and disable return without waiting");
}
} // namespace

int main() {
    test_cache_areas_are_mapped_for_every_core();
    test_lc_alloc_rounds_up_and_reuses_freed_blocks();
    test_lc_alloc_exhaustion_and_free();
    test_lc_allocation_state_is_per_core();
    test_lc_dealloc_ignores_addresses_that_start_no_allocation();
    test_lc_dma_copies_blocks_both_ways();
    test_lc_dma_faults_outside_mapped_memory();
    test_lc_dma_queue_and_enable_calls_return_at_once();
}
