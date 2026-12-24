#pragma once

// Vertex attributes: reading a fetch shader program and converting vertex
// stream bytes into the four register words the hardware fetch would leave.

#include "runtime/latte_shader.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <string>
#include <vector>

namespace nwii::runtime {

// SQ_DATA_FORMAT values a GX2 attribute format can produce.
inline constexpr uint32_t kVertexFormat8 = 0x01;
inline constexpr uint32_t kVertexFormat4x4 = 0x02;
inline constexpr uint32_t kVertexFormat16 = 0x05;
inline constexpr uint32_t kVertexFormat16Float = 0x06;
inline constexpr uint32_t kVertexFormat8x2 = 0x07;
inline constexpr uint32_t kVertexFormat32 = 0x0D;
inline constexpr uint32_t kVertexFormat32Float = 0x0E;
inline constexpr uint32_t kVertexFormat16x2 = 0x0F;
inline constexpr uint32_t kVertexFormat16x2Float = 0x10;
inline constexpr uint32_t kVertexFormat11_11_10Float = 0x16;
inline constexpr uint32_t kVertexFormat2_10_10_10 = 0x19;
inline constexpr uint32_t kVertexFormat8x4 = 0x1A;
inline constexpr uint32_t kVertexFormat32x2 = 0x1D;
inline constexpr uint32_t kVertexFormat32x2Float = 0x1E;
inline constexpr uint32_t kVertexFormat16x4 = 0x1F;
inline constexpr uint32_t kVertexFormat16x4Float = 0x20;
inline constexpr uint32_t kVertexFormat32x4 = 0x22;
inline constexpr uint32_t kVertexFormat32x4Float = 0x23;
inline constexpr uint32_t kVertexFormat32x3 = 0x2F;
inline constexpr uint32_t kVertexFormat32x3Float = 0x30;

// SQ_NUM_FORMAT, the field of a fetch instruction.
inline constexpr uint32_t kVertexNumNormalized = 0;
inline constexpr uint32_t kVertexNumInteger = 1;
inline constexpr uint32_t kVertexNumScaled = 2;

// SQ_ENDIAN, the byte order field of a fetch instruction.
inline constexpr uint32_t kVertexEndianNone = 0;
inline constexpr uint32_t kVertexEndianSwap16 = 1;
inline constexpr uint32_t kVertexEndianSwap32 = 2;

// Reads the attributes of a fetch shader program. `instance_divisors` are the
// two instance step rates the draw state holds, which an instance attribute
// may select. Throws LatteShaderError on a program it cannot read.
std::vector<LatteVertexInput>
parse_fetch_shader(std::span<const uint8_t> program,
                   std::array<uint32_t, 2> instance_divisors = {});

// Bytes one element of the data format occupies, 0 for a format that is not
// one of the GX2 attribute formats.
uint32_t vertex_element_size(uint32_t data_format);

// Element of the stream an attribute reads for a vertex of an instance.
uint32_t vertex_element_index(const LatteVertexInput& input,
                              uint32_t vertex_index, uint32_t instance_index);

// Converts `count` elements starting at `first_element` into four words each,
// appended to `words`. An element that lies past the end of the stream reads
// as zero. On failure `error` says why and `words` is left unchanged.
bool convert_vertex_attribute(const LatteVertexInput& input,
                              std::span<const uint8_t> stream, uint32_t stride,
                              uint32_t first_element, uint32_t count,
                              std::vector<uint32_t>& words,
                              std::string& error);

inline constexpr size_t kNoAttribute = static_cast<size_t>(-1);

struct VertexInputMatch {
    // For each input slot of the vertex stage, the index of the attribute
    // that feeds it, or kNoAttribute.
    std::vector<size_t> attribute_for_slot;
    std::vector<uint32_t> unfed_slots;
};

VertexInputMatch match_vertex_inputs(std::span<const LatteVertexSlot> slots,
                                     std::span<const LatteVertexInput> inputs);

}  // namespace nwii::runtime
