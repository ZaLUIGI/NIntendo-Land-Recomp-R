#include "runtime/cafe_filesystem.h"

#include "nl_files.h"
#include "runtime/cafe_runtime.h"

#include <array>
#include <exception>
#include <span>
#include <string>

namespace nwii::runtime {
namespace {
constexpr size_t kHostPathLimit = 4096;

// A fault waits here until the Rust call has returned.
struct CallMemory {
    GuestMemory& memory;
    uint32_t pc;
    std::exception_ptr fault;

    template <typename Access> bool attempt(Access access) {
        try {
            access();
            return true;
        } catch (...) {
            fault = std::current_exception();
            return false;
        }
    }
};

bool read_memory(void* context, uint32_t address, uint8_t* bytes,
                 uint32_t count) {
    auto& call = *static_cast<CallMemory*>(context);
    return call.attempt([&] {
        call.memory.read_bytes(address, std::span{bytes, count}, call.pc);
    });
}

bool write_memory(void* context, uint32_t address, const uint8_t* bytes,
                  uint32_t count) {
    auto& call = *static_cast<CallMemory*>(context);
    return call.attempt([&] {
        call.memory.write_bytes(address, std::span{bytes, count}, call.pc);
    });
}

NlText as_text(std::u8string_view text) {
    return {reinterpret_cast<const uint8_t*>(text.data()), text.size()};
}

std::string as_string(NlText text) {
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}
} // namespace

void CafeFilesystem::Free::operator()(NlFiles* files) const {
    nl_files_free(files);
}

CafeFilesystem::CafeFilesystem(
    ExecutionImage&, std::filesystem::path title_root,
    std::optional<std::filesystem::path> save_root) {
    const auto title = title_root.u8string();
    const auto save = save_root ? save_root->u8string() : std::u8string{};
    files_.reset(nl_files_new(as_text(title),
                              save_root ? as_text(save) : NlText{}));
}

std::optional<std::filesystem::path>
CafeFilesystem::resolve_content_path(std::string_view guest_path) const {
    std::array<char8_t, kHostPathLimit> path;
    const auto length = nl_files_content_path(
        files_.get(),
        {reinterpret_cast<const uint8_t*>(guest_path.data()),
         guest_path.size()},
        reinterpret_cast<uint8_t*>(path.data()), path.size());
    if (length == 0) {
        return std::nullopt;
    }
    return std::filesystem::path{std::u8string_view{path.data(), length}};
}

void CafeFilesystem::register_handlers(CafeRuntime& runtime) {
    for (size_t index = 0; index < nl_files_call_count(); ++index) {
        runtime.register_handler(
            as_string(nl_files_call_module(index)),
            as_string(nl_files_call_symbol(index)),
            [files = files_.get(), index](CPUContext& cpu,
                                          GuestMemory& memory) {
                CallMemory call{memory, cpu.pc, nullptr};
                NlFileGuest guest{cpu.gpr.data(), &call, read_memory,
                                  write_memory};
                if (!nl_files_call(files, index, &guest)) {
                    std::rethrow_exception(call.fault);
                }
                return HleAction::return_to_lr;
            });
    }
}
} // namespace nwii::runtime
