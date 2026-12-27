#pragma once

#include <filesystem>
#include <functional>
#include <memory>
#include <optional>

struct NlConsole;
struct NlLibrary;

namespace nwii::runtime {
class CafeRuntime;
struct CPUContext;
class GuestMemory;
class Machine;

// Console libraries written in Rust, in the workspace rust-nl.
class RustLibrary {
public:
    explicit RustLibrary(NlLibrary* library) : library_(library) {}

    void register_handlers(CafeRuntime& runtime);

private:
    struct Free {
        void operator()(NlLibrary* library) const;
    };

    std::unique_ptr<NlLibrary, Free> library_;
};

// Lets Rust use the memory and the machine outside a call of the title. A
// false result throws the fault that caused it.
void call_with_console(GuestMemory& memory, Machine* machine,
                       const std::function<bool(const NlConsole&)>& function,
                       uint32_t pc = 0);

// The title's files and saves.
// The native replacement of the title's Yaz0 decoder.
void yaz0_decode(CPUContext& cpu, GuestMemory& memory);

RustLibrary open_files(const std::filesystem::path& title_root,
                       const std::optional<std::filesystem::path>& save_root);
} // namespace nwii::runtime
