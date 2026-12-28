// Runs each instruction as recompiled code and in the interpreter, from the
// same random state, and compares what is left.
#include "nwiiu/static_module.h"
#include "runtime/cpu_context.h"
#include "runtime/execution_image.h"
#include "runtime/executor.h"
#include "runtime/memory.h"
#include "test_support.h"

#include <algorithm>
#include <array>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <optional>
#include <random>
#include <span>
#include <string>
#include <tuple>
#include <vector>

// The host reads a module through this layout.
static_assert(sizeof(nwiiu_static_module::title_version) == sizeof(uint32_t));
static_assert(offsetof(nwiiu_static_module, title_version) == 16);
static_assert(offsetof(nwiiu_static_module, reserved) == 20);
static_assert(offsetof(nwiiu_static_module, run) == 24);

extern "C" void dispatch_recompiled_blocks_0000(nwii::runtime::CPUContext&,
                                                nwii::runtime::GuestMemory&);
extern "C" void register_recompiled_blocks_0000(nwii::runtime::Executor&);

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::GuestFault;

constexpr uint32_t kCode = 0x1000;
constexpr uint32_t kData = 0x10000;
constexpr uint32_t kDataSize = 0x1000;
constexpr uint32_t kUnmapped = 0x30000000;
// The fixture reaches memory through this register and the one after it.
constexpr size_t kBase = 4;

std::vector<uint32_t> fixture_words() {
    std::ifstream input(NWIIU_INSTRUCTIONS_FIXTURE);
    std::vector<uint32_t> words;
    for (std::string line; std::getline(input, line);) {
        const auto comment = line.find("// 0x");
        if (comment != std::string::npos) {
            words.push_back(static_cast<uint32_t>(
                std::stoul(line.substr(comment + 15), nullptr, 16)));
        }
    }
    return words;
}

ExecutionImage make_image(std::span<const uint32_t> words, bool flat) {
    ExecutionImage image;
    std::vector<uint8_t> code;
    for (const uint32_t word : words) {
        for (int shift = 24; shift >= 0; shift -= 8) {
            code.push_back(static_cast<uint8_t>(word >> shift));
        }
    }
    image.memory.map(kCode, static_cast<uint32_t>(code.size()),
                     {true, false, true}, code);
    image.memory.map(kData, kDataSize, {true, true, false});
    if (flat) {
        image.memory.use_flat_space();
    }
    return image;
}

uint64_t random_double(std::mt19937& random) {
    constexpr std::array<uint64_t, 10> special{
                                 0x0000000000000000u, 0x8000000000000000u,
                                 0x7FF0000000000000u, 0xFFF0000000000000u,
                                 0x7FF8000000000000u, 0x3FF0000000000000u,
                                 0x0000000000000001u, 0x36A0000000000000u,
                                 0x380FFFFFE0000000u, 0x47EFFFFFF0000000u};
    switch (random() % 4) {
    case 0:
        return special[random() % special.size()];
    case 1:
        return uint64_t{random()} << 32 | random();
    case 2:
        return std::bit_cast<uint64_t>(
            static_cast<double>(static_cast<int32_t>(random())) / 65536.0);
    default:
        return std::bit_cast<uint64_t>(
            static_cast<double>(static_cast<int32_t>(random() % 600)) - 300.5);
    }
}

CPUContext random_cpu(std::mt19937& random, uint32_t pc) {
    constexpr std::array<uint32_t, 6> special{0,          1,          0x7FFFFFFF,
                                              0x80000000, 0xFFFFFFFF, 32};
    CPUContext cpu;
    for (size_t index = 0; index < 32; ++index) {
        cpu.gpr[index] = random() % 3 == 0 ? special[random() % special.size()]
                                           : static_cast<uint32_t>(random());
        cpu.fpr[index] = {random_double(random), random_double(random)};
    }
    cpu.gpr[kBase] = kData + 0x800 + random() % 64 * 4;
    cpu.gpr[kBase + 1] = random() % 64 * 4;
    for (auto& field : cpu.cr) {
        field = static_cast<uint8_t>(random() % 16);
    }
    cpu.xer = static_cast<uint32_t>(random());
    cpu.lr = static_cast<uint32_t>(random());
    cpu.ctr = random() % 2 == 0 ? 1 : static_cast<uint32_t>(random());
    cpu.fpscr = random() % 4;
    cpu.pc = pc;
    cpu.instruction_count = 100;
    return cpu;
}

using Fault = std::tuple<std::string, uint32_t, uint32_t, uint32_t,
                         nwii::runtime::MemoryAccess>;

template <typename Run> std::optional<Fault> fault_of(Run run) {
    try {
        run();
        return std::nullopt;
    } catch (const GuestFault& fault) {
        return Fault{fault.what(), fault.address, fault.width, fault.pc,
                     fault.access};
    }
}

bool is_nan(uint64_t bits) { return (bits & ~(uint64_t{1} << 63)) > 0x7FF0000000000000; }

void require_same_cpu(const CPUContext& expected, const CPUContext& actual,
                      const std::string& name) {
    test::require(expected.gpr == actual.gpr, name + " registers");
    for (size_t index = 0; index < 32; ++index) {
        for (size_t half = 0; half < 2; ++half) {
            const uint64_t left = expected.fpr[index][half];
            const uint64_t right = actual.fpr[index][half];
            // Compilers may swap factors, which picks another NaN's bits.
            test::require(left == right || (is_nan(left) && is_nan(right)),
                          name + " floating-point registers");
        }
    }
    test::require(expected.cr == actual.cr, name + " condition");
    test::require(expected.xer == actual.xer, name + " carry and overflow");
    test::require(expected.lr == actual.lr, name + " link register");
    test::require(expected.ctr == actual.ctr, name + " count register");
    test::require(expected.pc == actual.pc, name + " program counter");
    test::require(expected.fpscr == actual.fpscr, name + " rounding mode");
    test::require(expected.reservation_valid == actual.reservation_valid &&
                      expected.reservation_address ==
                          actual.reservation_address &&
                      expected.reservation_value == actual.reservation_value,
                  name + " reservation");
    test::require(expected.instruction_count == actual.instruction_count,
                  name + " instruction count");
}

void require_same_data(const ExecutionImage& expected,
                       const ExecutionImage& actual, const std::string& name) {
    std::vector<uint8_t> left(kDataSize);
    std::vector<uint8_t> right(kDataSize);
    expected.memory.read_bytes(kData, left, 0);
    actual.memory.read_bytes(kData, right, 0);
    test::require(left == right, name + " memory");
}

void test_instructions_match_the_interpreter(std::span<const uint32_t> words,
                                             bool flat) {
    constexpr int kRounds = 40;
    std::mt19937 random(1);
    auto interpreted = make_image(words, flat);
    auto recompiled = make_image(words, flat);
    Executor executor(interpreted);
    for (int round = 0; round < kRounds; ++round) {
        std::vector<uint8_t> data(kDataSize);
        for (auto& byte : data) {
            byte = static_cast<uint8_t>(random());
        }
        interpreted.memory.write_bytes(kData, data, 0);
        recompiled.memory.write_bytes(kData, data, 0);
        for (size_t index = 0; index < words.size(); ++index) {
            const uint32_t pc = kCode + static_cast<uint32_t>(index) * 4;
            auto expected = random_cpu(random, pc);
            if (round % 2 == 0) {
                expected.reservation_valid = true;
                expected.reservation_address =
                    expected.gpr[kBase] + expected.gpr[kBase + 1];
                expected.reservation_value =
                    interpreted.memory.read32(expected.reservation_address, 0);
            }
            if (!flat && round % 8 == 7) {
                expected.gpr[kBase] = kUnmapped;
            }
            auto actual = expected;
            actual.native_instruction_endpoint = actual.instruction_count + 1;
            const auto expected_fault =
                fault_of([&] { executor.step(expected); });
            const auto actual_fault = fault_of([&] {
                dispatch_recompiled_blocks_0000(actual, recompiled.memory);
            });
            char name[32];
            std::snprintf(name, sizeof name, "%08X (%08X):", pc, words[index]);
            test::require(expected_fault == actual_fault,
                          std::string(name) + " fault");
            require_same_cpu(expected, actual, name);
        }
        require_same_data(interpreted, recompiled, "after a round:");
    }
}

void test_a_block_waits_for_its_turn(std::span<const uint32_t> words) {
    auto image = make_image(words, false);
    CPUContext cpu;
    cpu.pc = kCode;
    dispatch_recompiled_blocks_0000(cpu, image.memory);
    test::require(cpu.pc == kCode && cpu.instruction_count == 0,
                  "a block without time does not run");
    cpu.native_instruction_endpoint = 2;
    dispatch_recompiled_blocks_0000(cpu, image.memory);
    test::require(cpu.pc == kCode + 8 && cpu.instruction_count == 2,
                  "blocks follow each other until the time is up");
}

void test_the_executor_reports_a_fault(std::span<const uint32_t> words) {
    constexpr uint32_t kLoadWord = 0x83840010;
    auto image = make_image(words, false);
    const auto load = std::find(words.begin(), words.end(), kLoadWord);
    test::require(load != words.end(), "the fixture loads a word");
    CPUContext cpu;
    cpu.pc = kCode + static_cast<uint32_t>(load - words.begin()) * 4;
    cpu.gpr[kBase] = kUnmapped;
    Executor executor(image);
    register_recompiled_blocks_0000(executor);
    const auto stop = executor.run(cpu, 10);
    test::require(stop.category == nwii::runtime::StopCategory::guest_fault &&
                      stop.fault_address == kUnmapped + 0x10 &&
                      stop.fault_width == 4 &&
                      stop.fault_access == nwii::runtime::MemoryAccess::read &&
                      stop.raw_instruction == kLoadWord &&
                      stop.instruction_count == 1,
                  "a fault in recompiled code keeps its context");
    test::require(executor.native_dispatch_count() == 1,
                  "the executor ran recompiled code");
}
} // namespace

int main() {
    const auto words = fixture_words();
    test::require(words.size() > 300, "the fixture lists its instructions");
    test_instructions_match_the_interpreter(words, false);
    test_instructions_match_the_interpreter(words, true);
    test_a_block_waits_for_its_turn(words);
    test_the_executor_reports_a_fault(words);
    return 0;
}
