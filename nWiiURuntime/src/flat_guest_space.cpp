#include "runtime/flat_guest_space.h"

#include "runtime/cpu_context.h"
#include "runtime/memory.h"

#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <stdexcept>
#include <string>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <csignal>
#include <sys/mman.h>
#include <unistd.h>
#endif

namespace nwii::runtime {
namespace {
constexpr uint64_t kGuestBytes = uint64_t{1} << 32;
// An access that starts at the last guest address must still land inside.
constexpr uint64_t kReservedBytes = kGuestBytes + 0x10000;
constexpr int kFaultExitCode = 3;
constexpr uint32_t kMaxCallers = 12;

std::atomic<uint8_t*> faulting_base{};
thread_local const CPUContext* fault_context{};
thread_local const GuestMemory* fault_memory{};

bool in_guest_space(const void* address) {
    const auto* base = faulting_base.load();
    const auto* byte = static_cast<const uint8_t*>(address);
    return base != nullptr && byte >= base && byte < base + kReservedBytes;
}

// The return addresses on the stack, from the innermost call out.
std::string guest_call_chain(const CPUContext& cpu, const GuestMemory& memory) {
    std::string chain;
    uint32_t frame = cpu.gpr[1];
    try {
        for (uint32_t depth = 0; depth < kMaxCallers; ++depth) {
            memory.validate(frame, 4, cpu.pc, MemoryAccess::read);
            frame = memory.read32(frame, cpu.pc);
            if (frame == 0) {
                break;
            }
            memory.validate(frame + 4, 4, cpu.pc, MemoryAccess::read);
            char address[16];
            std::snprintf(address, sizeof address, " %08X",
                          memory.read32(frame + 4, cpu.pc));
            chain += address;
        }
    } catch (const GuestFault&) {
    }
    return chain;
}

[[noreturn]] void report_fault(const void* address, const char* access) {
    const auto offset = static_cast<unsigned long long>(
        static_cast<const uint8_t*>(address) - faulting_base.load());
    std::fprintf(stderr, "STOP guest_fault: unmapped guest %s\n", access);
    std::fprintf(stderr, "Address: 0x%08llX\n", offset);
    if (fault_context != nullptr) {
        std::fprintf(stderr, "PC: 0x%08X\nLR: 0x%08X\nInstructions: %llu\n",
                     fault_context->pc, fault_context->lr,
                     static_cast<unsigned long long>(
                         fault_context->instruction_count));
        for (size_t index = 0; index < fault_context->gpr.size(); ++index) {
            std::fprintf(stderr, "r%zu=%08X%c", index,
                         fault_context->gpr[index],
                         index % 8 == 7 ? '\n' : ' ');
        }
        std::fprintf(stderr, "Callers:%s\n",
                     guest_call_chain(*fault_context, *fault_memory).c_str());
    }
    std::fflush(nullptr);
    std::_Exit(kFaultExitCode);
}

#ifdef _WIN32
LONG CALLBACK on_exception(EXCEPTION_POINTERS* info) {
    const auto& record = *info->ExceptionRecord;
    if (record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    const auto* address =
        reinterpret_cast<const void*>(record.ExceptionInformation[1]);
    if (!in_guest_space(address)) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    report_fault(address,
                 record.ExceptionInformation[0] == 1 ? "write" : "read");
}

void install_fault_handler() {
    static void* const handler = AddVectoredExceptionHandler(1, on_exception);
    if (handler == nullptr) {
        throw std::runtime_error("cannot install the guest fault handler");
    }
}
#else
void on_signal(int number, siginfo_t* info, void*) {
    if (in_guest_space(info->si_addr)) {
        report_fault(info->si_addr, "access");
    }
    std::signal(number, SIG_DFL);
}

void install_fault_handler() {
    struct sigaction action {};
    action.sa_sigaction = on_signal;
    action.sa_flags = SA_SIGINFO;
    if (sigaction(SIGSEGV, &action, nullptr) != 0 ||
        sigaction(SIGBUS, &action, nullptr) != 0) {
        throw std::runtime_error("cannot install the guest fault handler");
    }
}
#endif
} // namespace

FlatGuestSpace::FlatGuestSpace() {
#ifdef _WIN32
    base_ = static_cast<uint8_t*>(
        VirtualAlloc(nullptr, kReservedBytes, MEM_RESERVE, PAGE_NOACCESS));
#else
    void* const reserved =
        mmap(nullptr, kReservedBytes, PROT_NONE,
             MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    base_ = reserved == MAP_FAILED ? nullptr : static_cast<uint8_t*>(reserved);
#endif
    if (base_ == nullptr) {
        throw std::runtime_error("cannot reserve the guest address space");
    }
    install_fault_handler();
    faulting_base = base_;
}

FlatGuestSpace::~FlatGuestSpace() {
    uint8_t* expected = base_;
    faulting_base.compare_exchange_strong(expected, nullptr);
#ifdef _WIN32
    VirtualFree(base_, 0, MEM_RELEASE);
#else
    munmap(base_, kReservedBytes);
#endif
}

void FlatGuestSpace::commit(uint32_t address, uint32_t size) {
#ifdef _WIN32
    const bool committed = VirtualAlloc(base_ + address, size, MEM_COMMIT,
                                        PAGE_READWRITE) != nullptr;
#else
    const uint64_t page_mask = static_cast<uint64_t>(getpagesize()) - 1;
    const uint64_t first = address & ~page_mask;
    const uint64_t length = uint64_t{address} + size - first;
    const bool committed =
        mprotect(base_ + first, length, PROT_READ | PROT_WRITE) == 0;
#endif
    if (!committed) {
        throw std::runtime_error("cannot commit guest memory");
    }
}

void set_flat_fault_context(const CPUContext* cpu,
                            const GuestMemory* memory) {
    fault_context = cpu;
    fault_memory = memory;
}
} // namespace nwii::runtime
