#include "runtime/gx2_vertex_fetch.h"
#include "test_support.h"

#include <bit>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

namespace {
using namespace nwii::runtime;

constexpr uint32_t kSelX = 0;
constexpr uint32_t kSelY = 1;
constexpr uint32_t kSelZ = 2;
constexpr uint32_t kSelW = 3;
constexpr uint32_t kSelZero = 4;
constexpr uint32_t kSelOne = 5;
constexpr uint32_t kCfVertexClause = 3;
constexpr uint32_t kCfReturn = 0x14;
constexpr uint32_t kClauseOffset = 16;

void put_word(std::vector<uint8_t>& bytes, size_t offset, uint32_t value) {
    for (int i = 0; i < 4; ++i) {
        bytes[offset + i] = static_cast<uint8_t>(value >> (8 * i));
    }
}

struct Attribute {
    uint32_t semantic = 0;
    uint32_t buffer = 0;
    uint32_t offset = 0;
    uint32_t format = kVertexFormat32x4Float;
    uint32_t num_format = kVertexNumScaled;
    bool is_signed = false;
    uint32_t endian = kVertexEndianNone;
    std::array<uint32_t, 4> select{kSelX, kSelY, kSelZ, kSelW};
    uint32_t fetch_type = 0;
    uint32_t step_select = 0;
};

// A fetch shader program with one clause holding the attributes.
std::vector<uint8_t> fetch_program(const std::vector<Attribute>& attributes) {
    std::vector<uint8_t> bytes(kClauseOffset + attributes.size() * 16);
    const uint32_t count = static_cast<uint32_t>(attributes.size()) - 1;
    put_word(bytes, 0, kClauseOffset / 8);
    put_word(bytes, 4,
             (kCfVertexClause << 23) | ((count & 7u) << 10) |
                 (((count >> 3) & 1u) << 19) | 0x80000000u);
    put_word(bytes, 8, 0);
    put_word(bytes, 12, (kCfReturn << 23) | 0x80000000u);
    for (size_t i = 0; i < attributes.size(); ++i) {
        const Attribute& a = attributes[i];
        const size_t at = kClauseOffset + i * 16;
        put_word(bytes, at,
                 1u | (a.fetch_type << 5) | ((0xA0u + a.buffer) << 8) |
                     (a.step_select << 24));
        put_word(bytes, at + 4,
                 a.semantic | (a.select[0] << 9) | (a.select[1] << 12) |
                     (a.select[2] << 15) | (a.select[3] << 18) |
                     (a.format << 22) | (a.num_format << 28) |
                     (static_cast<uint32_t>(a.is_signed) << 30));
        put_word(bytes, at + 8, a.offset | (a.endian << 16));
    }
    return bytes;
}

LatteVertexInput parsed(const Attribute& attribute) {
    return parse_fetch_shader(fetch_program({attribute})).front();
}

float as_float(uint32_t bits) { return std::bit_cast<float>(bits); }

// Converts one element and returns its four words.
std::array<uint32_t, 4> convert(const Attribute& attribute,
                                const std::vector<uint8_t>& element) {
    std::vector<uint32_t> words;
    std::string error;
    const bool ok = convert_vertex_attribute(
        parsed(attribute), element, static_cast<uint32_t>(element.size()), 0,
        1, words, error);
    test::require(ok && words.size() == 4, "the conversion succeeds");
    return {words[0], words[1], words[2], words[3]};
}

std::string convert_error(const Attribute& attribute,
                          const std::vector<uint8_t>& element) {
    std::vector<uint32_t> words;
    std::string error;
    test::require(!convert_vertex_attribute(parsed(attribute), element,
                                            static_cast<uint32_t>(
                                                element.size()),
                                            0, 1, words, error) &&
                      words.empty(),
                  "the conversion fails and adds nothing");
    return error;
}

bool near(float a, float b) { return std::fabs(a - b) < 1e-6f; }

void test_fetch_shader_attributes_are_read() {
    Attribute first;
    first.semantic = 3;
    first.buffer = 2;
    first.offset = 12;
    first.format = kVertexFormat16x2;
    first.num_format = kVertexNumNormalized;
    first.is_signed = true;
    first.endian = kVertexEndianSwap16;
    first.select = {kSelY, kSelX, kSelZero, kSelOne};
    Attribute second;
    second.semantic = 9;
    const auto inputs = parse_fetch_shader(fetch_program({first, second}));
    test::require(inputs.size() == 2, "both attributes are listed");
    const auto& a = inputs[0];
    test::require(a.semantic == 3 && a.buffer == 2 && a.offset == 12 &&
                      a.data_format == kVertexFormat16x2 &&
                      a.num_format == kVertexNumNormalized && a.is_signed &&
                      a.endian == kVertexEndianSwap16 &&
                      a.dst_sel == std::array<uint32_t, 4>{1, 0, 4, 5} &&
                      !a.per_instance,
                  "every field of the attribute is read");
    test::require(inputs[1].semantic == 9 &&
                      inputs[1].data_format == kVertexFormat32x4Float,
                  "the second attribute follows the first");
}

void test_clauses_beyond_sixteen_attributes_are_followed() {
    std::vector<Attribute> attributes(20);
    for (uint32_t i = 0; i < 20; ++i) {
        attributes[i].semantic = i;
    }
    auto program = fetch_program(attributes);
    // A second clause is not what this helper writes, so split by hand: the
    // first 16 stay, the others move to a second clause.
    std::vector<uint8_t> split(32 + 20 * 16);
    put_word(split, 0, 32 / 8);
    put_word(split, 4,
             (kCfVertexClause << 23) | (7u << 10) | (1u << 19));
    put_word(split, 8, (32 + 16 * 16) / 8);
    put_word(split, 12, (kCfVertexClause << 23) | (3u << 10));
    put_word(split, 16, 0);
    put_word(split, 20, (kCfReturn << 23));
    std::copy(program.begin() + kClauseOffset, program.end(),
              split.begin() + 32);
    const auto inputs = parse_fetch_shader(split);
    test::require(inputs.size() == 20 && inputs[19].semantic == 19,
                  "a second clause is read after the first");
}

void test_malformed_fetch_programs_fail_with_reasons() {
    const auto reason = [](std::vector<uint8_t> program) {
        try {
            parse_fetch_shader(program);
        } catch (const nwii::runtime::LatteShaderError& error) {
            return error.reason();
        }
        return std::string{};
    };
    test::require(reason(std::vector<uint8_t>(8)) == "truncated fetch shader",
                  "a tiny program is truncated");
    auto program = fetch_program({Attribute{}});
    program.resize(program.size() - 8);
    test::require(reason(program) == "truncated program",
                  "a clause past the end is truncated");
    Attribute unknown;
    unknown.format = 0x3F;
    test::require(reason(fetch_program({unknown})) ==
                      "unsupported vertex format 63",
                  "an unknown data format has its number in the reason");
    program = fetch_program({Attribute{}});
    put_word(program, kClauseOffset, 0x02);
    test::require(reason(program) == "unsupported fetch instruction 0x2",
                  "only the vertex fetch instruction is accepted");
    program = fetch_program({Attribute{}});
    put_word(program, kClauseOffset, 1u | (0x80u << 8));
    test::require(reason(program) == "invalid attribute resource",
                  "a resource below the attribute buffers is invalid");
    program = fetch_program({Attribute{}});
    put_word(program, 4, (0x0Au << 23));
    test::require(reason(program) == "unsupported fetch CF opcode 0xa",
                  "a control flow instruction other than a clause is refused");
}

void test_instance_attributes_step_by_their_rate() {
    Attribute per_vertex;
    Attribute instance;
    instance.fetch_type = 1;
    instance.step_select = 3;
    Attribute divided;
    divided.fetch_type = 1;
    divided.step_select = 2;
    const auto inputs =
        parse_fetch_shader(fetch_program({per_vertex, instance, divided}),
                           {5, 7});
    test::require(!inputs[0].per_instance && inputs[1].per_instance &&
                      inputs[1].step_rate == 1 && inputs[2].per_instance &&
                      inputs[2].step_rate == 7,
                  "an instance attribute takes its rate from the divisors");
    test::require(vertex_element_index(inputs[0], 9, 4) == 9 &&
                      vertex_element_index(inputs[1], 9, 4) == 4 &&
                      vertex_element_index(inputs[2], 9, 15) == 2,
                  "the element follows the vertex or the divided instance");
}

void test_float_formats_pass_through() {
    std::vector<uint8_t> element(16);
    const float values[4] = {1.5f, -2.0f, 0.25f, 8.0f};
    std::memcpy(element.data(), values, 16);
    auto words = convert(Attribute{}, element);
    test::require(as_float(words[0]) == 1.5f && as_float(words[1]) == -2.0f &&
                      as_float(words[2]) == 0.25f &&
                      as_float(words[3]) == 8.0f,
                  "32-bit floats are copied");

    Attribute three;
    three.format = kVertexFormat32x3Float;
    three.select = {kSelX, kSelY, kSelZ, kSelOne};
    words = convert(three, element);
    test::require(as_float(words[2]) == 0.25f && as_float(words[3]) == 1.0f,
                  "the one select supplies 1.0 after three floats");
    three.select = {kSelX, kSelY, kSelZ, kSelW};
    test::require(convert(three, element)[3] == 0,
                  "a component the format lacks reads as zero");

    Attribute half;
    half.format = kVertexFormat16x4Float;
    const uint16_t halves[4] = {0x3C00, 0xC000, 0x3555, 0x7C00};
    std::vector<uint8_t> half_element(8);
    std::memcpy(half_element.data(), halves, 8);
    words = convert(half, half_element);
    test::require(as_float(words[0]) == 1.0f && as_float(words[1]) == -2.0f &&
                      near(as_float(words[2]), 0.333251953f) &&
                      std::isinf(as_float(words[3])),
                  "half floats widen exactly");
    const uint16_t denormal[1] = {0x0001};
    Attribute single_half;
    single_half.format = kVertexFormat16Float;
    std::vector<uint8_t> one(2);
    std::memcpy(one.data(), denormal, 2);
    test::require(as_float(convert(single_half, one)[0]) ==
                      std::ldexp(1.0f, -24),
                  "the smallest half denormal widens");
}

void test_packed_float_format_has_small_floats() {
    Attribute packed;
    packed.format = kVertexFormat11_11_10Float;
    // x = 1.0 (exp 15, mantissa 0, 6 bits), y = 2.0 (exp 16), z = 0.5 (exp 14,
    // 5 mantissa bits).
    const uint32_t value = (15u << 6) | ((16u << 6) << 11) |
                           ((14u << 5) << 22);
    std::vector<uint8_t> element(4);
    std::memcpy(element.data(), &value, 4);
    const auto words = convert(packed, element);
    test::require(as_float(words[0]) == 1.0f && as_float(words[1]) == 2.0f &&
                      as_float(words[2]) == 0.5f,
                  "11-11-10 floats are read from the low bits up");
}

void test_eight_bit_formats() {
    Attribute attribute;
    attribute.format = kVertexFormat8x4;
    const std::vector<uint8_t> bytes{0xFF, 0x80, 0x00, 0x7F};

    attribute.num_format = kVertexNumNormalized;
    auto words = convert(attribute, bytes);
    test::require(as_float(words[0]) == 1.0f &&
                      near(as_float(words[1]), 128.0f / 255.0f) &&
                      as_float(words[2]) == 0.0f,
                  "unsigned normalised divides by 255");
    attribute.is_signed = true;
    words = convert(attribute, bytes);
    test::require(near(as_float(words[0]), -1.0f / 127.0f) &&
                      as_float(words[1]) == -1.0f &&
                      as_float(words[3]) == 1.0f,
                  "signed normalised divides by 127 and stops at -1");

    attribute.is_signed = false;
    attribute.num_format = kVertexNumInteger;
    words = convert(attribute, bytes);
    test::require(words[0] == 0xFF && words[1] == 0x80 && words[3] == 0x7F,
                  "unsigned integers are zero extended");
    attribute.is_signed = true;
    words = convert(attribute, bytes);
    test::require(words[0] == 0xFFFFFFFFu && words[1] == 0xFFFFFF80u &&
                      words[3] == 0x7F,
                  "signed integers are sign extended");

    attribute.is_signed = false;
    attribute.num_format = kVertexNumScaled;
    words = convert(attribute, bytes);
    test::require(as_float(words[0]) == 255.0f && as_float(words[1]) == 128.0f,
                  "unsigned scaled keeps the integer value");
    attribute.is_signed = true;
    words = convert(attribute, bytes);
    test::require(as_float(words[0]) == -1.0f && as_float(words[1]) == -128.0f,
                  "signed scaled keeps the signed value");
}

void test_narrow_formats_have_fewer_components() {
    Attribute one;
    one.format = kVertexFormat8;
    one.num_format = kVertexNumNormalized;
    one.select = {kSelX, kSelZero, kSelZero, kSelOne};
    auto words = convert(one, {0x33});
    test::require(near(as_float(words[0]), 0.2f) && words[1] == 0 &&
                      as_float(words[3]) == 1.0f,
                  "one component with constant selects");

    Attribute two;
    two.format = kVertexFormat8x2;
    two.num_format = kVertexNumInteger;
    two.select = {kSelY, kSelX, kSelOne, kSelZero};
    words = convert(two, {7, 9});
    test::require(words[0] == 9 && words[1] == 7 && words[2] == 1 &&
                      words[3] == 0,
                  "a constant one is the integer 1 in an integer format");

    Attribute nibbles;
    nibbles.format = kVertexFormat4x4;
    nibbles.num_format = kVertexNumInteger;
    words = convert(nibbles, {0xA5});
    test::require(words[0] == 0x5 && words[1] == 0xA,
                  "the first component is the low nibble");
}

void test_sixteen_bit_formats() {
    const std::vector<uint8_t> element{0x00, 0x80, 0xFF, 0x7F,
                                       0x01, 0x00, 0xFF, 0xFF};
    Attribute attribute;
    attribute.format = kVertexFormat16x4;
    attribute.num_format = kVertexNumNormalized;
    auto words = convert(attribute, element);
    test::require(near(as_float(words[0]), 32768.0f / 65535.0f) &&
                      near(as_float(words[3]), 1.0f),
                  "unsigned 16-bit normalises by 65535");
    attribute.is_signed = true;
    words = convert(attribute, element);
    test::require(as_float(words[0]) == -1.0f && as_float(words[1]) == 1.0f &&
                      near(as_float(words[2]), 1.0f / 32767.0f),
                  "signed 16-bit normalises by 32767");
    attribute.num_format = kVertexNumInteger;
    words = convert(attribute, element);
    test::require(words[0] == 0xFFFF8000u && words[3] == 0xFFFFFFFFu,
                  "signed 16-bit integers are sign extended");
    attribute.is_signed = false;
    attribute.num_format = kVertexNumScaled;
    attribute.format = kVertexFormat16x2;
    words = convert(attribute, element);
    test::require(as_float(words[0]) == 32768.0f &&
                      as_float(words[1]) == 32767.0f,
                  "16-bit pairs convert their first two halves");
    Attribute single;
    single.format = kVertexFormat16;
    single.num_format = kVertexNumInteger;
    test::require(convert(single, element)[0] == 0x8000,
                  "a single 16-bit value");
}

void test_thirty_two_bit_integer_formats() {
    std::vector<uint8_t> element(16);
    const uint32_t values[4] = {0xFFFFFFFFu, 0x80000000u, 5, 0};
    std::memcpy(element.data(), values, 16);
    Attribute attribute;
    attribute.format = kVertexFormat32x4;
    attribute.num_format = kVertexNumInteger;
    auto words = convert(attribute, element);
    test::require(words[0] == 0xFFFFFFFFu && words[2] == 5,
                  "32-bit integers are copied");
    attribute.num_format = kVertexNumNormalized;
    words = convert(attribute, element);
    test::require(as_float(words[0]) == 1.0f &&
                      near(as_float(words[1]), 0.5f),
                  "unsigned 32-bit normalises by 2^32-1");
    attribute.is_signed = true;
    attribute.num_format = kVertexNumScaled;
    words = convert(attribute, element);
    test::require(as_float(words[0]) == -1.0f &&
                      as_float(words[1]) == -2147483648.0f,
                  "signed 32-bit scaled is the signed value");
    Attribute three;
    three.format = kVertexFormat32x3;
    three.num_format = kVertexNumInteger;
    three.select = {kSelZ, kSelY, kSelX, kSelW};
    words = convert(three, element);
    test::require(words[0] == 5 && words[2] == 0xFFFFFFFFu && words[3] == 0,
                  "three 32-bit integers with a swizzle");
    Attribute two;
    two.format = kVertexFormat32x2;
    two.num_format = kVertexNumInteger;
    test::require(convert(two, element)[1] == 0x80000000u,
                  "two 32-bit integers");
    Attribute one;
    one.format = kVertexFormat32;
    one.num_format = kVertexNumInteger;
    test::require(convert(one, element)[0] == 0xFFFFFFFFu,
                  "one 32-bit integer");
}

void test_ten_bit_packed_format() {
    // x = 1023, y = 512, z = 1, w = 3.
    const uint32_t value = 1023u | (512u << 10) | (1u << 20) | (3u << 30);
    std::vector<uint8_t> element(4);
    std::memcpy(element.data(), &value, 4);
    Attribute attribute;
    attribute.format = kVertexFormat2_10_10_10;
    attribute.num_format = kVertexNumNormalized;
    auto words = convert(attribute, element);
    test::require(as_float(words[0]) == 1.0f &&
                      near(as_float(words[1]), 512.0f / 1023.0f) &&
                      near(as_float(words[2]), 1.0f / 1023.0f) &&
                      as_float(words[3]) == 1.0f,
                  "unsigned 10-10-10-2 normalises each field by its width");
    attribute.is_signed = true;
    words = convert(attribute, element);
    test::require(as_float(words[0]) == -1.0f * (1.0f / 511.0f) &&
                      as_float(words[1]) == -1.0f &&
                      near(as_float(words[2]), 1.0f / 511.0f) &&
                      as_float(words[3]) == -1.0f,
                  "signed 10-10-10-2 sign extends each field");
    attribute.is_signed = false;
    attribute.num_format = kVertexNumInteger;
    words = convert(attribute, element);
    test::require(words[0] == 1023 && words[1] == 512 && words[2] == 1 &&
                      words[3] == 3,
                  "integer 10-10-10-2 keeps the fields");
}

void test_byte_order_applies_to_the_raw_element() {
    const std::vector<uint8_t> big_endian_float{0x3F, 0x80, 0x00, 0x00};
    Attribute attribute;
    attribute.format = kVertexFormat32Float;
    attribute.endian = kVertexEndianSwap32;
    test::require(as_float(convert(attribute, big_endian_float)[0]) == 1.0f,
                  "swapping each word reads a big-endian float");
    attribute.endian = kVertexEndianNone;
    test::require(convert(attribute, big_endian_float)[0] == 0x0000803Fu,
                  "no swap reads the bytes as they are");

    Attribute halves;
    halves.format = kVertexFormat16x2;
    halves.num_format = kVertexNumInteger;
    halves.endian = kVertexEndianSwap16;
    auto words = convert(halves, {0x12, 0x34, 0x56, 0x78});
    test::require(words[0] == 0x1234 && words[1] == 0x5678,
                  "swapping halves reads each half big-endian");

    Attribute bytes;
    bytes.format = kVertexFormat8x4;
    bytes.num_format = kVertexNumInteger;
    bytes.endian = kVertexEndianSwap32;
    words = convert(bytes, {1, 2, 3, 4});
    test::require(words[0] == 4 && words[1] == 3 && words[2] == 2 &&
                      words[3] == 1,
                  "a word swap reverses the four bytes of a packed colour");

    Attribute wide;
    wide.format = kVertexFormat32x2;
    wide.num_format = kVertexNumInteger;
    wide.endian = kVertexEndianSwap32;
    words = convert(wide, {0, 0, 0, 1, 0, 0, 0, 2});
    test::require(words[0] == 1 && words[1] == 2,
                  "each word of a wide element is swapped on its own");

    Attribute mismatch;
    mismatch.format = kVertexFormat8;
    mismatch.endian = kVertexEndianSwap32;
    test::require(convert_error(mismatch, {1}) ==
                      "vertex byte order does not fit the element",
                  "a word swap of a one byte element is refused");
    mismatch.endian = 3;
    test::require(convert_error(mismatch, {1}) ==
                      "vertex byte order does not fit the element",
                  "an unknown byte order is refused");
}

void test_runs_of_vertices_use_stride_and_offset() {
    Attribute attribute;
    attribute.format = kVertexFormat16;
    attribute.num_format = kVertexNumInteger;
    attribute.offset = 2;
    std::vector<uint8_t> stream(12, 0);
    for (uint32_t vertex = 0; vertex < 3; ++vertex) {
        stream[vertex * 4 + 2] = static_cast<uint8_t>(10 + vertex);
    }
    std::vector<uint32_t> words;
    std::string error;
    test::require(convert_vertex_attribute(parsed(attribute), stream, 4, 1, 4,
                                           words, error) &&
                      words.size() == 16,
                  "four elements give sixteen words");
    test::require(words[0] == 11 && words[4] == 12 && words[8] == 0 &&
                      words[12] == 0,
                  "the run starts at its first element and a read past the "
                  "stream is zero");
    test::require(convert_vertex_attribute(parsed(attribute), stream, 4, 0, 1,
                                           words, error) &&
                      words.size() == 20 && words[16] == 10,
                  "words are appended to what is there");
}

void test_unknown_formats_and_number_formats_are_refused() {
    LatteVertexInput input;
    input.data_format = 0x1B;
    std::vector<uint32_t> words;
    std::string error;
    test::require(!convert_vertex_attribute(input, std::vector<uint8_t>(16), 16,
                                            0, 1, words, error) &&
                      error == "unsupported vertex format 27",
                  "a data format that is not an attribute format is refused");
    input.data_format = kVertexFormat8;
    input.num_format = 3;
    test::require(!convert_vertex_attribute(input, std::vector<uint8_t>(16), 16,
                                            0, 1, words, error) &&
                      error == "unsupported vertex number format 3",
                  "a fourth number format is refused");
    test::require(vertex_element_size(kVertexFormat32x3Float) == 12 &&
                      vertex_element_size(kVertexFormat2_10_10_10) == 4 &&
                      vertex_element_size(0x1B) == 0,
                  "element sizes come from the format");
}

void test_slots_match_attributes_by_semantic() {
    Attribute a;
    a.semantic = 4;
    Attribute b;
    b.semantic = 7;
    const auto inputs = parse_fetch_shader(fetch_program({a, b}));
    const std::vector<LatteVertexSlot> slots{{0, 7}, {1, 5}, {2, 4}};
    const auto match = match_vertex_inputs(slots, inputs);
    test::require(match.attribute_for_slot ==
                      std::vector<size_t>{1, kNoAttribute, 0},
                  "each slot finds the attribute with its semantic id");
    test::require(match.unfed_slots == std::vector<uint32_t>{1},
                  "the slot no attribute feeds is reported");
}
}  // namespace

int main() {
    test_fetch_shader_attributes_are_read();
    test_clauses_beyond_sixteen_attributes_are_followed();
    test_malformed_fetch_programs_fail_with_reasons();
    test_instance_attributes_step_by_their_rate();
    test_float_formats_pass_through();
    test_packed_float_format_has_small_floats();
    test_eight_bit_formats();
    test_narrow_formats_have_fewer_components();
    test_sixteen_bit_formats();
    test_thirty_two_bit_integer_formats();
    test_ten_bit_packed_format();
    test_byte_order_applies_to_the_raw_element();
    test_runs_of_vertices_use_stride_and_offset();
    test_unknown_formats_and_number_formats_are_refused();
    test_slots_match_attributes_by_semantic();
    return 0;
}
