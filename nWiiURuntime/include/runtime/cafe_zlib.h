#pragma once

#include <cstdint>
#include <map>
#include <zlib.h>

namespace nwii::runtime {
class CafeRuntime;
class GuestMemory;
struct CPUContext;

// zlib125 on the host's zlib. Each guest z_stream has a host stream of its
// own, and the guest's counters and pointers are kept in step with it.
class CafeZlib {
public:
    static constexpr uint32_t kGuestStreamSize = 0x38;

    CafeZlib() = default;
    ~CafeZlib();
    CafeZlib(const CafeZlib&) = delete;
    CafeZlib& operator=(const CafeZlib&) = delete;
    CafeZlib(CafeZlib&&) = delete;
    CafeZlib& operator=(CafeZlib&&) = delete;

    void register_handlers(CafeRuntime& runtime);

private:
    int inflate_init(CPUContext& cpu, GuestMemory& memory);
    int inflate_step(CPUContext& cpu, GuestMemory& memory);
    int inflate_end(uint32_t stream);

    // Map nodes never move, which zlib requires of an open stream.
    std::map<uint32_t, z_stream> streams_;
};
} // namespace nwii::runtime
