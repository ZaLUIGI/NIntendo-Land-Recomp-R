#include "cafe_call.h"
#include "runtime/cafe_abi.h"
#include "runtime/cafe_camera.h"

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
using nwii::runtime::CafeCamera;
constexpr uint32_t kInfo = kData;
constexpr uint32_t kError = kData + 0x40;
constexpr uint32_t kTarget = kData + 0x80;
constexpr uint32_t kWork = kData + 0x100;
constexpr uint32_t kSurface = kData + 0x1000;
constexpr uint32_t kHandler = kCode + 0x80;
constexpr uint32_t kSurfaceSize = 0x300;

void test_frame_is_black_and_arrives_later() {
    Guest guest({{"camera", "CAMInit"},
                 {"camera", "CAMOpen"},
                 {"camera", "CAMSubmitTargetSurface"}});
    guest.write(kInfo + 0x0C, CafeCamera::kWorkMemorySize);
    guest.write(kInfo + 0x10, kWork);
    guest.write(kInfo + 0x14, kHandler);
    const uint32_t handle = guest.call("CAMInit", {0, kInfo, kError});
    test::require(handle == CafeCamera::kHandle && guest.read(kError) == 0,
                  "CAMInit opens a handle");
    guest.call("CAMOpen", {handle});
    guest.write(kTarget, kSurfaceSize);
    guest.write(kTarget + 4, kSurface);
    guest.write(kSurface, 0xFFFFFFFF);
    test::require(guest.call("CAMSubmitTargetSurface", {handle, kTarget}) == 0,
                  "a surface is accepted");
    test::require(guest.read(kSurface) == 0x10101010 &&
                      guest.read(kSurface + kSurfaceSize - 4) == 0x80808080,
                  "the surface is black NV12");
    test::require(guest.machine().main_context().pc < kHandler,
                  "no frame before its time");

    guest.machine().coreinit().advance_ticks(
        nwii::runtime::abi::kBusClockSpeed / 4);
    auto& cpu = guest.machine().main_context();
    cpu.pc = kCode;
    guest.machine().run(2, 1);
    test::require(cpu.pc > kHandler && cpu.pc < kHandler + 0x10,
                  "the event handler runs");
    const uint32_t event = cpu.gpr[3];
    test::require(guest.read(event) == 0 &&
                      guest.read(event + 4) == kSurface &&
                      guest.read(event + 8) == kSurfaceSize,
                  "the event names the decoded surface");
}
} // namespace

int main() { test_frame_is_black_and_arrives_later(); }
