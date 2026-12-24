#include "runtime/cafe_report.h"

#include "runtime/cafe_runtime.h"

#include <bit>
#include <cstdio>
#include <string_view>

namespace nwii::runtime {
namespace {
constexpr size_t kMaxTextLength = 1024;
constexpr uint32_t kMaxCallers = 12;
constexpr uint32_t kRegisterArguments = 8;
constexpr uint32_t kStackArgumentOffset = 8;

// Hands out variadic arguments in the order the PowerPC ABI passes them.
class GuestArguments {
public:
    GuestArguments(const CPUContext& cpu, const GuestMemory& memory,
                   uint32_t next)
        : cpu_(cpu), memory_(memory), next_(next) {}

    uint32_t word() {
        if (next_ < kRegisterArguments) {
            return cpu_.gpr[3 + next_++];
        }
        return stack_word();
    }

    uint64_t double_word() {
        // A 64-bit value starts in an odd register, or on 8 bytes of stack.
        if (next_ < kRegisterArguments) {
            next_ += next_ % 2;
        }
        if (next_ >= kRegisterArguments) {
            stack_ += stack_ % 2;
        }
        const uint64_t high = word();
        return high << 32 | word();
    }

    double real() {
        if (next_real_ <= kRegisterArguments) {
            return std::bit_cast<double>(cpu_.fpr[next_real_++][0]);
        }
        stack_ += stack_ % 2;
        const uint64_t high = stack_word();
        return std::bit_cast<double>(high << 32 | stack_word());
    }

private:
    uint32_t stack_word() {
        const uint32_t address =
            cpu_.gpr[1] + kStackArgumentOffset + 4 * stack_++;
        memory_.validate(address, 4, cpu_.pc, MemoryAccess::read);
        return memory_.read32(address, cpu_.pc);
    }

    const CPUContext& cpu_;
    const GuestMemory& memory_;
    uint32_t next_;
    uint32_t next_real_{1};
    uint32_t stack_{};
};

bool is_one_of(char character, std::string_view set) {
    return set.find(character) != std::string_view::npos;
}

template <typename Value>
void append_value(std::string& output, const std::string& conversion,
                  Value value) {
    char text[512];
    std::snprintf(text, sizeof text, conversion.c_str(), value);
    output += text;
}

void append_integer(std::string& output, std::string flags, char type,
                    bool is_long_long, GuestArguments& arguments) {
    const bool is_signed = type == 'd' || type == 'i';
    long long value = 0;
    if (is_long_long) {
        value = static_cast<long long>(arguments.double_word());
    } else if (is_signed) {
        value = static_cast<int32_t>(arguments.word());
    } else {
        value = arguments.word();
    }
    append_value(output, flags + "ll" + (type == 'p' ? 'x' : type), value);
}
} // namespace

std::string guest_text(const GuestMemory& memory, uint32_t address) {
    std::string text;
    try {
        while (text.size() < kMaxTextLength) {
            const uint32_t next = address + static_cast<uint32_t>(text.size());
            memory.validate(next, 1, 0, MemoryAccess::read);
            const char character = static_cast<char>(memory.read8(next, 0));
            if (character == 0) {
                break;
            }
            text.push_back(character);
        }
    } catch (const GuestFault&) {
    }
    return text;
}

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

std::string format_guest_text(const CPUContext& cpu, const GuestMemory& memory,
                              uint32_t format_argument) {
    const std::string format =
        guest_text(memory, cpu.gpr[3 + format_argument]);
    GuestArguments arguments(cpu, memory, format_argument + 1);
    std::string output;
    for (size_t at = 0; at < format.size(); ++at) {
        if (format[at] != '%') {
            output += format[at];
            continue;
        }
        std::string flags = "%";
        uint32_t longs = 0;
        for (++at; at < format.size(); ++at) {
            const char character = format[at];
            if (character == 'l') {
                ++longs;
            } else if (character == '*') {
                flags += std::to_string(static_cast<int32_t>(arguments.word()));
            } else if (is_one_of(character, "-+ #.0123456789")) {
                flags += character;
            } else if (character != 'h' && character != 'z') {
                break;
            }
        }
        const char type = at < format.size() ? format[at] : '%';
        if (type == 's') {
            append_value(output, flags + "s",
                         guest_text(memory, arguments.word()).c_str());
        } else if (type == 'c') {
            append_value(output, flags + "c",
                         static_cast<int>(arguments.word()));
        } else if (is_one_of(type, "feEgG")) {
            append_value(output, flags + type, arguments.real());
        } else if (is_one_of(type, "diuxXop")) {
            append_integer(output, flags, type, longs > 1, arguments);
        } else {
            output += type;
        }
    }
    return output;
}

void register_report_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "coreinit", "OSReport", [](CPUContext& cpu, GuestMemory& memory) {
            std::fputs(format_guest_text(cpu, memory, 0).c_str(), stderr);
            return HleAction::return_to_lr;
        });
    // A va_list is not expanded, so only the format is shown.
    runtime.register_handler(
        "coreinit", "OSVReport", [](CPUContext& cpu, GuestMemory& memory) {
            std::fputs(guest_text(memory, cpu.gpr[3]).c_str(), stderr);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "coreinit", "OSConsoleWrite",
        [](CPUContext& cpu, GuestMemory& memory) {
            const std::string text = guest_text(memory, cpu.gpr[3]);
            std::fputs(text.substr(0, cpu.gpr[4]).c_str(), stderr);
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
