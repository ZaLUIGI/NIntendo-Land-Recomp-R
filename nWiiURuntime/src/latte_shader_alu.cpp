#include "runtime/latte_shader_emitter.h"

#include <algorithm>
#include <optional>

namespace nwii::runtime::latte {
namespace {
constexpr uint32_t kCfAluBreak = 0x0E;
constexpr uint32_t kAluNop = 0x1A;
constexpr uint32_t kAluMov = 0x19;
constexpr uint32_t kAluMovaFloor = 0x16;
constexpr uint32_t kAluMovaInt = 0x18;
constexpr uint32_t kAluDot4 = 0x50;
constexpr uint32_t kAluDot4Ieee = 0x51;
constexpr uint32_t kAluCube = 0x52;
constexpr uint32_t kAluMul = 0x01;
constexpr uint32_t kAluLogClamped = 0x62;
constexpr uint32_t kAluRecipClamped = 0x64;
constexpr uint32_t kAluRecipFf = 0x65;
constexpr uint32_t kAluRecipSqrtClamped = 0x67;
constexpr uint32_t kAluRecipSqrtFf = 0x68;
constexpr const char* kLargestFloat = "3.40282347E+38";
constexpr uint32_t kSelectorLiteral = 253;
constexpr uint32_t kSelectorPreviousVector = 254;
constexpr uint32_t kSelectorPreviousScalar = 255;
constexpr int kAddressMin = -256;
constexpr int kAddressMax = 255;

struct SourceFields {
    uint32_t selector{};
    uint32_t channel{};
    bool negate{};
    bool absolute{};
    bool relative{};
};

bool is_unary(uint32_t opcode) {
    return (opcode >= 0x10 && opcode <= 0x14) || opcode == kAluMovaFloor ||
           opcode == kAluMovaInt || opcode == kAluMov || opcode == 0x33 ||
           (opcode >= 0x61 && opcode <= 0x6F) || opcode == 0x79;
}

uint32_t source_count(const AluInstruction& instruction) {
    if (((instruction.w1 >> 15) & 7u) != 0) {
        return 3;
    }
    return is_unary((instruction.w1 >> 7) & 0x7FFu) ? 1 : 2;
}

bool is_transcendental(uint32_t opcode) {
    return (opcode >= 0x61 && opcode <= 0x6F) || opcode == 0x73 ||
           opcode == 0x75 || opcode == 0x79;
}

bool is_cube(const AluInstruction& instruction) {
    return ((instruction.w1 >> 15) & 7u) == 0 &&
           ((instruction.w1 >> 7) & 0x7FFu) == kAluCube;
}

bool is_dot4(const AluInstruction& instruction) {
    const uint32_t opcode = (instruction.w1 >> 7) & 0x7FFu;
    return ((instruction.w1 >> 15) & 7u) == 0 &&
           (opcode == kAluDot4 || opcode == kAluDot4Ieee);
}

std::string as_int(const std::string& value) {
    return "floatBitsToInt(" + value + ")";
}

std::string as_uint(const std::string& value) {
    return "floatBitsToUint(" + value + ")";
}

// Comparison results: 1.0 or 0.0, or an all-ones / all-zero bit pattern.
std::string as_flag(const std::string& condition) {
    return "(" + condition + " ? 1.0 : 0.0)";
}

std::string as_mask(const std::string& condition) {
    return "uintBitsToFloat(" + condition + " ? 0xFFFFFFFFu : 0u)";
}

std::string from_uint(const std::string& value) {
    return "uintBitsToFloat(" + value + ")";
}

std::string from_int(const std::string& value) {
    return "intBitsToFloat(" + value + ")";
}

std::string compare(const std::string& a, const char* op,
                    const std::string& b) {
    return a + " " + op + " " + b;
}

const char* compare_operator(uint32_t opcode) {
    switch (opcode & 3u) {
    case 0: return "==";
    case 1: return ">";
    case 2: return ">=";
    default: return "!=";
    }
}

// SETE, SETGT, SETGE, SETNE and their variants come in groups of four.
std::string set_value(uint32_t opcode, const std::string& a,
                      const std::string& b) {
    const char* op = compare_operator(opcode);
    if (opcode >= 0x08 && opcode <= 0x0B) {
        return as_flag(compare(a, op, b));
    }
    if (opcode >= 0x0C && opcode <= 0x0F) {
        return from_int("(" + compare(a, op, b) + " ? -1 : 0)");
    }
    if (opcode >= 0x3A && opcode <= 0x3D) {
        // This group does not start on a multiple of four.
        return as_mask(compare(as_int(a), compare_operator(opcode - 0x3A),
                               as_int(b)));
    }
    if (opcode == 0x3E || opcode == 0x3F) {
        return as_mask(compare(as_uint(a), opcode == 0x3E ? ">" : ">=",
                               as_uint(b)));
    }
    return {};
}

std::string integer_value(uint32_t opcode, const std::string& a,
                          const std::string& b) {
    const auto binary = [&](const char* op) {
        return from_uint(as_uint(a) + " " + op + " " + as_uint(b));
    };
    switch (opcode) {
    case 0x30: return binary("&");
    case 0x31: return binary("|");
    case 0x32: return binary("^");
    case 0x33: return from_uint("~" + as_uint(a));
    case 0x34: return binary("+");
    case 0x35: return binary("-");
    case 0x36: return from_int("max(" + as_int(a) + ", " + as_int(b) + ")");
    case 0x37: return from_int("min(" + as_int(a) + ", " + as_int(b) + ")");
    case 0x38: return from_uint("max(" + as_uint(a) + ", " + as_uint(b) + ")");
    case 0x39: return from_uint("min(" + as_uint(a) + ", " + as_uint(b) + ")");
    case 0x70:
        return from_int(as_int(a) + " >> (" + as_uint(b) + " & 31u)");
    case 0x71:
        return from_uint(as_uint(a) + " >> (" + as_uint(b) + " & 31u)");
    case 0x72:
        return from_uint(as_uint(a) + " << (" + as_uint(b) + " & 31u)");
    case 0x73:
    case 0x75: return binary("*");
    default: return {};
    }
}

std::string conversion_value(uint32_t opcode, const std::string& a) {
    switch (opcode) {
    case 0x6B: return from_int("int(" + a + ")");
    case 0x6C: return "float(" + as_int(a) + ")";
    case 0x6D: return "float(" + as_uint(a) + ")";
    case 0x79: return from_uint("uint(" + a + ")");
    default: return {};
    }
}

std::string scalar_value(uint32_t opcode, const std::string& a) {
    switch (opcode) {
    case 0x61: return "exp2(" + a + ")";
    case 0x62:
    case 0x63: return "log2(max(0.0, " + a + "))";
    case 0x64:
    case 0x65:
    case 0x66: return "(1.0 / " + a + ")";
    case 0x69: return "inversesqrt(" + a + ")";
    case 0x6A: return "sqrt(" + a + ")";
    case 0x6E: return "sin(" + a + " * 6.2831853)";
    case 0x6F: return "cos(" + a + " * 6.2831853)";
    default: return {};
    }
}

std::string float_value(uint32_t opcode, const std::string& a,
                        const std::string& b) {
    switch (opcode) {
    case 0x00: return a + " + " + b;
    case 0x01:
    case 0x02: return a + " * " + b;
    case 0x03:
    case 0x05: return "max(" + a + ", " + b + ")";
    case 0x04:
    case 0x06: return "min(" + a + ", " + b + ")";
    case 0x10: return "fract(" + a + ")";
    case 0x11: return "trunc(" + a + ")";
    case 0x13: return "roundEven(" + a + ")";
    case 0x14: return "floor(" + a + ")";
    case kAluMov: return a;
    default: return {};
    }
}

// The value an ALU instruction with two source operands produces, or an empty
// string when the opcode is not one of them.
std::string op2_value(uint32_t opcode, const std::string& a,
                      const std::string& b) {
    for (const auto& value :
         {float_value(opcode, a, b), set_value(opcode, a, b),
          integer_value(opcode, a, b), conversion_value(opcode, a),
          scalar_value(opcode, a)}) {
        if (!value.empty()) {
            return value;
        }
    }
    return {};
}

// PRED_SET* compares set the predicate as well as producing a value.
std::string predicate_condition(uint32_t opcode, const std::string& a,
                                const std::string& b) {
    if (opcode >= 0x20 && opcode <= 0x23) {
        return compare(a, compare_operator(opcode), b);
    }
    if (opcode >= 0x42 && opcode <= 0x45) {
        return compare(as_int(a), compare_operator(opcode - 0x42),
                       as_int(b));
    }
    return {};
}

std::string predicate_value(uint32_t opcode, const std::string& flag) {
    return opcode >= 0x42 ? as_mask(flag) : as_flag(flag);
}

// KILLE, KILLGT, KILLGE, KILLNE and their integer forms.
std::string kill_condition(uint32_t opcode, const std::string& a,
                           const std::string& b) {
    if (opcode >= 0x2C && opcode <= 0x2F) {
        return compare(a, compare_operator(opcode - 0x2C), b);
    }
    if (opcode >= 0x46 && opcode <= 0x49) {
        return compare(as_int(a), compare_operator(opcode - 0x46), as_int(b));
    }
    return {};
}

std::string address_value(uint32_t opcode, const std::string& a,
                          bool clamp_before_conversion) {
    const std::string range = ", " + std::to_string(kAddressMin) + ", " +
                              std::to_string(kAddressMax) + ")";
    if (opcode == kAluMovaFloor && clamp_before_conversion) {
        return "int(clamp(floor(" + a + "), " +
               std::to_string(kAddressMin) + ".0, " +
               std::to_string(kAddressMax) + ".0))";
    }
    if (opcode == kAluMovaFloor) {
        return "clamp(int(floor(" + a + "))" + range;
    }
    return "clamp(" + as_int(a) + range;
}

std::string apply_output_modifier(const std::string& expression,
                                  uint32_t modifier) {
    switch (modifier) {
    case 1: return "2.0 * (" + expression + ")";
    case 2: return "4.0 * (" + expression + ")";
    case 3: return "0.5 * (" + expression + ")";
    default: return expression;
    }
}

std::string clamp_if_asked(const std::string& expression, uint32_t w1) {
    return (w1 >> 31) != 0 ? "clamp(" + expression + ", 0.0, 1.0)"
                           : expression;
}

std::string op3_value(uint32_t opcode, const std::string& a,
                      const std::string& b, const std::string& c) {
    switch (opcode) {
    case 0x18: return "(" + a + " == 0.0 ? " + b + " : " + c + ")";
    case 0x19: return "(" + a + " > 0.0 ? " + b + " : " + c + ")";
    case 0x1A: return "(" + a + " >= 0.0 ? " + b + " : " + c + ")";
    case 0x1C: return "(" + as_int(a) + " == 0 ? " + b + " : " + c + ")";
    case 0x1D: return "(" + as_int(a) + " > 0 ? " + b + " : " + c + ")";
    case 0x1E: return "(" + as_int(a) + " >= 0 ? " + b + " : " + c + ")";
    case 0x07:
    case 0x10:
    case 0x14: return a + " * " + b + " + " + c;
    case 0x11: return "2.0 * (" + a + " * " + b + " + " + c + ")";
    case 0x12: return "4.0 * (" + a + " * " + b + " + " + c + ")";
    case 0x13: return "0.5 * (" + a + " * " + b + " + " + c + ")";
    default: return {};
    }
}

std::string clamped_to_largest(const std::string& value) {
    return "clamp(" + value + ", -" + kLargestFloat + ", " + kLargestFloat +
           ")";
}

// Operations whose result differs from the shared translation: the clamped
// and flushed reciprocal and logarithm forms, and the multiply that returns
// zero when either operand is zero.
std::string stage_op2_value(uint32_t opcode, const std::string& a,
                            const std::string& b) {
    switch (opcode) {
    case kAluMul: return "mulLegacy(" + a + ", " + b + ")";
    case kAluLogClamped:
        return "max(log2(max(0.0, " + a + ")), -" + kLargestFloat + ")";
    case kAluRecipClamped: return clamped_to_largest("1.0 / " + a);
    case kAluRecipFf: return "flushInfinity(1.0 / " + a + ")";
    case kAluRecipSqrtClamped:
        return clamped_to_largest("1.0 / sqrt(" + a + ")");
    case kAluRecipSqrtFf: return "flushInfinity(1.0 / sqrt(" + a + "))";
    default: return {};
    }
}

std::string stage_op3_value(uint32_t opcode, const std::string& a,
                            const std::string& b, const std::string& c) {
    const std::string sum = "mulLegacy(" + a + ", " + b + ") + " + c;
    switch (opcode) {
    case 0x10: return sum;
    case 0x11: return "2.0 * (" + sum + ")";
    case 0x12: return "4.0 * (" + sum + ")";
    case 0x13: return "0.5 * (" + sum + ")";
    default: return {};
    }
}

std::string register_index(uint32_t index, uint32_t mode, int maximum) {
    static constexpr std::array<const char*, 4> kAddress{"AR.x", "AR.y",
                                                         "AR.z", "AR.w"};
    if (mode >= kAddress.size()) {
        fail("unsupported ALU index mode " + std::to_string(mode));
    }
    return "clamp(" + std::to_string(index) + " + " + kAddress[mode] +
           ", 0, " + std::to_string(maximum) + ")";
}
void update_predicate(std::ostringstream& writes,
                      const AluInstruction& instruction,
                      const std::string& predicate,
                      const std::string& flag) {
    if (predicate.empty()) {
        fail("predicate update without compare");
    }
    if (((instruction.w1 >> 3) & 1u) != 0) {
        writes << "  predicateState = " << flag << ";\n";
    }
    if (((instruction.w1 >> 2) & 1u) != 0) {
        writes << "  execActive = " << flag << ";\n";
    }
}

SourceFields decode_source(const AluInstruction& instruction,
                           uint32_t index) {
    SourceFields fields;
    if (index == 0) {
        fields.relative = ((instruction.w0 >> 9) & 1u) != 0;
        fields.selector = instruction.w0 & 0x1FFu;
        fields.channel = (instruction.w0 >> 10) & 3u;
        fields.negate = ((instruction.w0 >> 12) & 1u) != 0;
        fields.absolute = ((instruction.w1 >> 15) & 7u) == 0 &&
                          (instruction.w1 & 1u) != 0;
    } else if (index == 1) {
        fields.relative = ((instruction.w0 >> 22) & 1u) != 0;
        fields.selector = (instruction.w0 >> 13) & 0x1FFu;
        fields.channel = (instruction.w0 >> 23) & 3u;
        fields.negate = ((instruction.w0 >> 25) & 1u) != 0;
        fields.absolute = ((instruction.w1 >> 15) & 7u) == 0 &&
                          ((instruction.w1 >> 1) & 1u) != 0;
    } else {
        fields.relative = ((instruction.w1 >> 9) & 1u) != 0;
        fields.selector = instruction.w1 & 0x1FFu;
        fields.channel = (instruction.w1 >> 10) & 3u;
        fields.negate = ((instruction.w1 >> 12) & 1u) != 0;
    }
    return fields;
}

}  // namespace

std::string Emitter::source(const AluInstruction& instruction, uint32_t index,
                            const std::vector<uint32_t>& literals) {
    const SourceFields fields = decode_source(instruction, index);
    const uint32_t selector = fields.selector;
    const uint32_t channel = fields.channel;
    const bool negate = fields.negate;
    const bool absolute = fields.absolute;
    const bool relative = fields.relative;

    const uint32_t index_mode = (instruction.w0 >> 26) & 7u;
    std::string value;
    if (selector < 128) {
        value = "R[" +
                (relative ? register_index(selector, index_mode, 127)
                          : std::to_string(selector)) +
                "]." + kChannel[channel];
    } else if (selector < 192) {
        if (relative) {
            fail("relative constant cache access");
        }
        const uint32_t cache = selector < 160 ? 0 : 1;
        const LatteUniformBlockRef ref{
            kcache_banks_[cache],
            kcache_[cache] + selector - (cache == 0 ? 128 : 160)};
        if (per_stage_) {
            value = block_word(ref.block, ref.vector, channel);
        } else {
            auto found = std::find(uniform_blocks_.begin(),
                                   uniform_blocks_.end(), ref);
            if (found == uniform_blocks_.end()) {
                found = uniform_blocks_.insert(uniform_blocks_.end(), ref);
            }
            value = "b[" +
                    std::to_string(static_cast<size_t>(
                        found - uniform_blocks_.begin())) +
                    "]." + kChannel[channel];
        }
    } else if (selector >= 256) {
        value = "c[" +
                (relative ? register_index(selector - 256, index_mode, 255)
                          : std::to_string(selector - 256)) +
                "]." + kChannel[channel];
    } else {
        switch (selector) {
        case 248: value = "0.0"; break;
        case 249: value = "1.0"; break;
        case 250: value = "uintBitsToFloat(1u)"; break;
        case 251: value = "uintBitsToFloat(0xFFFFFFFFu)"; break;
        case 252: value = "0.5"; break;
        case kSelectorLiteral:
            if (channel >= literals.size()) {
                fail("missing ALU literal");
            }
            value = "uintBitsToFloat(" + std::to_string(literals[channel]) +
                    "u)";
            break;
        case kSelectorPreviousVector:
            value = "PV." + std::string{kChannel[channel]};
            break;
        case kSelectorPreviousScalar: value = "PS"; break;
        default:
            fail("unsupported ALU source " + hex(selector));
        }
    }
    if (absolute) {
        value = "abs(" + value + ")";
    }
    if (negate) {
        value = "-(" + value + ")";
    }
    return value;
}

void Emitter::emit_alu(std::ostringstream& output, uint32_t cf0, uint32_t cf1) {
    const size_t start = static_cast<size_t>(cf0 & 0x3FFFFFu) * 8;
    const uint32_t opcode = (cf1 >> 26) & 0xFu;
    if (opcode != 0x08 && opcode != 0x09 && opcode != 0x0A &&
        opcode != 0x0B && opcode != 0x0F &&
        !(per_stage_ && opcode == kCfAluBreak)) {
        fail("unsupported ALU CF opcode " + hex(opcode), stage_, start, cf0, cf1);
    }
    last_predicate_.clear();
    if (opcode == 0x09) {
        output << "  execStack[execStackIndex++] = execActive;\n";
    }
    output << "  if (execActive) {\n";
    const uint32_t slots = ((cf1 >> 18) & 0x7Fu) + 1;
    kcache_[0] = ((cf1 >> 2) & 0xFFu) * 16u;
    kcache_[1] = ((cf1 >> 10) & 0xFFu) * 16u;
    kcache_banks_[0] = (cf0 >> 22) & 0xFu;
    kcache_banks_[1] = (cf0 >> 26) & 0xFu;
    size_t slot = 0;
    while (slot < slots) {
        std::vector<AluInstruction> group;
        for (uint32_t unit = 0; unit < 5 && slot < slots; ++unit, ++slot) {
            const size_t offset = start + slot * 8;
            AluInstruction instruction{word(program_, offset, stage_),
                                       word(program_, offset + 4, stage_),
                                       offset};
            group.push_back(instruction);
            if ((instruction.w0 >> 31) != 0) {
                ++slot;
                break;
            }
        }
        uint32_t literal_count = 0;
        for (const auto& instruction : group) {
            const uint32_t count = source_count(instruction);
            if (count > 0 && (instruction.w0 & 0x1FFu) == kSelectorLiteral) {
                literal_count = std::max(literal_count,
                                         ((instruction.w0 >> 10) & 3u) + 1);
            }
            if (count > 1 && ((instruction.w0 >> 13) & 0x1FFu) == kSelectorLiteral) {
                literal_count = std::max(literal_count,
                                         ((instruction.w0 >> 23) & 3u) + 1);
            }
            if (count > 2 && (instruction.w1 & 0x1FFu) == kSelectorLiteral) {
                literal_count = std::max(
                    literal_count, ((instruction.w1 >> 10) & 3u) + 1);
            }
        }
        std::vector<uint32_t> literals;
        literals.reserve(literal_count);
        for (uint32_t i = 0; i < literal_count; ++i) {
            literals.push_back(word(program_, start + slot * 8 + i * 4,
                                    stage_));
        }
        slot += (literal_count + 1) / 2;
        emit_group(output, group, literals);
    }
    if (opcode == kCfAluBreak) {
        if (open_loops_.empty()) {
            fail("loop break outside loop", stage_, start, cf0, cf1);
        }
        if (last_predicate_.empty()) {
            fail("ALU break without a predicate", stage_, start, cf0, cf1);
        }
        output << "  if (!" << last_predicate_ << ") { execStackIndex = loopStack"
               << open_loops_.back() << "; break; }\n";
    }
    output << "  }\n";
    if (opcode == 0x0A) {
        output << "  execActive = execStack[--execStackIndex];\n";
    } else if (opcode == 0x0B) {
        output << "  execStackIndex -= 2; "
                  "execActive = execStack[execStackIndex];\n";
    } else if (opcode == 0x0F) {
        output << "  if (execStack[execStackIndex - 1]) "
                  "execActive = !execActive;\n";
    }
}

void Emitter::emit_kill(std::ostringstream& output,
                        const std::string& condition) {
    if (!is_pixel()) {
        fail("kill in vertex shader");
    }
    output << "  if (" << condition << ") discard;\n";
}

void Emitter::emit_group(std::ostringstream& output,
                         const std::vector<AluInstruction>& group,
                         const std::vector<uint32_t>& literals) {
    const uint32_t group_id = group_index_++;
    std::ostringstream writes;
    size_t first_instruction = 0;
    if (!group.empty() && is_dot4(group.front())) {
        emit_dot4(output, writes, group, literals, group_id);
        first_instruction = 4;
    } else if (!group.empty() && is_cube(group.front())) {
        emit_cube(output, writes, group, literals, group_id);
        first_instruction = 4;
    }
    std::array<bool, 4> used{};
    used.fill(first_instruction != 0);
    for (size_t i = first_instruction; i < group.size(); ++i) {
        emit_instruction(output, writes, group[i], literals, group_id, i,
                         used);
    }
    output << writes.str();
    commit_cube_taint();
}

void Emitter::emit_dot4(std::ostringstream& output, std::ostringstream& writes,
                        const std::vector<AluInstruction>& group,
                        const std::vector<uint32_t>& literals,
                        uint32_t group_id) {
    if (group.size() < 4) {
        fail("DOT4 group without four lanes");
    }
    const std::string result = "dotResult" + std::to_string(group_id);
    const bool legacy = per_stage_ && ((group[0].w1 >> 7) & 0x7FFu) == kAluDot4;
    std::string sum;
    bool derived = false;
    for (size_t i = 0; i < 4; ++i) {
        sum += (i != 0 ? " + (" : "(") +
               multiply(source(group[i], 0, literals),
                        source(group[i], 1, literals), legacy) +
               ")";
        derived = derived || source_from_cube(group[i], 0) ||
                  source_from_cube(group[i], 1);
    }
    // All four lanes carry the same modifiers.
    sum = apply_output_modifier(sum, (group[0].w1 >> 5) & 3u);
    output << "  float " << result << " = "
           << clamp_if_asked(sum, group[0].w1) << ";\n";
    for (size_t i = 0; i < 4; ++i) {
        if (((group[i].w1 >> 4) & 1u) != 0) {
            writes << "  " << destination(group[i]) << " = " << result
                   << ";\n";
            record_register_taint(group[i], derived);
        }
    }
    writes << "  PV = vec4(" << result << ");\n";
    for (uint32_t channel = 0; channel < 4; ++channel) {
        pending_taint_.push_back(
            {TaintTarget::PreviousVector, 0, channel, derived});
    }
}

std::string Emitter::destination(const AluInstruction& instruction) const {
    const uint32_t gpr = (instruction.w1 >> 21) & 0x7Fu;
    const uint32_t channel = (instruction.w1 >> 29) & 3u;
    std::string index = std::to_string(gpr);
    if (((instruction.w1 >> 28) & 1u) != 0) {
        index = register_index(gpr, (instruction.w0 >> 26) & 7u, 127);
    }
    return "R[" + index + "]." + kChannel[channel];
}

void Emitter::emit_instruction(std::ostringstream& output,
                               std::ostringstream& writes,
                               const AluInstruction& instruction,
                               const std::vector<uint32_t>& literals,
                               uint32_t group_id, size_t index,
                               std::array<bool, 4>& used) {
    const uint32_t encoding = (instruction.w1 >> 15) & 7u;
    const uint32_t opcode = encoding == 0 ? (instruction.w1 >> 7) & 0x7FFu
                                          : (instruction.w1 >> 13) & 0x1Fu;
    if (encoding == 0 && opcode == kAluNop) {
        return;
    }
    const std::string suffix =
        std::to_string(group_id) + "_" + std::to_string(index);
    const std::string name = "alu" + suffix;
    const std::string flag = "pred" + suffix;
    const auto first = source(instruction, 0, literals);
    std::string expression;
    std::string predicate;
    std::string address_register;
    if (encoding != 0) {
        const auto second = source(instruction, 1, literals);
        const auto third = source(instruction, 2, literals);
        if (per_stage_) {
            expression = stage_op3_value(opcode, first, second, third);
            if (!expression.empty()) {
                helpers_used_ |= kHelperLegacyMultiply;
            }
        }
        if (expression.empty()) {
            expression = op3_value(opcode, first, second, third);
        }
        if (expression.empty()) {
            fail("unsupported ALU op3 " + hex(opcode), stage_,
                 instruction.offset, instruction.w0, instruction.w1);
        }
    } else {
        const auto second = source_count(instruction) > 1
                                ? source(instruction, 1, literals)
                                : std::string{};
        const std::string kill = kill_condition(opcode, first, second);
        if (!kill.empty()) {
            emit_kill(output, kill);
            return;
        }
        predicate = predicate_condition(opcode, first, second);
        expression = op2_expression(opcode, first, second);
        if (opcode == kAluMovaFloor || opcode == kAluMovaInt) {
            address_register = address_value(opcode, first, per_stage_);
            expression = per_stage_ && opcode == kAluMovaInt
                             ? from_int(address_register)
                             : "float(" + address_register + ")";
        }
        if (!predicate.empty()) {
            output << "  bool " << flag << " = " << predicate << ";\n";
            last_predicate_ = flag;
            expression = predicate_value(opcode, flag);
        }
        if (expression.empty()) {
            fail("unsupported ALU op2 " + hex(opcode), stage_,
                 instruction.offset, instruction.w0, instruction.w1);
        }
        expression = apply_output_modifier(expression,
                                           (instruction.w1 >> 5) & 3u);
    }
    expression = clamp_if_asked(expression, instruction.w1);

    const uint32_t channel = (instruction.w1 >> 29) & 3u;
    const bool scalar =
        (encoding == 0 && is_transcendental(opcode)) || used[channel];
    used[channel] = true;
    output << "  float " << name << " = " << expression << ";\n";
    if (encoding != 0 || ((instruction.w1 >> 4) & 1u) != 0) {
        writes << "  " << destination(instruction) << " = " << name << ";\n";
    }
    if (!address_register.empty()) {
        writes << "  AR." << kChannel[channel] << " = " << address_register
               << ";\n";
    }
    if (predicate.empty()) {
        writes << (scalar ? std::string{"  PS"}
                          : std::string{"  PV."} + kChannel[channel])
               << " = " << name << ";\n";
    }
    if (encoding == 0 && ((instruction.w1 >> 2) & 3u) != 0) {
        update_predicate(writes, instruction, predicate, flag);
    }
    if (per_stage_) {
        bool derived = false;
        for (uint32_t i = 0; i < source_count(instruction); ++i) {
            derived = derived || source_from_cube(instruction, i);
        }
        if (encoding != 0 || ((instruction.w1 >> 4) & 1u) != 0) {
            record_register_taint(instruction, derived);
        }
        if (predicate.empty()) {
            pending_taint_.push_back(
                {scalar ? TaintTarget::PreviousScalar
                        : TaintTarget::PreviousVector,
                 0, channel, derived});
        }
    }
}

std::string Emitter::multiply(const std::string& a, const std::string& b,
                              bool legacy) {
    if (!legacy) {
        return a + " * " + b;
    }
    helpers_used_ |= kHelperLegacyMultiply;
    return "mulLegacy(" + a + ", " + b + ")";
}

std::string Emitter::op2_expression(uint32_t opcode, const std::string& a,
                                    const std::string& b) {
    if (per_stage_) {
        const std::string value = stage_op2_value(opcode, a, b);
        if (!value.empty()) {
            helpers_used_ |= opcode == kAluMul ? kHelperLegacyMultiply
                                               : 0u;
            if (opcode == kAluRecipFf || opcode == kAluRecipSqrtFf) {
                helpers_used_ |= kHelperFlushInfinity;
            }
            return value;
        }
    }
    return op2_value(opcode, a, b);
}

bool Emitter::source_from_cube(const AluInstruction& instruction,
                               uint32_t index) const {
    const SourceFields fields = decode_source(instruction, index);
    if (fields.relative) {
        return false;
    }
    if (fields.selector < 128) {
        return cube_taint_.registers[fields.selector][fields.channel];
    }
    if (fields.selector == kSelectorPreviousVector) {
        return cube_taint_.previous_vector[fields.channel];
    }
    return fields.selector == kSelectorPreviousScalar &&
           cube_taint_.previous_scalar;
}

bool Emitter::cube_channel_tainted(uint32_t gpr, uint32_t channel) const {
    return gpr < 128 && channel < 4 && cube_taint_.registers[gpr][channel];
}

void Emitter::record_register_taint(const AluInstruction& instruction,
                                    bool derived) {
    if (((instruction.w1 >> 28) & 1u) != 0) {
        return;
    }
    pending_taint_.push_back({TaintTarget::Register,
                              (instruction.w1 >> 21) & 0x7Fu,
                              (instruction.w1 >> 29) & 3u, derived});
}

// A group reads the values from before it ran, so its taint lands afterwards.
void Emitter::commit_cube_taint() {
    for (const auto& write : pending_taint_) {
        switch (write.target) {
        case TaintTarget::Register:
            cube_taint_.registers[write.gpr][write.channel] = write.tainted;
            break;
        case TaintTarget::PreviousVector:
            cube_taint_.previous_vector[write.channel] = write.tainted;
            break;
        case TaintTarget::PreviousScalar:
            cube_taint_.previous_scalar = write.tainted;
            break;
        }
    }
    pending_taint_.clear();
}

// CUBE reads (z, z, x, y) and (y, x, z, z) across its four lanes, so the
// direction is rebuilt from lanes 0 and 1.
void Emitter::emit_cube(std::ostringstream& output, std::ostringstream& writes,
                        const std::vector<AluInstruction>& group,
                        const std::vector<uint32_t>& literals,
                        uint32_t group_id) {
    if (group.size() < 4) {
        fail("CUBE group without four lanes");
    }
    for (size_t lane = 0; lane < 4; ++lane) {
        if (!is_cube(group[lane]) || (group[lane].w1 >> 31) != 0 ||
            ((group[lane].w1 >> 5) & 3u) != 0) {
            fail("CUBE lane with another opcode or an output modifier");
        }
    }
    const std::string z = source(group[0], 0, literals);
    const std::string y = source(group[0], 1, literals);
    const std::string x = source(group[1], 1, literals);
    if (source(group[1], 0, literals) != z ||
        source(group[2], 0, literals) != x ||
        source(group[3], 0, literals) != y ||
        source(group[2], 1, literals) != z ||
        source(group[3], 1, literals) != z) {
        fail("CUBE operands not laid out as one vector");
    }
    helpers_used_ |= kHelperCubeLanes;
    ++cube_groups_;
    const std::string result = "cubeResult" + std::to_string(group_id);
    output << "  vec4 " << result << " = cubeLanes(vec3(" << x << ", " << y
           << ", " << z << "));\n";
    for (size_t lane = 0; lane < 4; ++lane) {
        if (((group[lane].w1 >> 4) & 1u) != 0) {
            writes << "  " << destination(group[lane]) << " = " << result
                   << "." << kChannel[lane] << ";\n";
            record_register_taint(group[lane], true);
        }
    }
    writes << "  PV = " << result << ";\n";
    for (uint32_t channel = 0; channel < 4; ++channel) {
        pending_taint_.push_back(
            {TaintTarget::PreviousVector, 0, channel, true});
    }
}

}  // namespace nwii::runtime::latte
