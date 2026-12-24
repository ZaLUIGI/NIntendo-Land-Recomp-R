#include "runtime/cafe_abi.h"
#include "runtime/machine.h"
#include "test_support.h"

#include <array>
#include <cstdint>
#include <string>

namespace {
using nwii::runtime::ExecutionImage;
using nwii::runtime::ExecutionStop;
using nwii::runtime::Machine;
using nwii::runtime::StopCategory;
namespace abi = nwii::runtime::abi;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kRead = 0xC0001000;
constexpr uint32_t kWrite = 0xC0001004;
constexpr uint32_t kSleep = 0xC0001008;

constexpr uint32_t kSerialInterface = 6;
constexpr uint32_t kOutputBuffer0 = 0;
constexpr uint32_t kInputBufferHigh0 = 1;
constexpr uint32_t kOutputBuffer1 = 3;
constexpr uint32_t kPoll = 12;
constexpr uint32_t kCommunication = 13;
constexpr uint32_t kStatus = 14;
constexpr uint32_t kUnusedRegister = 15;
constexpr uint32_t kNoResponse0 = 1u << 27;
constexpr uint32_t kNoResponse1 = 1u << 19;
constexpr uint32_t kNoResponse2 = 1u << 11;
constexpr uint32_t kNoResponse3 = 1u << 3;
constexpr uint32_t kPollChannel0 = 1u << 7;
constexpr uint32_t kPollChannel2 = 1u << 5;
constexpr uint64_t kTicksPerFrame = abi::kBusClockSpeed / 60;

ExecutionImage make_image() {
    ExecutionImage image;
    image.stack_base = 0x4FF00000;
    image.stack_top = 0x50000000;
    image.memory.map(kReturn, 0x20, {true, false, true},
                     {reinterpret_cast<const uint8_t*>(
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"
                          "\x60\0\0\0\x60\0\0\0\x60\0\0\0\x60\0\0\0"),
                      0x20});
    image.imports.emplace(kRead, nwii::runtime::ImportTarget{
                                     "coreinit", "__OSReadRegister32Ex"});
    image.imports.emplace(kWrite, nwii::runtime::ImportTarget{
                                      "coreinit", "__OSWriteRegister32Ex"});
    image.imports.emplace(
        kSleep, nwii::runtime::ImportTarget{"coreinit", "OSSleepTicks"});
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

uint32_t read_register(Machine& machine, uint32_t id) {
    call(machine, kRead, kSerialInterface, id);
    return machine.main_context().gpr[3];
}

void write_register(Machine& machine, uint32_t id, uint32_t value) {
    call(machine, kWrite, kSerialInterface, id, value);
}

void test_polled_channels_report_no_response_until_cleared() {
    auto image = make_image();
    Machine machine(image);
    test::require(read_register(machine, kStatus) == 0,
                  "no channel reports before polling is enabled");
    write_register(machine, kPoll, kPollChannel0 | kPollChannel2);
    test::require(read_register(machine, kPoll) ==
                      (kPollChannel0 | kPollChannel2),
                  "the poll register keeps what was written");
    test::require(read_register(machine, kStatus) ==
                      (kNoResponse0 | kNoResponse2),
                  "each polled channel reports no response");
    write_register(machine, kStatus, kNoResponse0);
    test::require(read_register(machine, kStatus) == kNoResponse2,
                  "writing a status bit clears only that channel");
    write_register(machine, kStatus, kNoResponse2 | kNoResponse1);
    test::require(read_register(machine, kStatus) == 0,
                  "a cleared status stays clear until the next poll");
}

void test_polling_reports_again_every_frame() {
    auto image = make_image();
    Machine machine(image);
    write_register(machine, kPoll, kPollChannel0);
    write_register(machine, kStatus, kNoResponse0);
    call(machine, kSleep, 0, static_cast<uint32_t>(kTicksPerFrame));
    test::require(read_register(machine, kStatus) == kNoResponse0,
                  "a polled channel reports again after the next poll");
    write_register(machine, kPoll, 0);
    write_register(machine, kStatus, kNoResponse0);
    call(machine, kSleep, 0, static_cast<uint32_t>(kTicksPerFrame));
    test::require(read_register(machine, kStatus) == 0,
                  "a channel that is no longer polled stays quiet");
}

void test_unpolled_channels_never_report() {
    auto image = make_image();
    Machine machine(image);
    write_register(machine, kPoll, kPollChannel0);
    const uint32_t status = read_register(machine, kStatus);
    test::require((status & (kNoResponse1 | kNoResponse3)) == 0,
                  "channels without polling do not report");
}

void test_buffers_and_command_status_registers() {
    auto image = make_image();
    Machine machine(image);
    write_register(machine, kOutputBuffer0, 0xFF123456);
    write_register(machine, kOutputBuffer1, 0x00ABCDEF);
    test::require(read_register(machine, kOutputBuffer0) == 0x00123456 &&
                      read_register(machine, kOutputBuffer1) == 0x00ABCDEF,
                  "output buffers keep their 24 bits per channel");
    test::require(read_register(machine, kInputBufferHigh0) == 0,
                  "input buffers read empty with no device attached");
    write_register(machine, kCommunication, 0x40000000);
    test::require(read_register(machine, kCommunication) == 0x40000000,
                  "the communication register keeps its control bits");
}

void test_unknown_interfaces_and_registers_fault_with_their_names() {
    auto image = make_image();
    Machine machine(image);
    const auto unknown_interface = call(machine, kRead, 3, 0);
    test::require(
        unknown_interface.category == StopCategory::guest_fault &&
            std::string{unknown_interface.reason}.find("interface 3") !=
                std::string::npos,
        "an unknown register interface faults and names it");
    auto second_image = make_image();
    Machine second(second_image);
    const auto unknown_register =
        call(second, kRead, kSerialInterface, kUnusedRegister);
    test::require(
        unknown_register.category == StopCategory::guest_fault &&
            std::string{unknown_register.reason}.find("register 15") !=
                std::string::npos,
        "an unknown serial register faults and names it");
    auto third_image = make_image();
    Machine third(third_image);
    test::require(call(third, kWrite, kSerialInterface, kCommunication, 1)
                          .category == StopCategory::guest_fault,
                  "starting a transfer faults because no device exists");
}
} // namespace

int main() {
    test_polled_channels_report_no_response_until_cleared();
    test_polling_reports_again_every_frame();
    test_unpolled_channels_never_report();
    test_buffers_and_command_status_registers();
    test_unknown_interfaces_and_registers_fault_with_their_names();
}
