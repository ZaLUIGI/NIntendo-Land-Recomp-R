#include "runtime/rust_library.h"

#include "nl_files.h"
#include "nl_guest.h"
#include "runtime/cafe_runtime.h"

#include <exception>
#include <span>
#include <string>

namespace nwii::runtime {
namespace {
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

MemoryAccess as_access(NlAccess access) {
    switch (access) {
    case NL_ACCESS_WRITE:
        return MemoryAccess::write;
    case NL_ACCESS_EXECUTE:
        return MemoryAccess::execute;
    default:
        return MemoryAccess::read;
    }
}

NlText as_text(std::u8string_view text) {
    return {reinterpret_cast<const uint8_t*>(text.data()), text.size()};
}

std::string as_string(NlText text) {
    return {reinterpret_cast<const char*>(text.bytes), text.length};
}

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

bool check_memory(void* context, uint32_t address, uint32_t length,
                  NlAccess access) {
    auto& call = *static_cast<CallMemory*>(context);
    return call.attempt([&] {
        call.memory.validate_range(address, length, call.pc,
                                   as_access(access));
    });
}

void refuse(void* context, NlText reason, uint32_t address, NlAccess access) {
    auto& call = *static_cast<CallMemory*>(context);
    call.attempt([&] {
        throw GuestFault(as_string(reason), address, 4, call.pc,
                         as_access(access));
    });
}
} // namespace

void RustLibrary::Free::operator()(NlLibrary* library) const {
    nl_library_free(library);
}

void RustLibrary::register_handlers(CafeRuntime& runtime) {
    NlText module;
    NlText symbol;
    for (size_t index = 0;
         nl_library_name(library_.get(), index, &module, &symbol); ++index) {
        runtime.register_handler(
            as_string(module), as_string(symbol),
            [library = library_.get(), index](CPUContext& cpu,
                                              GuestMemory& memory) {
                CallMemory call{memory, cpu.pc, nullptr};
                NlCaller caller{cpu.gpr.data(), cpu.fpr.front().data(),
                                &call,          read_memory,
                                write_memory,   check_memory,
                                refuse};
                if (!nl_library_call(library, index, &caller)) {
                    std::rethrow_exception(call.fault);
                }
                return HleAction::return_to_lr;
            });
    }
}

RustLibrary open_files(const std::filesystem::path& title_root,
                       const std::optional<std::filesystem::path>& save_root) {
    const auto title = title_root.u8string();
    const auto save = save_root ? save_root->u8string() : std::u8string{};
    return RustLibrary{
        nl_files_new(as_text(title), save_root ? as_text(save) : NlText{})};
}
} // namespace nwii::runtime
