// The calls of a Machine about its threads.
#include "runtime/machine.h"

#include "scheduler_call.h"

#include <utility>

namespace nwii::runtime {
uint32_t Machine::add_thread(CPUContext context, int32_t priority) {
    const uint32_t address = abi::kSecondThread;
    ask(nl_scheduler_add_boot_thread, scheduler_.get(), address, &context,
        priority);
    coreinit_.initialize_thread(address, 2, priority, context.gpr[1], 0);
    ask(nl_scheduler_apply_changes, scheduler_.get());
    return address;
}

void Machine::add_suspended_thread(uint32_t address, CPUContext context,
                                   int32_t priority, uint8_t affinity) {
    ask(nl_scheduler_add, scheduler_.get(), address, &context, priority,
        affinity);
}

bool Machine::has_thread(uint32_t address) const {
    return nl_scheduler_has_thread(scheduler_.get(), address);
}

void Machine::set_thread_affinity(uint32_t thread_address, uint8_t affinity) {
    ask(nl_scheduler_set_affinity, scheduler_.get(), thread_address, affinity);
}

void Machine::resume_thread(uint32_t thread_address) {
    ask(nl_scheduler_resume, scheduler_.get(), thread_address);
}

NlThread Machine::thread(uint32_t address) const {
    NlThread found;
    ask(nl_scheduler_thread, scheduler_.get(), address, &found);
    return found;
}

NlThread Machine::current_thread() const {
    NlThread found;
    ask(nl_scheduler_current, scheduler_.get(), &found);
    return found;
}

CPUContext& Machine::context(uint32_t thread_address) {
    void* found = nullptr;
    ask(nl_scheduler_context, scheduler_.get(), thread_address, &found);
    return *static_cast<CPUContext*>(found);
}

const CPUContext& Machine::context(uint32_t thread_address) const {
    return const_cast<Machine*>(this)->context(thread_address);
}

uint32_t Machine::current_thread_address() const {
    return current_thread().address;
}

uint32_t Machine::current_core_id() const {
    uint32_t core = 0;
    ask(nl_scheduler_core, scheduler_.get(), &core);
    return core;
}

int32_t Machine::current_thread_priority() const {
    return current_thread().priority;
}

void Machine::pin_current_core() { ask(nl_scheduler_pin, scheduler_.get()); }

void Machine::unpin_current_core() {
    ask(nl_scheduler_unpin, scheduler_.get());
}

void Machine::block_current(uint32_t wait_object) {
    block_thread(current_thread_address(), wait_object);
}

void Machine::exit_current(int32_t value) {
    ask(nl_scheduler_exit_current, scheduler_.get(), value);
}

void Machine::block_thread(uint32_t thread_address, uint32_t wait_object) {
    ask(nl_scheduler_block, scheduler_.get(), thread_address, wait_object);
}

void Machine::wake_thread(uint32_t thread_address) {
    ask(nl_scheduler_wake, scheduler_.get(), thread_address);
}

void Machine::wake_waiters(uint32_t wait_object) {
    ask(nl_scheduler_wake_waiters, scheduler_.get(), wait_object);
}

void Machine::sleep_current(uint64_t delta_ticks) {
    block_current_until(0, delta_ticks);
}

void Machine::block_current_until(uint32_t wait_object, uint64_t delta_ticks) {
    ask(nl_scheduler_block_until, scheduler_.get(), wait_object, delta_ticks);
}

bool Machine::take_wait_timeout(uint32_t thread_address) {
    bool timed_out = false;
    ask(nl_scheduler_take_timeout, scheduler_.get(), thread_address,
        &timed_out);
    return timed_out;
}

bool Machine::thread_has_ended(uint32_t thread_address) const {
    return thread(thread_address).state == NL_THREAD_STATE_MORIBUND;
}

void Machine::dump_threads(std::ostream& output) const {
    NlThread item;
    const void* found = nullptr;
    for (size_t index = 0;
         nl_scheduler_thread_at(scheduler_.get(), index, &item, &found);
         ++index) {
        const auto& cpu = *static_cast<const CPUContext*>(found);
        output << "THREAD address=0x" << std::hex << item.address << " pc=0x"
               << cpu.pc << " lr=0x" << cpu.lr << " entry=0x"
               << image_.memory.read32(item.address + abi::kOsThreadEntryOffset,
                                       cpu.pc)
               << " priority=" << std::dec << item.priority
               << " affinity=" << unsigned(item.affinity)
               << " state=" << unsigned(item.state) << " wait=0x" << std::hex
               << item.wait_object << " sleeping=" << item.sleeping << '\n';
    }
}
} // namespace nwii::runtime
