#include "runtime/cafe_act.h"
#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <cstdint>

namespace {
using nwii::runtime::CPUContext;
using nwii::runtime::CafeRuntime;
using nwii::runtime::ExecutionImage;
using nwii::runtime::Executor;
using nwii::runtime::StopCategory;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kInitialize = 0xC00046E8;
constexpr uint32_t kGetSlotNo = 0xC0004660;
constexpr uint32_t kGetParentalSlot = 0xC0004618;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kFinalize = 0xC0004700;
constexpr uint32_t kGetMii = 0xC0004900;
constexpr uint32_t kTransferableId = 0xC0004704;

ExecutionImage make_image() {
    ExecutionImage image;
    const uint8_t blr[4] = {0x4E, 0x80, 0x00, 0x20};
    image.memory.map(kReturn, 4, {true, false, true}, blr);
    image.imports.emplace(
        kInitialize,
        nwii::runtime::ImportTarget{"nn_act", "Initialize__Q2_2nn3actFv"});
    image.imports.emplace(
        kGetSlotNo,
        nwii::runtime::ImportTarget{"nn_act", "GetSlotNo__Q2_2nn3actFv"});
    image.imports.emplace(
        kGetParentalSlot,
        nwii::runtime::ImportTarget{
            "nn_act", "GetParentalControlSlotNoEx__Q2_2nn3actFPUcUc"});
    image.imports.emplace(
        kFinalize,
        nwii::runtime::ImportTarget{"nn_act", "Finalize__Q2_2nn3actFv"});
    image.imports.emplace(
        kGetMii, nwii::runtime::ImportTarget{
                     "nn_act", "GetMii__Q2_2nn3actFP12FFLStoreData"});
    image.imports.emplace(
        kTransferableId,
        nwii::runtime::ImportTarget{
            "nn_act", "GetTransferableIdEx__Q2_2nn3actFPULUiUc"});
    return image;
}

// Runs a single reached import and asserts a normal LR return.
void invoke(Executor& executor, CPUContext& cpu, uint32_t import,
            const char* what) {
    cpu.pc = import;
    cpu.lr = kReturn;
    const auto stop = executor.run(cpu, cpu.instruction_count + 1);
    test::require(stop.category == StopCategory::instruction_budget &&
                      cpu.pc == kReturn,
                  what);
}

void test_initialize_returns_success_and_counts_references() {
    auto image = make_image();
    CafeRuntime cafe(image);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;

    test::require(cafe.act().state().init_ref_count == 0,
                  "nn::act starts uninitialized");

    invoke(executor, cpu, kInitialize, "nn::act::Initialize returns through LR");
    test::require(cpu.gpr[3] == nwii::runtime::kNnResultSuccess,
                  "nn::act::Initialize returns nn::ResultSuccess (0)");
    test::require(cafe.act().state().init_ref_count == 1,
                  "nn::act::Initialize takes the first reference");

    invoke(executor, cpu, kInitialize, "nn::act::Initialize returns through LR");
    test::require(cpu.gpr[3] == nwii::runtime::kNnResultSuccess,
                  "nn::act::Initialize stays successful when nested");
    test::require(cafe.act().state().init_ref_count == 2,
                  "nn::act::Initialize counts a nested reference");
}

void test_get_slot_no_returns_default_local_slot() {
    auto image = make_image();
    CafeRuntime cafe(image);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;

    invoke(executor, cpu, kGetSlotNo, "nn::act::GetSlotNo returns through LR");
    test::require(cpu.gpr[3] == nwii::runtime::kActDefaultSlot,
                  "nn::act::GetSlotNo returns the default local account slot 1");
}
void test_get_parental_control_slot_writes_default_account_value() {
    auto image = make_image();
    image.memory.map(kData, 1, {true, true, false});
    CafeRuntime cafe(image);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    cpu.gpr[3] = kData;
    cpu.gpr[4] = nwii::runtime::kActDefaultSlot;

    invoke(executor, cpu, kGetParentalSlot,
           "nn::act::GetParentalControlSlotNoEx returns through LR");
    test::require(
        cpu.gpr[3] == nwii::runtime::kNnResultSuccess &&
            image.memory.read8(kData, 0) ==
                nwii::runtime::kActDefaultParentalControlSlot,
        "parental-control query returns the default account slot value");
}

void test_finalize_and_transferable_id() {
    auto image = make_image();
    image.memory.map(kData, 0x100, {true, true, false});
    CafeRuntime cafe(image);
    Executor executor(image);
    cafe.register_imports(executor);
    CPUContext cpu;
    invoke(executor, cpu, kFinalize, "Finalize returns");
    test::require(cpu.gpr[3] == nwii::runtime::kActResultNotInitialised,
                  "Finalize needs a matching Initialize");
    cpu.gpr[3] = kData;
    cpu.gpr[4] = 0x1234;
    cpu.gpr[5] = nwii::runtime::kActDefaultSlot;
    invoke(executor, cpu, kTransferableId, "GetTransferableIdEx returns");
    test::require(image.memory.read32(kData, 0) == 0x1234 &&
                      image.memory.read32(kData + 4, 0) ==
                          nwii::runtime::kActDefaultPersistentId,
                  "the transferable id is written big-endian");

    cpu.gpr[3] = kData;
    cpu.gpr[4] = 0x1234;
    cpu.gpr[5] = nwii::runtime::kActSystemSlot;
    invoke(executor, cpu, kTransferableId, "the console has an id");
    test::require(cpu.gpr[3] == nwii::runtime::kNnResultSuccess &&
                      image.memory.read32(kData + 4, 0) ==
                          nwii::runtime::kActSystemTransferableId,
                  "the console's id differs from the account's");
}

void test_account_mii_comes_from_its_source() {
    auto image = make_image();
    image.memory.map(kData, 0x100, {true, true, false});
    CafeRuntime cafe(image);
    Executor executor(image);
    cafe.act().set_mii_source(nullptr);
    cafe.register_imports(executor);
    CPUContext cpu;
    cpu.gpr[3] = kData;
    invoke(executor, cpu, kGetMii, "GetMii returns");
    test::require(cpu.gpr[3] == nwii::runtime::kActResultAccountNotFound,
                  "an account without a Mii says so");

    cafe.act().set_mii_source([](std::span<uint8_t, 96> mii) {
        mii.front() = 0x12;
        mii.back() = 0x34;
        return true;
    });
    cpu.gpr[3] = kData;
    invoke(executor, cpu, kGetMii, "GetMii returns");
    test::require(cpu.gpr[3] == nwii::runtime::kNnResultSuccess &&
                      image.memory.read8(kData, 0) == 0x12 &&
                      image.memory.read8(kData + 95, 0) == 0x34,
                  "the Mii is copied to the guest");
}
} // namespace

int main() {
    test_account_mii_comes_from_its_source();
    test_finalize_and_transferable_id();
    test_initialize_returns_success_and_counts_references();
    test_get_slot_no_returns_default_local_slot();
    test_get_parental_control_slot_writes_default_account_value();
    return 0;
}
