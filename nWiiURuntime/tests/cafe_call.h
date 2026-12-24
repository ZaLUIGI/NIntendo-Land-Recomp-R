#pragma once

#include "runtime/machine.h"
#include "test_support.h"

#include <cstdint>
#include <initializer_list>
#include <memory>
#include <string>
#include <utility>
#include <vector>

// Calls imports by name from the main thread of a machine with a little data
// memory and nothing but no-ops to run.
namespace cafe_test {
constexpr uint32_t kCode = 0x02000000;
constexpr uint32_t kCodeSize = 0x100;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kDataSize = 0x40000;
constexpr uint32_t kStack = kData + kDataSize - 0x100;
constexpr uint32_t kImports = 0xC0001000;

class Guest {
public:
    Guest(std::initializer_list<std::pair<const char*, const char*>> imports) {
        image.stack_base = 0x4FF00000;
        image.stack_top = 0x50000000;
        std::vector<uint8_t> nops(kCodeSize);
        for (uint32_t offset = 0; offset < kCodeSize; offset += 4) {
            nops[offset] = 0x60;
        }
        image.memory.map(kCode, kCodeSize, {true, false, true}, nops);
        image.memory.map(kData, kDataSize, {true, true, false});
        uint32_t address = kImports;
        for (const auto& [module, symbol] : imports) {
            image.imports.emplace(
                address, nwii::runtime::ImportTarget{module, symbol});
            address += 4;
        }
        image.imports.emplace(
            address,
            nwii::runtime::ImportTarget{"coreinit", "OSExitThread"});
        machine_ = std::make_unique<nwii::runtime::Machine>(image);
    }

    nwii::runtime::Machine& machine() { return *machine_; }

    nwii::runtime::ExecutionStop run(const std::string& symbol,
                                     std::initializer_list<uint32_t> args) {
        auto& cpu = machine_->main_context();
        cpu.running = true;
        cpu.pc = address_of(symbol);
        cpu.lr = kCode;
        cpu.gpr[1] = kStack;
        uint32_t index = 3;
        for (const uint32_t value : args) {
            cpu.gpr[index++] = value;
        }
        return machine_->run(1, 1);
    }

    uint32_t call(const std::string& symbol,
                  std::initializer_list<uint32_t> args = {}) {
        const auto stop = run(symbol, args);
        test::require(
            stop.category ==
                nwii::runtime::StopCategory::instruction_budget,
            symbol + " returns to the guest");
        return machine_->main_context().gpr[3];
    }

    uint32_t read(uint32_t address) { return image.memory.read32(address, 0); }
    void write(uint32_t address, uint32_t value) {
        image.memory.write32(address, value, 0);
    }
    void write_string(uint32_t address, const std::string& text) {
        for (size_t index = 0; index <= text.size(); ++index) {
            image.memory.write8(address + static_cast<uint32_t>(index),
                                static_cast<uint8_t>(text.c_str()[index]), 0);
        }
    }
    std::string read_string(uint32_t address) {
        std::string text;
        while (const uint8_t byte = image.memory.read8(address++, 0)) {
            text.push_back(static_cast<char>(byte));
        }
        return text;
    }

    nwii::runtime::ExecutionImage image;

private:
    uint32_t address_of(const std::string& symbol) const {
        for (const auto& [address, target] : image.imports) {
            if (target.symbol == symbol) {
                return address;
            }
        }
        test::require(false, "unknown import " + symbol);
        return 0;
    }

    std::unique_ptr<nwii::runtime::Machine> machine_;
};
} // namespace cafe_test
