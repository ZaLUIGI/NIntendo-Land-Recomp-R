#pragma once

#include "runtime/execution_image.h"
#include "runtime/executor.h"

#include <filesystem>
#include <memory>
#include <optional>
#include <string_view>

struct NlFiles;

namespace nwii::runtime {
class CafeRuntime;

// Binds the title's file and save calls to the Rust crate nl-files.
class CafeFilesystem {
public:
    CafeFilesystem(ExecutionImage& image, std::filesystem::path title_root,
                   std::optional<std::filesystem::path> save_root);

    void register_handlers(CafeRuntime& runtime);

    std::optional<std::filesystem::path>
    resolve_content_path(std::string_view guest_path) const;

private:
    struct Free {
        void operator()(NlFiles* files) const;
    };

    std::unique_ptr<NlFiles, Free> files_;
};
} // namespace nwii::runtime
