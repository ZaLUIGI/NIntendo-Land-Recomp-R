#pragma once

#include <cstdint>

namespace nwii::runtime {
class GuestMemory;
struct CPUContext;

// The whole 32-bit guest address space reserved as one host range, so guest
// code reads and writes it directly. Only committed parts are accessible.
class FlatGuestSpace {
public:
    FlatGuestSpace();
    ~FlatGuestSpace();
    FlatGuestSpace(const FlatGuestSpace&) = delete;
    FlatGuestSpace& operator=(const FlatGuestSpace&) = delete;

    uint8_t* base() const { return base_; }
    // Makes the pages that hold the range readable and writable. Fresh pages
    // read as zero.
    void commit(uint32_t address, uint32_t size);

private:
    uint8_t* base_{};
};

// Names the processor state to report when guest code touches an address that
// is not committed. Such an access ends the program with that report.
void set_flat_fault_context(const CPUContext* cpu,
                            const GuestMemory* memory);
} // namespace nwii::runtime
