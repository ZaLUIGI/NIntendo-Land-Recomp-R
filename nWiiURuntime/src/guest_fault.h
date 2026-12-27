#pragma once

#include "nl_machine.h"
#include "runtime/memory.h"

namespace nwii::runtime {
inline GuestFault guest_fault(const NlFault& fault) {
    return GuestFault(fault.reason, fault.address, fault.width, fault.pc,
                      static_cast<MemoryAccess>(fault.access));
}
} // namespace nwii::runtime
