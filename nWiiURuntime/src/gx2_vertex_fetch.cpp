#include "runtime/gx2_vertex_fetch.h"

#include "runtime/latte_shader_emitter.h"

#include <algorithm>
#include <bit>
#include <cmath>
#include <cstring>

namespace nwii::runtime {
namespace {
using latte::fail;
using latte::hex;
using latte::word;

constexpr uint32_t kCfVertexClause = 0x03;
constexpr uint32_t kCfReturn = 0x14;
constexpr uint32_t kFetchInstructionVertex = 0x01;
constexpr uint32_t kFetchTypeVertex = 0;
constexpr uint32_t kFetchTypeInstance = 1;
constexpr uint32_t kFirstAttributeBuffer = 0xA0;
constexpr uint32_t kClauseInstructionBytes = 16;
constexpr uint32_t kCfInstructionBytes = 8;
constexpr uint32_t kSelectConstantOne = 5;
constexpr uint32_t kStepSelectDivisor0 = 1;
constexpr uint32_t kStepSelectDivisor1 = 2;
constexpr uint32_t kNumFormatsKnown = 3;
constexpr uint32_t kFloatOne = 0x3F800000u;

// Component widths from the lowest bit up, as the format names list them from
// the highest.
struct FormatLayout {
    uint32_t format;
    uint32_t count;
    std::array<uint32_t, 4> bits;
    uint32_t bytes;
    bool is_float;
};

constexpr std::array<FormatLayout, 20> kFormats{{
    {kVertexFormat8, 1, {8, 0, 0, 0}, 1, false},
    {kVertexFormat4x4, 2, {4, 4, 0, 0}, 1, false},
    {kVertexFormat16, 1, {16, 0, 0, 0}, 2, false},
    {kVertexFormat16Float, 1, {16, 0, 0, 0}, 2, true},
    {kVertexFormat8x2, 2, {8, 8, 0, 0}, 2, false},
    {kVertexFormat32, 1, {32, 0, 0, 0}, 4, false},
    {kVertexFormat32Float, 1, {32, 0, 0, 0}, 4, true},
    {kVertexFormat16x2, 2, {16, 16, 0, 0}, 4, false},
    {kVertexFormat16x2Float, 2, {16, 16, 0, 0}, 4, true},
    {kVertexFormat11_11_10Float, 3, {11, 11, 10, 0}, 4, true},
    {kVertexFormat2_10_10_10, 4, {10, 10, 10, 2}, 4, false},
    {kVertexFormat8x4, 4, {8, 8, 8, 8}, 4, false},
    {kVertexFormat32x2, 2, {32, 32, 0, 0}, 8, false},
    {kVertexFormat32x2Float, 2, {32, 32, 0, 0}, 8, true},
    {kVertexFormat16x4, 4, {16, 16, 16, 16}, 8, false},
    {kVertexFormat16x4Float, 4, {16, 16, 16, 16}, 8, true},
    {kVertexFormat32x4, 4, {32, 32, 32, 32}, 16, false},
    {kVertexFormat32x4Float, 4, {32, 32, 32, 32}, 16, true},
    {kVertexFormat32x3, 3, {32, 32, 32, 0}, 12, false},
    {kVertexFormat32x3Float, 3, {32, 32, 32, 0}, 12, true},
}};

const FormatLayout* find_format(uint32_t format) {
    for (const auto& layout : kFormats) {
        if (layout.format == format) {
            return &layout;
        }
    }
    return nullptr;
}

uint32_t step_rate_of(uint32_t step_select,
                      const std::array<uint32_t, 2>& divisors) {
    uint32_t rate = 1;
    if (step_select == kStepSelectDivisor0) {
        rate = divisors[0];
    } else if (step_select == kStepSelectDivisor1) {
        rate = divisors[1];
    }
    return rate == 0 ? 1 : rate;
}

LatteVertexInput parse_attribute(std::span<const uint8_t> program,
                                 size_t offset,
                                 const std::array<uint32_t, 2>& divisors) {
    const uint32_t w0 = word(program, offset, "fetch");
    const uint32_t w1 = word(program, offset + 4, "fetch");
    const uint32_t w2 = word(program, offset + 8, "fetch");
    if ((w0 & 0x1Fu) != kFetchInstructionVertex) {
        fail("unsupported fetch instruction " + hex(w0 & 0x1Fu), "fetch",
             offset, w0, w1);
    }
    const uint32_t resource = (w0 >> 8) & 0xFFu;
    if (resource < kFirstAttributeBuffer) {
        fail("invalid attribute resource");
    }
    const uint32_t fetch_type = (w0 >> 5) & 3u;
    if (fetch_type != kFetchTypeVertex && fetch_type != kFetchTypeInstance) {
        fail("unsupported fetch type " + hex(fetch_type), "fetch", offset, w0,
             w1);
    }
    const uint32_t data_format = (w1 >> 22) & 0x3Fu;
    if (find_format(data_format) == nullptr) {
        fail("unsupported vertex format " + std::to_string(data_format));
    }
    LatteVertexInput input;
    input.semantic = w1 & 0xFFu;
    input.buffer = resource - kFirstAttributeBuffer;
    input.offset = w2 & 0xFFFFu;
    input.data_format = data_format;
    input.num_format = (w1 >> 28) & 3u;
    input.is_signed = ((w1 >> 30) & 1u) != 0;
    input.dst_sel = {(w1 >> 9) & 7u, (w1 >> 12) & 7u, (w1 >> 15) & 7u,
                     (w1 >> 18) & 7u};
    input.endian = (w2 >> 16) & 3u;
    input.per_instance = fetch_type == kFetchTypeInstance;
    if (input.per_instance) {
        input.step_rate = step_rate_of((w0 >> 24) & 3u, divisors);
    }
    return input;
}

// `bit` counts from the lowest bit of the element; at most 32 bits are read.
uint32_t read_bits(std::span<const uint8_t> bytes, uint32_t bit,
                   uint32_t width) {
    uint64_t value = 0;
    for (uint32_t i = 0; i < 5 && bit / 8 + i < bytes.size(); ++i) {
        value |= static_cast<uint64_t>(bytes[bit / 8 + i]) << (8 * i);
    }
    value >>= bit % 8;
    return static_cast<uint32_t>(width == 32 ? value & 0xFFFFFFFFu
                                             : value & ((1u << width) - 1u));
}

int32_t sign_extend(uint32_t value, uint32_t width) {
    if (width >= 32) {
        return static_cast<int32_t>(value);
    }
    const uint32_t sign = 1u << (width - 1);
    return static_cast<int32_t>((value ^ sign) - sign);
}

float half_to_float(uint32_t half) {
    const uint32_t sign = (half >> 15) & 1u;
    const uint32_t exponent = (half >> 10) & 0x1Fu;
    const uint32_t mantissa = half & 0x3FFu;
    float magnitude;
    if (exponent == 0) {
        magnitude = std::ldexp(static_cast<float>(mantissa), -24);
    } else if (exponent == 31) {
        magnitude = mantissa == 0 ? INFINITY : NAN;
    } else {
        magnitude =
            std::ldexp(static_cast<float>(mantissa | 0x400u), exponent - 25);
    }
    return sign != 0 ? -magnitude : magnitude;
}

// The unsigned small floats of the packed 11-11-10 format: five exponent bits
// and the rest mantissa.
float small_float(uint32_t value, uint32_t width) {
    const uint32_t mantissa_bits = width - 5;
    const uint32_t exponent = value >> mantissa_bits;
    const uint32_t mantissa = value & ((1u << mantissa_bits) - 1u);
    if (exponent == 0) {
        return std::ldexp(static_cast<float>(mantissa),
                          -14 - static_cast<int>(mantissa_bits));
    }
    if (exponent == 31) {
        return mantissa == 0 ? INFINITY : NAN;
    }
    return std::ldexp(
        static_cast<float>(mantissa | (1u << mantissa_bits)),
        static_cast<int>(exponent) - 15 - static_cast<int>(mantissa_bits));
}

uint32_t float_component(uint32_t raw, uint32_t width) {
    if (width == 32) {
        return raw;
    }
    return std::bit_cast<uint32_t>(width == 16 ? half_to_float(raw)
                                               : small_float(raw, width));
}

uint32_t integer_component(uint32_t raw, uint32_t width, uint32_t num_format,
                           bool is_signed) {
    const int32_t signed_value = sign_extend(raw, width);
    if (num_format == kVertexNumInteger) {
        return is_signed ? static_cast<uint32_t>(signed_value) : raw;
    }
    if (num_format == kVertexNumScaled) {
        return std::bit_cast<uint32_t>(
            is_signed ? static_cast<float>(signed_value)
                      : static_cast<float>(raw));
    }
    if (is_signed) {
        const double top = std::ldexp(1.0, static_cast<int>(width) - 1) - 1.0;
        return std::bit_cast<uint32_t>(
            static_cast<float>(std::max(signed_value / top, -1.0)));
    }
    const double top = std::ldexp(1.0, static_cast<int>(width)) - 1.0;
    return std::bit_cast<uint32_t>(static_cast<float>(raw / top));
}

// Bytes the byte order field reverses together; 1 leaves the element alone.
size_t swap_group(uint32_t endian) {
    return endian == kVertexEndianSwap16 ? 2
           : endian == kVertexEndianSwap32 ? 4
                                           : 1;
}

bool byte_order_fits(const FormatLayout& layout, uint32_t endian) {
    return endian <= kVertexEndianSwap32 &&
           layout.bytes % swap_group(endian) == 0;
}

// The element with the byte order field applied: each aligned group of
// bytes reversed.
void swap_element(std::span<uint8_t> bytes, uint32_t endian) {
    const size_t group = swap_group(endian);
    for (size_t first = 0; first + group <= bytes.size(); first += group) {
        std::reverse(bytes.begin() + first, bytes.begin() + first + group);
    }
}

std::array<uint32_t, 4> convert_element(const FormatLayout& layout,
                                        const LatteVertexInput& input,
                                        std::span<const uint8_t> element) {
    std::array<uint32_t, 4> components{};
    uint32_t bit = 0;
    for (uint32_t i = 0; i < layout.count; ++i) {
        const uint32_t width = layout.bits[i];
        const uint32_t raw = read_bits(element, bit, width);
        components[i] =
            layout.is_float
                ? float_component(raw, width)
                : integer_component(raw, width, input.num_format,
                                    input.is_signed);
        bit += width;
    }
    const uint32_t one =
        input.num_format == kVertexNumInteger && !layout.is_float
            ? 1u
            : kFloatOne;
    std::array<uint32_t, 4> result{};
    for (uint32_t i = 0; i < 4; ++i) {
        const uint32_t select = input.dst_sel[i];
        if (select < 4) {
            result[i] = components[select];
        } else if (select == kSelectConstantOne) {
            result[i] = one;
        }
    }
    return result;
}
}  // namespace

std::vector<LatteVertexInput>
parse_fetch_shader(std::span<const uint8_t> program,
                   std::array<uint32_t, 2> instance_divisors) {
    if (program.size() < 16) {
        fail("truncated fetch shader");
    }
    std::vector<LatteVertexInput> inputs;
    for (size_t cf_offset = 0;; cf_offset += kCfInstructionBytes) {
        const uint32_t address = word(program, cf_offset, "fetch");
        const uint32_t cf = word(program, cf_offset + 4, "fetch");
        const uint32_t opcode = (cf >> 23) & 0x7Fu;
        if (opcode == kCfReturn && !inputs.empty()) {
            break;
        }
        if (opcode != kCfVertexClause) {
            fail("unsupported fetch CF opcode " + hex(opcode), "fetch",
                 cf_offset, address, cf);
        }
        const uint32_t count =
            ((cf >> 10) & 7u) + (((cf >> 19) & 1u) << 3) + 1;
        for (uint32_t i = 0; i < count; ++i) {
            const size_t offset =
                static_cast<size_t>(address) * 8 + i * kClauseInstructionBytes;
            inputs.push_back(
                parse_attribute(program, offset, instance_divisors));
        }
    }
    return inputs;
}

uint32_t vertex_element_size(uint32_t data_format) {
    const FormatLayout* layout = find_format(data_format);
    return layout == nullptr ? 0 : layout->bytes;
}

uint32_t vertex_element_index(const LatteVertexInput& input,
                              uint32_t vertex_index, uint32_t instance_index) {
    return input.per_instance ? instance_index / input.step_rate
                              : vertex_index;
}

bool convert_vertex_attribute(const LatteVertexInput& input,
                              std::span<const uint8_t> stream, uint32_t stride,
                              uint32_t first_element, uint32_t count,
                              std::vector<uint32_t>& words,
                              std::string& error) {
    const FormatLayout* layout = find_format(input.data_format);
    if (layout == nullptr) {
        error = "unsupported vertex format " + std::to_string(input.data_format);
        return false;
    }
    if (input.num_format >= kNumFormatsKnown && !layout->is_float) {
        error = "unsupported vertex number format " +
                std::to_string(input.num_format);
        return false;
    }
    if (!byte_order_fits(*layout, input.endian)) {
        error = "vertex byte order does not fit the element";
        return false;
    }
    words.reserve(words.size() + static_cast<size_t>(count) * 4);
    for (uint32_t i = 0; i < count; ++i) {
        const uint64_t start =
            static_cast<uint64_t>(first_element + i) * stride + input.offset;
        std::array<uint8_t, 16> element{};
        if (start + layout->bytes <= stream.size()) {
            std::memcpy(element.data(), stream.data() + start, layout->bytes);
        }
        const std::span<uint8_t> bytes(element.data(), layout->bytes);
        swap_element(bytes, input.endian);
        const auto result = convert_element(*layout, input, bytes);
        words.insert(words.end(), result.begin(), result.end());
    }
    return true;
}

VertexInputMatch match_vertex_inputs(std::span<const LatteVertexSlot> slots,
                                     std::span<const LatteVertexInput> inputs) {
    VertexInputMatch match;
    for (const auto& slot : slots) {
        size_t found = kNoAttribute;
        for (size_t i = 0; i < inputs.size(); ++i) {
            if (inputs[i].semantic == slot.semantic) {
                found = i;
                break;
            }
        }
        match.attribute_for_slot.push_back(found);
        if (found == kNoAttribute) {
            match.unfed_slots.push_back(slot.slot);
        }
    }
    return match;
}

}  // namespace nwii::runtime
