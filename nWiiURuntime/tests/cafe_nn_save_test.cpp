#include "runtime/cafe_abi.h"
#include "runtime/cafe_filesystem.h"
#include "runtime/cafe_runtime.h"
#include "runtime/executor.h"
#include "test_support.h"

#include <cstdint>
#include <initializer_list>
#include <string>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kReturn = 0x02000000;
constexpr uint32_t kData = 0x10000000;
constexpr uint32_t kImports = 0xC0001000;
constexpr uint32_t kStack = kData + 0x800;
constexpr uint32_t kClient = kData + 0x1000;
constexpr uint32_t kBlock = kData + 0x3000;
constexpr uint32_t kName = kData + 0x4000;
constexpr uint32_t kMode = kData + 0x4100;
constexpr uint32_t kHandle = kData + 0x4200;
constexpr uint32_t kBuffer = kData + 0x5000;

struct Guest {
    ExecutionImage image;
    std::filesystem::path root;

    uint32_t call(Executor& executor, const char* symbol,
                  std::initializer_list<uint32_t> args = {}) {
        CPUContext cpu;
        cpu.lr = kReturn;
        cpu.gpr[1] = kStack;
        for (const auto& [address, target] : image.imports) {
            if (target.symbol == symbol) {
                cpu.pc = address;
            }
        }
        uint32_t index = 3;
        for (const uint32_t value : args) {
            cpu.gpr[index++] = value;
        }
        const auto stop = executor.run(cpu, 1);
        test::require(stop.category == StopCategory::instruction_budget,
                      symbol);
        return cpu.gpr[3];
    }

    void text(uint32_t address, const std::string& value) {
        for (size_t index = 0; index <= value.size(); ++index) {
            image.memory.write8(address + static_cast<uint32_t>(index),
                                static_cast<uint8_t>(value.c_str()[index]), 0);
        }
    }

    std::string text(uint32_t address) {
        std::string value;
        while (const uint8_t byte = image.memory.read8(address++, 0)) {
            value.push_back(static_cast<char>(byte));
        }
        return value;
    }
};

void test_working_directory_positioned_reads_and_saves() {
    test::TempDir directory;
    std::filesystem::create_directories(directory.path() / "content/sub");
    std::filesystem::create_directories(directory.path() / "save/slot-1");
    std::ofstream(directory.path() / "content/sub/data.txt") << "0123456789";
    std::ofstream(directory.path() / "save/slot-1/old.sav") << "x";

    Guest guest;
    const uint8_t branch[4] = {0x48, 0, 0, 0};
    guest.image.memory.map(kReturn, 4, {true, false, true}, branch);
    guest.image.memory.map(kData, 0x10000, {true, true, false});
    uint32_t address = kImports;
    for (const auto& [module, symbol] :
         std::initializer_list<std::pair<const char*, const char*>>{
             {"coreinit", "FSInit"},
             {"coreinit", "FSAddClient"},
             {"coreinit", "FSInitCmdBlock"},
             {"coreinit", "FSChangeDir"},
             {"coreinit", "FSGetCwd"},
             {"coreinit", "FSOpenFile"},
             {"coreinit", "FSReadFileWithPos"},
             {"nn_save", "SAVEInit"},
             {"nn_save", "SAVERemove"},
             {"nn_save", "SAVEGetSharedDataTitlePath"}}) {
        guest.image.imports.emplace(address, ImportTarget{module, symbol});
        address += 4;
    }
    CafeRuntime runtime(guest.image);
    CafeFilesystem filesystem(guest.image, directory.path(),
                              directory.path() / "save");
    filesystem.register_handlers(runtime);
    Executor executor(guest.image);
    runtime.register_imports(executor);

    guest.call(executor, "FSInit");
    guest.call(executor, "FSAddClient", {kClient, 0});
    guest.call(executor, "FSInitCmdBlock", {kBlock});

    guest.text(kName, "sub");
    test::require(guest.call(executor, "FSChangeDir",
                             {kClient, kBlock, kName, 0}) == 0,
                  "FSChangeDir accepts a relative directory");
    guest.call(executor, "FSGetCwd", {kClient, kBlock, kBuffer, 0x100, 0});
    test::require(guest.text(kBuffer) == "/vol/content/sub/",
                  "FSGetCwd follows");

    guest.text(kName, "data.txt");
    guest.text(kMode, "r");
    test::require(guest.call(executor, "FSOpenFile",
                             {kClient, kBlock, kName, kMode, kHandle, 0}) == 0,
                  "names resolve under the working directory");
    const uint32_t handle = guest.image.memory.read32(kHandle, 0);
    guest.image.memory.write32(kStack + 8, 0, 0);
    test::require(
        guest.call(executor, "FSReadFileWithPos",
                   {kClient, kBlock, kBuffer, 1, 3, 4, handle, 0}) == 3 &&
            guest.image.memory.read8(kBuffer, 0) == '4' &&
            guest.image.memory.read8(kBuffer + 2, 0) == '6',
        "FSReadFileWithPos reads from the position");

    guest.call(executor, "SAVEInit");
    guest.text(kName, "old.sav");
    test::require(guest.call(executor, "SAVERemove",
                             {kClient, kBlock, 1, kName, 0}) == 0 &&
                      !std::filesystem::exists(directory.path() /
                                               "save/slot-1/old.sav"),
                  "SAVERemove deletes the file");

    guest.text(kName, "a.bin");
    guest.call(executor, "SAVEGetSharedDataTitlePath",
               {0x0005001B, 0x10040300, kName, kBuffer, 0x100});
    test::require(guest.text(kBuffer) ==
                      "/vol/storage_mlc01/sys/title/0005001b/10040300/"
                      "content/a.bin",
                  "the shared path names the title");

    const auto open = [&](const char* name, const char* mode) {
        guest.text(kName, name);
        guest.text(kMode, mode);
        return static_cast<int32_t>(
            guest.call(executor, "FSOpenFile",
                       {kClient, kBlock, kName, kMode, kHandle, 0xFFFFFFFF}));
    };
    constexpr const char* kDatabase =
        "/vol/storage_mlc01/usr/save/00050010/1004a100/user/common/db/a.dat";
    test::require(open(kDatabase, "r") == -6,
                  "a missing shared save is not found");
    test::require(open(kDatabase, "w+") == 0 && open(kDatabase, "r") == 0,
                  "a shared save can be created and opened again");
    test::require(open("/vol/storage_mlc01/sys/title/a.dat", "w") == -10,
                  "system titles are read-only");
    test::require(open("/vol/storage_mlc01/usr/save/../../a.dat", "w") < 0,
                  "a shared save path cannot leave its folder");
}
} // namespace

int main() { test_working_directory_positioned_reads_and_saves(); }
