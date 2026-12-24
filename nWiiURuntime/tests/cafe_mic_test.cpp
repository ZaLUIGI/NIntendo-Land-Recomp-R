#include "cafe_call.h"
#include "runtime/cafe_abi.h"
#include "runtime/cafe_mic.h"

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
using nwii::runtime::CafeMic;
constexpr uint32_t kRing = kData;
constexpr uint32_t kError = kData + 0x40;
constexpr uint32_t kStatus = kData + 0x80;
constexpr uint32_t kSamples = kData + 0x1000;
constexpr uint32_t kCapacity = 1000;
constexpr uint64_t kTimerSpeed = nwii::runtime::abi::kBusClockSpeed / 4;

void test_open_microphone_fills_the_ring_with_silence() {
    Guest guest({{"mic", "MICInit"},
                 {"mic", "MICOpen"},
                 {"mic", "MICGetStatus"},
                 {"mic", "MICSetDataConsumed"},
                 {"mic", "MICClose"}});
    guest.write(kRing, kCapacity);
    guest.write(kRing + 4, kSamples);
    guest.write(kSamples, 0x12345678);
    test::require(guest.call("MICInit", {0, 0, kRing, kError}) == 0 &&
                      guest.read(kError) == 0,
                  "the GamePad has a microphone");
    guest.call("MICOpen", {0});
    guest.machine().coreinit().advance_ticks(kTimerSpeed / 100);
    guest.call("MICGetStatus", {0, kStatus});
    test::require(guest.read(kStatus) == 7 && guest.read(kStatus + 4) == 320,
                  "10 ms give 320 samples");
    test::require(guest.read(kSamples) == 0, "the samples are silent");
    guest.call("MICSetDataConsumed", {0, 300});
    guest.call("MICGetStatus", {0, kStatus});
    test::require(guest.read(kStatus + 4) == 20 &&
                      guest.read(kStatus + 8) == 300,
                  "consumed samples leave the ring");
    guest.machine().coreinit().advance_ticks(kTimerSpeed);
    guest.call("MICGetStatus", {0, kStatus});
    test::require(guest.read(kStatus + 4) == kCapacity - 1,
                  "an overrun keeps the ring full");
    guest.call("MICClose", {0});
    test::require(static_cast<int32_t>(guest.call("MICClose", {0})) ==
                      CafeMic::kNotOpen,
                  "a closed microphone cannot close again");
}
} // namespace

int main() { test_open_microphone_fills_the_ring_with_silence(); }
