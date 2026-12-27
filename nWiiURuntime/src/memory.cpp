// The C++ face of the memory in nl-machine.
#include "guest_fault.h"

#include <cstddef>
#include <stdexcept>
#include <type_traits>
#include <utility>

namespace nwii::runtime {
namespace {
static_assert(sizeof(GuestMemoryCallbacks) == sizeof(NlMemoryCallbacks));
static_assert(sizeof(MemoryPermissions) == sizeof(NlPermissions));
static_assert(sizeof(MemoryAccess) == sizeof(uint32_t));

void throw_fault(const NlFault* fault) { throw guest_fault(*fault); }

void require(bool done, const NlFault& fault) {
    if (!done) {
        throw guest_fault(fault);
    }
}

void require(const NlError& error) {
    switch (error.kind) {
    case NL_ERROR_KIND_NONE:
        return;
    case NL_ERROR_KIND_RUNTIME:
        throw std::runtime_error(error.message);
    case NL_ERROR_KIND_LOGIC:
        throw std::logic_error(error.message);
    default:
        throw std::invalid_argument(error.message);
    }
}

// Rust sees a GuestMemory as its two fields.
NlMemory* handle(const GuestMemory* memory) {
    return reinterpret_cast<NlMemory*>(const_cast<GuestMemory*>(memory));
}
} // namespace

GuestFault::GuestFault(std::string reason, uint32_t address, uint32_t width,
                       uint32_t pc, MemoryAccess access)
    : std::runtime_error(std::move(reason)), address(address), width(width),
      pc(pc), access(access) {}

GuestMemory::GuestMemory() {
    static_assert(std::is_standard_layout_v<GuestMemory>);
    static_assert(sizeof(GuestMemory) == sizeof(NlMemory));
    static_assert(offsetof(GuestMemory, flat_base_) == 0);
    require(nl_memory_new(handle(this), nullptr, throw_fault));
}

GuestMemory::GuestMemory(GuestMemoryCallbacks callbacks) {
    require(nl_memory_new(
        handle(this),
        reinterpret_cast<const NlMemoryCallbacks*>(&callbacks), throw_fault));
}

GuestMemory::~GuestMemory() { nl_memory_free(handle(this)); }

GuestMemory::GuestMemory(GuestMemory&& other) noexcept
    : flat_base_(std::exchange(other.flat_base_, nullptr)),
      state_(std::exchange(other.state_, nullptr)) {}

GuestMemory& GuestMemory::operator=(GuestMemory&& other) noexcept {
    std::swap(flat_base_, other.flat_base_);
    std::swap(state_, other.state_);
    return *this;
}

void GuestMemory::map(uint32_t address, uint32_t size,
                      MemoryPermissions permissions,
                      std::span<const uint8_t> initial) {
    require(nl_memory_map(handle(this), address, size,
                          {permissions.readable, permissions.writable,
                           permissions.executable},
                          initial.data(), initial.size()));
}

void GuestMemory::use_flat_space() {
    require(nl_memory_use_flat_space(handle(this)));
}

uint64_t GuestMemory::mapped_bytes() const {
    return nl_memory_mapped_bytes(handle(this));
}

uint64_t GuestMemory::resident_bytes() const {
    return nl_memory_resident_bytes(handle(this));
}

#define NWII_ACCESSORS(width)                                                  \
    uint##width##_t GuestMemory::read##width##_slow(uint32_t address,          \
                                                    uint32_t pc) const {       \
        uint##width##_t value;                                                 \
        NlFault fault;                                                         \
        require(nl_memory_read##width(handle(this), address, pc, &value,       \
                                      &fault),                                 \
                fault);                                                        \
        return value;                                                          \
    }                                                                          \
    void GuestMemory::write##width##_slow(                                     \
        uint32_t address, uint##width##_t value, uint32_t pc) {                \
        NlFault fault;                                                         \
        require(nl_memory_write##width(handle(this), address, value, pc,       \
                                       &fault),                                \
                fault);                                                        \
    }
NWII_ACCESSORS(8)
NWII_ACCESSORS(16)
NWII_ACCESSORS(32)
NWII_ACCESSORS(64)
#undef NWII_ACCESSORS

void GuestMemory::read_bytes(uint32_t address, std::span<uint8_t> output,
                             uint32_t pc) const {
    NlFault fault;
    require(nl_memory_read_bytes(handle(this), address, output.data(),
                                 output.size(), pc, &fault),
            fault);
}

void GuestMemory::write_bytes(uint32_t address,
                              std::span<const uint8_t> input, uint32_t pc) {
    NlFault fault;
    require(nl_memory_write_bytes(handle(this), address, input.data(),
                                  input.size(), pc, &fault),
            fault);
}

void GuestMemory::fill(uint32_t address, uint32_t size,
                       std::span<const uint8_t> pattern, uint32_t pc) {
    if (size != 0 && pattern.empty()) {
        throw std::invalid_argument("guest memory fill pattern is empty");
    }
    NlFault fault;
    require(nl_memory_fill(handle(this), address, size, pattern.data(),
                           pattern.size(), pc, &fault),
            fault);
}

void GuestMemory::validate(uint32_t address, uint32_t width, uint32_t pc,
                           MemoryAccess access) const {
    NlFault fault;
    require(nl_memory_validate(handle(this), address, width, pc,
                               static_cast<uint32_t>(access), &fault),
            fault);
}

void GuestMemory::validate_range(uint32_t address, uint32_t size, uint32_t pc,
                                 MemoryAccess access) const {
    NlFault fault;
    require(nl_memory_validate_range(handle(this), address, size, pc,
                                     static_cast<uint32_t>(access), &fault),
            fault);
}

uint32_t GuestMemory::fetch32(uint32_t address) const {
    uint32_t value;
    NlFault fault;
    require(nl_memory_fetch32(handle(this), address, &value, &fault), fault);
    return value;
}

void GuestMemory::patch16(uint32_t address, uint16_t value) {
    NlFault fault;
    require(nl_memory_patch16(handle(this), address, value, &fault), fault);
}

void GuestMemory::patch32(uint32_t address, uint32_t value) {
    NlFault fault;
    require(nl_memory_patch32(handle(this), address, value, &fault), fault);
}
} // namespace nwii::runtime
