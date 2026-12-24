#include "cafe_call.h"

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
using nwii::runtime::GuestFault;
constexpr uint32_t kBuffer = kData;

void test_process_calls() {
    Guest guest({{"coreinit", "ENVGetEnvironmentVariable"},
                 {"coreinit", "OSSetScreenCapturePermission"},
                 {"coreinit", "OSPanic"},
                 {"coreinit", "_Exit"}});
    guest.write(kBuffer, 0x41414141);
    guest.call("ENVGetEnvironmentVariable", {kBuffer + 0x10, kBuffer, 4});
    test::require(guest.read(kBuffer) == 0x00414141,
                  "an unset variable is empty");
    test::require(guest.call("OSSetScreenCapturePermission", {0}) == 1 &&
                      guest.call("OSSetScreenCapturePermission", {1}) == 0,
                  "the previous permission is returned");
    bool panicked = false;
    try {
        panicked = guest.run("OSPanic", {kBuffer, 1, kBuffer}).category !=
                   nwii::runtime::StopCategory::instruction_budget;
    } catch (const GuestFault&) {
        panicked = true;
    }
    test::require(panicked, "OSPanic does not return");
}

void test_exit_ends_the_program() {
    Guest guest({{"coreinit", "_Exit"}});
    test::require(guest.run("_Exit", {0}).category ==
                      nwii::runtime::StopCategory::guest_exit,
                  "_Exit ends the program");
}
} // namespace

int main() {
    test_process_calls();
    test_exit_ends_the_program();
}
