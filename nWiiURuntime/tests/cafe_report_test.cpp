#include "runtime/cafe_report.h"

#include "runtime/cpu_context.h"
#include "runtime/memory.h"
#include "test_support.h"

#include <bit>
#include <span>
#include <string_view>

namespace {
constexpr uint32_t kText = 0x1000;
constexpr uint32_t kName = 0x1100;
constexpr uint32_t kStack = 0x1200;

void put_text(nwii::runtime::GuestMemory& memory, uint32_t address,
              std::string_view text) {
    memory.write_bytes(
        address,
        std::span(reinterpret_cast<const uint8_t*>(text.data()), text.size()),
        0);
    memory.write8(address + static_cast<uint32_t>(text.size()), 0, 0);
}
} // namespace

int main() {
    nwii::runtime::GuestMemory memory;
    memory.map(kText, 0x300, {true, true, false});
    put_text(memory, kName, "Mii");
    put_text(memory, kText, "%s %d %04X %.2f %llu %c%% %u %u");
    nwii::runtime::CPUContext cpu;
    cpu.gpr[1] = kStack;
    cpu.gpr[3] = kText;
    cpu.gpr[4] = kName;
    cpu.gpr[5] = static_cast<uint32_t>(-5);
    cpu.gpr[6] = 0xAB;
    cpu.gpr[7] = 1;
    cpu.gpr[8] = 2;
    cpu.gpr[9] = 'z';
    cpu.gpr[10] = 7;
    memory.write32(kStack + 8, 9, 0);
    cpu.fpr[1][0] = std::bit_cast<uint64_t>(1.5);
    test::require(nwii::runtime::format_guest_text(cpu, memory, 0) ==
                      "Mii -5 00AB 1.50 4294967298 z% 7 9",
                  "each argument comes from where the ABI puts it");
    test::require(nwii::runtime::guest_text(memory, 0x9000).empty(),
                  "an unreadable string is empty");
}
