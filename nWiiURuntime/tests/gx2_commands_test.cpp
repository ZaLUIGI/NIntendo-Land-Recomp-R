#include "runtime/gx2_commands.h"

#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <array>
#include <bit>
#include <initializer_list>
#include <map>
#include <string>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kStack = kData + 0x800;
constexpr uint32_t kList = kData + 0x1000;
constexpr uint32_t kImports = 0xC0001000;

class Guest {
public:
    explicit Guest(std::initializer_list<const char*> symbols)
        : image_(make_image(symbols)), runtime(image_), executor_(image_) {
        runtime.register_imports(executor_);
    }

    uint32_t call(const char* symbol,
                  std::initializer_list<uint32_t> args = {}) {
        CPUContext cpu;
        cpu.lr = kReturn;
        cpu.gpr[1] = kStack;
        for (const auto& [address, target] : image_.imports) {
            if (target.symbol == symbol) {
                cpu.pc = address;
            }
        }
        uint32_t index = 0;
        for (const uint32_t value : args) {
            if (index < 8) {
                cpu.gpr[3 + index] = value;
            } else {
                memory().write32(kStack + 8 + (index - 8) * 4, value, 0);
            }
            ++index;
        }
        const auto stop = executor_.run(cpu, 1);
        test::require(stop.category == StopCategory::instruction_budget,
                      symbol);
        return cpu.gpr[3];
    }

    void words(std::initializer_list<uint32_t> values) {
        uint32_t address = kData;
        for (const uint32_t value : values) {
            memory().write32(address, value, 0);
            address += 4;
        }
    }

    GuestMemory& memory() { return image_.memory; }
    const Gx2State& state() { return runtime.gx2().state(); }

private:
    static ExecutionImage
    make_image(std::initializer_list<const char*> symbols) {
        ExecutionImage image;
        const uint8_t branch[4] = {0x48, 0, 0, 0};
        image.memory.map(kReturn, 4, {true, false, true}, branch);
        image.memory.map(kData, 0x4000, {true, true, false});
        uint32_t address = kImports;
        for (const char* symbol : symbols) {
            image.imports.emplace(address, ImportTarget{"gx2", symbol});
            address += 4;
        }
        return image;
    }

    ExecutionImage image_;

public:
    CafeRuntime runtime;

private:
    Executor executor_;
};

void test_register_structs_match_the_plain_calls() {
    Guest guest{"GX2SetAlphaTestReg",           "GX2SetBlendConstantColorReg",
                "GX2SetBlendControlReg",        "GX2SetColorControlReg",
                "GX2SetDepthStencilControlReg", "GX2SetPolygonControlReg"};
    const auto& state = guest.state();
    guest.words({8 | 4, std::bit_cast<uint32_t>(0.5f)});
    guest.call("GX2SetAlphaTestReg", {kData});
    test::require(state.alpha_test.args ==
                      std::array<uint32_t, 3>{1, 4,
                                              std::bit_cast<uint32_t>(0.5f)},
                  "alpha test register");
    guest.words({1, 2, 3, 4});
    guest.call("GX2SetBlendConstantColorReg", {kData});
    test::require(state.blend_constant.args ==
                      std::array<uint32_t, 4>{1, 2, 3, 4},
                  "blend constant registers");
    guest.words({2, 4u | 1u << 5 | 5u << 8 | 6u << 16 | 2u << 21 | 7u << 24 |
                        1u << 29});
    guest.call("GX2SetBlendControlReg", {kData});
    test::require(state.blend_controls[2].args ==
                      std::array<uint32_t, 8>{2, 4, 5, 1, 1, 6, 7, 2},
                  "blend control register");
    guest.words({0xCCu << 16 | 3u << 8 | 1u << 4 | 1u << 1});
    guest.call("GX2SetColorControlReg", {kData});
    test::require(state.color_control.args ==
                      std::array<uint32_t, 4>{0xCC, 3, 1, 0},
                  "color control register");
    guest.words({1u | 1u << 1 | 0u << 2 | 3u << 4 | 1u << 7 | 1u << 8 |
                 2u << 11 | 3u << 14 | 4u << 17 | 5u << 20 | 6u << 23 |
                 7u << 26 | 1u << 29});
    guest.call("GX2SetDepthStencilControlReg", {kData});
    test::require(state.depth_stencil.args ==
                      std::array<uint32_t, 13>{1, 0, 3, 1, 1, 1, 3, 4, 2, 5,
                                               7, 1, 6},
                  "depth control register");
    guest.words({1u << 1 | 1u << 2 | 1u << 3 | 2u << 5 | 1u << 8 | 1u << 12});
    guest.call("GX2SetPolygonControlReg", {kData});
    test::require(state.polygon_control.args ==
                      std::array<uint32_t, 9>{1, 0, 1, 1, 2, 1, 0, 1, 0},
                  "polygon control register");
}

void test_recording_keeps_arguments_and_runs_cpu_calls() {
    Guest guest{"GX2BeginDisplayListEx",     "GX2EndDisplayList",
                "GX2CallDisplayList",        "GX2SetColorControlReg",
                "GX2SetDepthStencilControl", "GX2InitSampler"};
    guest.call("GX2BeginDisplayListEx", {kList, 0x200, 1});
    guest.words({0xCCu << 16});
    guest.call("GX2SetColorControlReg", {kData});
    guest.words({0});
    guest.call("GX2SetDepthStencilControl",
               {1, 0, 3, 1, 1, 1, 3, 4, 2, 5, 7, 1, 6});
    for (uint32_t offset = 0; offset < 0x20; offset += 4) {
        guest.memory().write32(kStack + 8 + offset, 0, 0);
    }
    const uint32_t before = guest.state().display_lists[0].size;
    guest.call("GX2InitSampler", {kData + 0x100, 0, 1});
    test::require(guest.state().display_lists[0].size == before &&
                      guest.memory().read32(kData + 0x100, 0) != 0,
                  "filling a structure happens at once");
    const uint32_t size = guest.call("GX2EndDisplayList", {kList});
    guest.call("GX2CallDisplayList", {kList, size});
    test::require(guest.state().color_control.args[0] == 0xCC,
                  "a pointed-to structure is captured when recorded");
    test::require(guest.state().depth_stencil.args ==
                      std::array<uint32_t, 13>{1, 0, 3, 1, 1, 1, 3, 4, 2, 5,
                                               7, 1, 6},
                  "stack arguments survive the replay");
}

void test_empty_attribute_buffer_unbinds() {
    Guest guest{"GX2SetAttribBuffer"};
    guest.call("GX2SetAttribBuffer", {3, 0x40, 0x10, kData});
    test::require(guest.state().attribute_buffers[3].valid,
                  "an attribute buffer is bound");
    guest.call("GX2SetAttribBuffer", {3, 0, 0, 0});
    test::require(!guest.state().attribute_buffers[3].valid,
                  "an empty attribute buffer leaves the slot unbound");
}
} // namespace

int main() {
    test_empty_attribute_buffer_unbinds();
    test_register_structs_match_the_plain_calls();
    test_recording_keeps_arguments_and_runs_cpu_calls();
}
