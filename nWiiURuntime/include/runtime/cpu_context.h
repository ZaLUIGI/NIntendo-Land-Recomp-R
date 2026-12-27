#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>

namespace nwii::runtime {
class Executor;

// An optional word with a layout that the Rust side shares.
struct MaybeWord {
    uint32_t word{};
    bool present{};

    void reset() { present = false; }
    MaybeWord& operator=(uint32_t value) {
        word = value;
        present = true;
        return *this;
    }
    operator std::optional<uint32_t>() const {
        return present ? std::optional<uint32_t>{word} : std::nullopt;
    }
};

struct CPUContext {
    std::array<uint32_t, 32> gpr{};
    std::array<std::array<uint64_t, 2>, 32> fpr{};
    std::array<uint8_t, 8> cr{}; // low nibble of each field
    uint32_t xer{};
    uint32_t lr{};
    uint32_t ctr{};
    uint32_t pc{};
    uint32_t fpscr{};
    uint32_t reservation_address{0xFFFFFFFF};
    // Value read by lwarx. stwcx. must fail if another thread wrote the
    // location meanwhile, which an address-only reservation cannot detect.
    uint32_t reservation_value{};
    bool reservation_valid{};
    uint64_t instruction_count{};
    uint64_t native_instruction_endpoint{};
    const Executor* native_executor{};
    MaybeWord current_instruction;
    std::array<uint32_t, 32> pc_history{};
    size_t history_size{};
    size_t history_cursor{};
    bool running{true};
};

// nl-ppc and nl-machine declare the same layout.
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
static_assert(offsetof(CPUContext, current_instruction) == 704);
static_assert(offsetof(CPUContext, pc_history) == 712);
static_assert(offsetof(CPUContext, history_size) == 840);
static_assert(offsetof(CPUContext, running) == 856);
}
