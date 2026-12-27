#pragma once

#include "guest_fault.h"
#include "nl_kernel.h"

#include <stdexcept>

namespace nwii::runtime {
// Throws what a status of the scheduler stands for.
inline void check(const NlScheduler* scheduler, const NlStatus& status) {
    switch (status.kind) {
    case NL_STATUS_KIND_OK:
        return;
    case NL_STATUS_KIND_INVALID_ARGUMENT:
        throw std::invalid_argument(status.message);
    case NL_STATUS_KIND_RUNTIME_ERROR:
        throw std::runtime_error(status.message);
    case NL_STATUS_KIND_LOGIC_ERROR:
        throw std::logic_error(status.message);
    default:
        throw guest_fault(nl_scheduler_fault(scheduler));
    }
}

template <typename Call, typename... Arguments>
void ask(Call call, NlScheduler* scheduler, Arguments... arguments) {
    check(scheduler, call(scheduler, arguments...));
}
} // namespace nwii::runtime
