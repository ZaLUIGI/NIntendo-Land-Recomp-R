#include "runtime/machine.h"
#include "test_support.h"

#include <cstdint>
#include <string>

namespace {
using nwii::runtime::ExecutionImage;
using nwii::runtime::ExecutionStop;
using nwii::runtime::Machine;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kRead16 = 0xC0001000;
constexpr uint32_t kWrite16 = 0xC0001004;
constexpr uint32_t kRead32 = 0xC0001008;
constexpr uint32_t kWrite32 = 0xC000100C;
constexpr uint32_t kEnforceInorderIo = 0xC0001010;

constexpr uint32_t kDirectInterface = 0;
constexpr uint32_t kWindowInterface = 3;
constexpr uint32_t kDataRegister = 0;
constexpr uint32_t kUnusedRegister = 1;
constexpr uint32_t kIndexRegister = 2;
constexpr uint32_t kControlRegister = 3;
constexpr uint32_t kWindowOpen = 1;
constexpr uint32_t kLastOffset = 0x7E;

ExecutionImage make_image() {
    ExecutionImage image;
    image.stack_base = 0x4FF00000;
    image.stack_top = 0x50000000;
    image.memory.map(kReturn, 0x20, {true, false, true},
                     {reinterpret_cast<const uint8_t*>(
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"),
                      0x20});
    const auto import = [&image](uint32_t address, const char* name) {
        image.imports.emplace(address,
                              nwii::runtime::ImportTarget{"coreinit", name});
    };
    import(kRead16, "OSReadRegister16");
    import(kWrite16, "OSWriteRegister16");
    import(kRead32, "__OSReadRegister32Ex");
    import(kWrite32, "__OSWriteRegister32Ex");
    import(kEnforceInorderIo, "OSEnforceInorderIO");
    return image;
}

ExecutionStop call(Machine& machine, uint32_t address, uint32_t r3 = 0,
                   uint32_t r4 = 0, uint32_t r5 = 0) {
    auto& cpu = machine.main_context();
    cpu.running = true;
    cpu.pc = address;
    cpu.lr = kReturn;
    cpu.gpr[3] = r3;
    cpu.gpr[4] = r4;
    cpu.gpr[5] = r5;
    return machine.run(1, 1);
}

uint32_t read_direct(Machine& machine, uint32_t offset) {
    call(machine, kRead16, kDirectInterface, offset);
    return machine.main_context().gpr[3];
}

void write_direct(Machine& machine, uint32_t offset, uint32_t value) {
    call(machine, kWrite16, value, kDirectInterface, offset);
}

uint32_t read_window(Machine& machine, uint32_t id) {
    call(machine, kRead32, kWindowInterface, id);
    return machine.main_context().gpr[3];
}

void write_window(Machine& machine, uint32_t id, uint32_t value) {
    call(machine, kWrite32, kWindowInterface, id, value);
}

bool faulted_naming(const ExecutionStop& stop, const char* text) {
    return stop.category == StopCategory::guest_fault &&
           std::string{stop.reason}.find(text) != std::string::npos;
}

void test_direct_registers_start_zero_and_keep_what_was_written() {
    auto image = make_image();
    Machine machine(image);
    test::require(read_direct(machine, 0) == 0 &&
                      read_direct(machine, kLastOffset) == 0,
                  "every video register starts at zero");
    write_direct(machine, 0x10, 0x12345);
    write_direct(machine, kLastOffset, 0xBEEF);
    test::require(read_direct(machine, 0x10) == 0x2345 &&
                      read_direct(machine, kLastOffset) == 0xBEEF,
                  "a register keeps its low 16 bits");
    test::require(read_direct(machine, 0x12) == 0,
                  "a write leaves the neighbouring register alone");
}

void test_window_and_direct_access_see_the_same_register() {
    auto image = make_image();
    Machine machine(image);
    write_window(machine, kControlRegister, kWindowOpen);
    write_window(machine, kIndexRegister, 5);
    write_window(machine, kDataRegister, 0xABCD1234);
    test::require(read_direct(machine, 10) == 0x1234,
                  "a window write is visible to direct reads");
    write_direct(machine, 12, 0x4321);
    write_window(machine, kIndexRegister, 6);
    test::require(read_window(machine, kDataRegister) == 0x4321,
                  "a direct write is visible through the window");
    test::require(read_window(machine, kIndexRegister) == 6 &&
                      read_window(machine, kControlRegister) == kWindowOpen,
                  "the index and control registers read back");
}

void test_closed_window_faults_on_data_access() {
    auto image = make_image();
    Machine machine(image);
    write_window(machine, kControlRegister, 2);
    test::require(faulted_naming(call(machine, kRead32, kWindowInterface,
                                      kDataRegister),
                                 "window closed"),
                  "reading the data register with the window closed faults");
    auto second_image = make_image();
    Machine second(second_image);
    test::require(faulted_naming(call(second, kWrite32, kWindowInterface,
                                      kDataRegister, 1),
                                 "window closed"),
                  "writing the data register with the window closed faults");
}

void test_bad_offset_index_register_and_interface_fault() {
    auto image = make_image();
    Machine machine(image);
    test::require(faulted_naming(call(machine, kRead16, kDirectInterface, 3),
                                 "register offset 3"),
                  "an odd offset faults");
    auto second_image = make_image();
    Machine second(second_image);
    test::require(faulted_naming(call(second, kWrite16, 1, kDirectInterface,
                                      0x80),
                                 "register offset 128"),
                  "an offset past the file faults");
    auto third_image = make_image();
    Machine third(third_image);
    test::require(faulted_naming(call(third, kRead16, 1, 0), "interface 1"),
                  "an unknown direct interface faults");
    auto fourth_image = make_image();
    Machine fourth(fourth_image);
    write_window(fourth, kControlRegister, kWindowOpen);
    write_window(fourth, kIndexRegister, 64);
    test::require(faulted_naming(call(fourth, kRead32, kWindowInterface,
                                      kDataRegister),
                                 "register index 64"),
                  "an index outside the file faults");
    auto fifth_image = make_image();
    Machine fifth(fifth_image);
    test::require(faulted_naming(call(fifth, kRead32, kWindowInterface,
                                      kUnusedRegister),
                                 "window register 1"),
                  "the unused window register faults");
    auto sixth_image = make_image();
    Machine sixth(sixth_image);
    test::require(faulted_naming(call(sixth, kRead32, 9, 0), "interface 9"),
                  "an unknown extended interface faults");
}

void test_inorder_io_barrier_returns() {
    auto image = make_image();
    Machine machine(image);
    test::require(call(machine, kEnforceInorderIo).category !=
                      StopCategory::guest_fault,
                  "the I/O ordering call returns without fault");
}
} // namespace

int main() {
    test_direct_registers_start_zero_and_keep_what_was_written();
    test_window_and_direct_access_see_the_same_register();
    test_closed_window_faults_on_data_access();
    test_bad_offset_index_register_and_interface_fault();
    test_inorder_io_barrier_returns();
}
