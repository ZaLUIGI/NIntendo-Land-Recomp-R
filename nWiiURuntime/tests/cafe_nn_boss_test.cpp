#include "cafe_call.h"

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
constexpr uint32_t kCount = kData;

void test_offline_tasks_never_run() {
    Guest guest({{"nn_boss", "Run__Q3_2nn4boss4TaskFb"},
                 {"nn_boss", "GetContentLength__Q3_2nn4boss4TaskCFPUi"}});
    test::require(guest.call("Run__Q3_2nn4boss4TaskFb", {kData, 1}) >> 31,
                  "running a task fails");
    guest.write(kCount, 9);
    test::require(
        guest.call("GetContentLength__Q3_2nn4boss4TaskCFPUi",
                   {kData, kCount}) == 0 &&
            guest.machine().main_context().gpr[4] == 0 &&
            guest.read(kCount) == 0,
        "no run, no content");
}

void test_task_result_holds_the_result() {
    constexpr const char* kConstructor =
        "__ct__Q3_2nn4boss10TaskResultFQ2_2nn6Result";
    Guest guest({{"nn_boss", kConstructor}});
    guest.write(kData, 0xA0000001);
    guest.call(kConstructor, {kData + 4, kData});
    test::require(guest.read(kData + 4) == 0xA0000001,
                  "a task result keeps the value it was made from");
}
} // namespace

int main() {
    test_offline_tasks_never_run();
    test_task_result_holds_the_result();
}
