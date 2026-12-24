#pragma once

#include <filesystem>
#include <memory>
#include <optional>

struct NlLibrary;

namespace nwii::runtime {
class CafeRuntime;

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

// The title's files and saves.
RustLibrary open_files(const std::filesystem::path& title_root,
                       const std::optional<std::filesystem::path>& save_root);
} // namespace nwii::runtime
