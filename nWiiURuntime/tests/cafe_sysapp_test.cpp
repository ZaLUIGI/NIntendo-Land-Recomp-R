#include "cafe_call.h"

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
void test_system_title_ids() {
    Guest guest({{"sysapp", "_SYSGetSystemApplicationTitleId"}});
    test::require(guest.call("_SYSGetSystemApplicationTitleId", {4}) ==
                          0x00050010 &&
                      guest.machine().main_context().gpr[4] == 0x1004A100,
                  "Mii Maker's title id comes back in r3 and r4");
    test::require(guest.call("_SYSGetSystemApplicationTitleId", {100}) == 0,
                  "an unknown application has no title");
}
} // namespace

int main() { test_system_title_ids(); }
