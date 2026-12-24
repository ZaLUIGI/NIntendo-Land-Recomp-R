#include "runtime/latte_shader_emitter.h"

#include <algorithm>

// Texture and buffer fetch clauses of the one-stage entry points.
namespace nwii::runtime::latte {
namespace {
constexpr uint32_t kBlockResourceFirst = 0x80;
constexpr uint32_t kBlockResourceLast = 0x8F;
constexpr uint32_t kFetchTypeNoIndexOffset = 2;
constexpr uint32_t kBlockElementBytes = 16;
constexpr uint32_t kMegaFetchCountSixteenBytes = 15;
constexpr uint32_t kFormat32x4 = 34;
constexpr uint32_t kFormat32x4Float = 35;
constexpr uint32_t kNumFormatInt = 1;
constexpr uint32_t kEndianNone = 0;
constexpr uint32_t kEndianSwap16 = 1;
constexpr uint32_t kEndianSwap32 = 2;
constexpr uint32_t kSelectLast = 3;
constexpr uint32_t kSelectConstantZero = 4;
constexpr uint32_t kSelectConstantOne = 5;

std::string int_index(const std::string& source, uint32_t channel) {
    return "floatBitsToInt(" + source + "." + kChannel[channel] + ")";
}
}  // namespace

std::vector<uint32_t> Emitter::block_ids() const {
    std::vector<uint32_t> ids = block_ids_;
    std::sort(ids.begin(), ids.end());
    return ids;
}

// One element of the stage's block buffer: where block `block` starts, plus
// a vec4 index into it.
std::string Emitter::block_vector(uint32_t block, const std::string& vector) {
    add_unique(block_ids_, block);
    return "v[block_base[" + std::to_string(block / 4) + "][" +
           std::to_string(block % 4) + "] + " + vector + "]";
}

// Blocks are uploaded as the guest stores them, in the GPU's own byte order.
std::string Emitter::block_word(uint32_t block, uint32_t vector,
                                uint32_t channel) {
    return block_vector(block, std::to_string(vector)) + "." +
           kChannel[channel];
}

void Emitter::emit_block_fetch(std::ostringstream& output, size_t offset,
                               uint32_t w0, uint32_t w1, uint32_t w2) {
    const uint32_t resource = (w0 >> 8) & 0xFFu;
    if (resource < kBlockResourceFirst || resource > kBlockResourceLast) {
        fail("vertex fetch of a non-block resource", stage_, offset, w0, w1);
    }
    if (((w0 >> 5) & 3u) != kFetchTypeNoIndexOffset) {
        fail("block fetch with an index offset", stage_, offset, w0, w1);
    }
    if (((w0 >> 23) & 1u) != 0 || ((w1 >> 7) & 1u) != 0) {
        fail("block fetch with a relative register", stage_, offset, w0, w1);
    }
    const bool mega_fetch = ((w2 >> 19) & 1u) != 0;
    if (mega_fetch && (w0 >> 26) != kMegaFetchCountSixteenBytes) {
        fail("block fetch size", stage_, offset, w0, w1);
    }
    if ((w2 & 0xFFFFu) % kBlockElementBytes != 0) {
        fail("block fetch offset", stage_, offset, w0, w1);
    }

    // With the constant-fields bit set the format comes from the buffer's
    // resource constants, which for a uniform block are four plain words.
    const bool constant_fields = ((w1 >> 21) & 1u) != 0;
    const uint32_t format = (w1 >> 22) & 0x3Fu;
    uint32_t endian = (w2 >> 16) & 3u;
    bool integer_format = false;
    if (constant_fields) {
        endian = kEndianNone;
    } else {
        integer_format = format == kFormat32x4;
        const bool plain_words =
            format == kFormat32x4Float ||
            (integer_format && ((w1 >> 28) & 3u) == kNumFormatInt);
        if (!plain_words) {
            fail("block fetch format", stage_, offset, w0, w1);
        }
    }
    for (uint32_t i = 0; i < 4; ++i) {
        const uint32_t select = (w1 >> (9 + i * 3)) & 7u;
        if (integer_format && (select == kSelectConstantZero ||
                               select == kSelectConstantOne)) {
            fail("block fetch constant in an integer format", stage_, offset,
                 w0, w1);
        }
    }

    std::string element = block_vector(
        resource - kBlockResourceFirst,
        int_index("R[" + std::to_string((w0 >> 16) & 0x7Fu) + "]",
                  (w0 >> 24) & kSelectLast) +
            " + " + std::to_string((w2 & 0xFFFFu) / kBlockElementBytes));
    if (endian == kEndianSwap32) {
        helpers_used_ |= kHelperByteSwap;
        element = "swap32(" + element + ")";
    } else if (endian == kEndianSwap16) {
        helpers_used_ |= kHelperByteSwap;
        element = "swap16(" + element + ")";
    } else if (endian != kEndianNone) {
        fail("block fetch byte order", stage_, offset, w0, w1);
    }
    computed_block_index_ = true;
    output << "  if (execActive) {\n";
    write_selected(output, "R[" + std::to_string(w1 & 0x7Fu) + "]", element,
                   (w1 >> 9) & 0xFFFu);
    output << "  }\n";
}

std::string sampler_variable(const LatteSamplerEntry& entry) {
    switch (entry.kind) {
    case LatteSamplerKind::DepthCompare2D:
        return "shadow" + std::to_string(entry.unit);
    case LatteSamplerKind::Cube: return "cube" + std::to_string(entry.unit);
    case LatteSamplerKind::CubeArray:
        return "cubeArray" + std::to_string(entry.unit);
    case LatteSamplerKind::Volume: return "volume" + std::to_string(entry.unit);
    case LatteSamplerKind::Array2D: return "layers" + std::to_string(entry.unit);
    default: return "tex" + std::to_string(entry.unit);
    }
}

const char* sampler_glsl_type(LatteSamplerKind kind) {
    switch (kind) {
    case LatteSamplerKind::DepthCompare2D: return "sampler2DShadow";
    case LatteSamplerKind::Cube: return "samplerCube";
    case LatteSamplerKind::CubeArray: return "samplerCubeArray";
    case LatteSamplerKind::Volume: return "sampler3D";
    case LatteSamplerKind::Array2D: return "sampler2DArray";
    default: return "sampler2D";
    }
}

// A flat texture leaves the third coordinate constant; an array counts it in
// whole layers.
LatteSamplerKind plain_sampler_kind(uint32_t w1, uint32_t select_z) {
    if (select_z >= 4) {
        return LatteSamplerKind::Plain2D;
    }
    const bool normalized = ((w1 >> 30) & 1u) != 0;
    return normalized ? LatteSamplerKind::Volume : LatteSamplerKind::Array2D;
}

std::string Emitter::sampler_name(uint32_t unit, LatteSamplerKind kind) {
    const LatteSamplerEntry entry{unit, kind};
    if (std::find(sampler_entries_.begin(), sampler_entries_.end(), entry) ==
        sampler_entries_.end()) {
        sampler_entries_.push_back(entry);
    }
    return sampler_variable(entry);
}

// The difference of a source value between neighbouring pixels of a quad,
// across or down.
std::string Emitter::gradient_fetch(size_t offset, uint32_t w0, uint32_t w1,
                                    uint32_t w2) const {
    if (!is_pixel()) {
        fail("gradient in a vertex shader", stage_, offset, w0, w1);
    }
    if (((w0 >> 23) & 1u) != 0 || ((w1 >> 7) & 1u) != 0) {
        fail("relative texture register", stage_, offset, w0, w1);
    }
    const std::string source =
        "R[" + std::to_string((w0 >> 16) & 0x7Fu) + "]";
    std::string components;
    for (uint32_t i = 0; i < 4; ++i) {
        components += (i != 0 ? ", " : "") +
                      selected(source, (w2 >> (20 + i * 3)) & 7u);
    }
    return std::string{(w0 & 0x1Fu) == kTexGetGradientsH ? "dFdxFine"
                                                         : "dFdyFine"} +
           "(vec4(" + components + "))";
}

std::string Emitter::stage_texture_fetch(size_t offset, uint32_t w0,
                                         uint32_t w1, uint32_t w2) {
    const uint32_t opcode = w0 & 0x1Fu;
    if (opcode == kTexGetGradientsH || opcode == kTexGetGradientsV) {
        return gradient_fetch(offset, w0, w1, w2);
    }
    const bool compare = opcode == kTexSampleCompare;
    if (opcode != kTexFetch4 && opcode != kTexSample &&
        opcode != kTexSampleLevel && opcode != kTexSampleLevelBias &&
        opcode != kTexSampleLevelZero && !compare) {
        fail("unsupported TEX opcode " + hex(opcode), stage_, offset, w0, w1);
    }
    check_sample_fields(offset, w0, w1, w2);

    const uint32_t unit = (w0 >> 8) & 0xFFu;
    const uint32_t gpr = (w0 >> 16) & 0x7Fu;
    const std::string source = "R[" + std::to_string(gpr) + "]";
    const uint32_t select_x = (w2 >> 20) & 7u;
    const uint32_t select_y = (w2 >> 23) & 7u;
    const uint32_t select_z = (w2 >> 26) & 7u;
    const uint32_t select_w = (w2 >> 29) & 7u;
    const std::array<bool, 3> derived{
        select_x < 4 && cube_channel_tainted(gpr, select_x),
        select_y < 4 && cube_channel_tainted(gpr, select_y),
        select_z < 4 && cube_channel_tainted(gpr, select_z)};
    if (derived[0] && derived[1] && derived[2]) {
        return cube_sample(offset, w0, w1, w2);
    }
    if (derived[0] || derived[1]) {
        fail("cube coordinate partly derived", stage_, offset, w0, w1);
    }

    const bool vertex = !is_pixel();
    const bool has_offset = (w2 & 0x3FFu) != 0;
    const std::string bias = lod_bias_text(w1 >> 21);
    const bool has_bias = bias != "0.0";
    const std::string uv = selected(source, select_x) + ", " +
                           selected(source, select_y);

    if (opcode == kTexFetch4) {
        if (has_offset) {
            fail("fetch4 with a texel offset", stage_, offset, w0, w1);
        }
        // The hardware returns the four texels in a different order than the
        // gather function.
        return "textureGather(" + sampler_name(unit, LatteSamplerKind::Plain2D) +
               ", vec2(" + uv + ")).zxyw";
    }
    if (compare) {
        for (uint32_t i = 0; i < 4; ++i) {
            const uint32_t select = (w1 >> (9 + i * 3)) & 7u;
            if (select >= 1 && select <= 3) {
                fail("depth compare result channel", stage_, offset, w0, w1);
            }
        }
    }
    if (vertex && (opcode == kTexSampleLevelBias || has_bias)) {
        fail("vertex texture sample with a bias", stage_, offset, w0, w1);
    }

    const bool explicit_level =
        vertex || opcode == kTexSampleLevel || opcode == kTexSampleLevelZero;
    std::string level;
    if (opcode == kTexSampleLevel) {
        level = source + ".w";
    } else if (explicit_level) {
        level = "0.0";
    }
    const LatteSamplerKind kind = compare ? LatteSamplerKind::DepthCompare2D
                                          : plain_sampler_kind(w1, select_z);
    if (kind == LatteSamplerKind::Volume && has_offset) {
        fail("volume sample with a texel offset", stage_, offset, w0, w1);
    }
    std::string coordinate = "vec2(" + uv + ")";
    if (kind != LatteSamplerKind::Plain2D) {
        coordinate = "vec3(" + uv + ", " +
                     selected(source, compare ? select_w : select_z) + ")";
    }
    const std::string sampler = sampler_name(unit, kind);
    std::string call = std::string{explicit_level ? "textureLod" : "texture"} +
                       (has_offset ? "Offset" : "") + "(" + sampler + ", " +
                       coordinate;
    if (explicit_level) {
        call += ", " + level;
    }
    if (has_offset) {
        call += texel_offset_text(w2, offset, w0, stage_);
    }
    if (opcode == kTexSampleLevelBias) {
        call += ", " + source + ".w" + (has_bias ? " + " + bias : "");
    } else if (has_bias && !explicit_level) {
        call += ", " + bias;
    }
    call += ")";
    return compare ? "vec4(" + call + ")" : call;
}

// Chooses the cube map that later samples of the unit read from its array.
void Emitter::emit_cube_index(std::ostringstream& output, size_t offset,
                              uint32_t w0, uint32_t w1, uint32_t w2) {
    check_sample_unit(offset, w0, w1, w2);
    const uint32_t unit = (w0 >> 8) & 0xFFu;
    cube_index_units_.insert(unit);
    output << "  if (execActive) { cubeIndex" << unit << " = "
           << selected("R[" + std::to_string((w0 >> 16) & 0x7Fu) + "]",
                       (w2 >> 20) & 7u)
           << "; }\n";
}

// The coordinate register holds what a CUBE produced, scaled to its face's
// two coordinates plus the face number; the direction is rebuilt from them.
std::string Emitter::cube_sample(size_t offset, uint32_t w0, uint32_t w1,
                                 uint32_t w2) {
    const uint32_t opcode = w0 & 0x1Fu;
    const bool known = opcode == kTexSample || opcode == kTexSampleLevel ||
                       opcode == kTexSampleLevelZero;
    if (!known || (w2 & 0x3FFu) != 0 || lod_bias_text(w1 >> 21) != "0.0") {
        fail("cube sample form", stage_, offset, w0, w1);
    }
    const bool vertex = !is_pixel();
    const std::string source =
        "R[" + std::to_string((w0 >> 16) & 0x7Fu) + "]";
    const uint32_t unit = (w0 >> 8) & 0xFFu;
    const bool array = cube_index_units_.contains(unit);
    std::string direction =
        "cubeDirection(" + selected(source, (w2 >> 20) & 7u) + ", " +
        selected(source, (w2 >> 23) & 7u) + ", " +
        selected(source, (w2 >> 26) & 7u) + ")";
    if (array) {
        direction = "vec4(" + direction + ", cubeIndex" + std::to_string(unit) +
                    ")";
    }
    helpers_used_ |= kHelperCubeDirection;
    ++cube_samples_;
    const std::string sampler = sampler_name(
        unit, array ? LatteSamplerKind::CubeArray : LatteSamplerKind::Cube);
    if (opcode == kTexSampleLevel) {
        return "textureLod(" + sampler + ", " + direction + ", " + source +
               ".w)";
    }
    if (opcode == kTexSampleLevelZero || vertex) {
        return "textureLod(" + sampler + ", " + direction + ", 0.0)";
    }
    return "texture(" + sampler + ", " + direction + ")";
}

void Emitter::finish() {
    if (per_stage_ && cube_groups_ != 0 && cube_samples_ == 0) {
        fail("cube result not tied to a sample");
    }
}

std::string Emitter::helper_functions() const {
    std::string text;
    for (const uint32_t unit : cube_index_units_) {
        text += "float cubeIndex" + std::to_string(unit) + " = 0.0;\n";
    }
    if ((helpers_used_ & kHelperByteSwap) != 0) {
        text +=
            "vec4 swap32(vec4 f) {\n"
            "  uvec4 bits = floatBitsToUint(f);\n"
            "  return uintBitsToFloat((bits << 24) | ((bits & 0xFF00u) << 8) | "
            "((bits >> 8) & 0xFF00u) | (bits >> 24));\n"
            "}\n"
            "vec4 swap16(vec4 f) {\n"
            "  uvec4 bits = floatBitsToUint(f);\n"
            "  return uintBitsToFloat(((bits << 8) & 0xFF00FF00u) | "
            "((bits >> 8) & 0x00FF00FFu));\n"
            "}\n";
    }
    if ((helpers_used_ & kHelperLegacyMultiply) != 0) {
        text +=
            "float mulLegacy(float a, float b) {\n"
            "  return (a == 0.0 || b == 0.0) ? 0.0 : a * b;\n"
            "}\n";
    }
    if ((helpers_used_ & kHelperFlushInfinity) != 0) {
        text +=
            "float flushInfinity(float r) {\n"
            "  return isinf(r) ? "
            "uintBitsToFloat(floatBitsToUint(r) & 0x80000000u) : r;\n"
            "}\n";
    }
    if ((helpers_used_ & kHelperCubeLanes) != 0) {
        text +=
            "vec4 cubeLanes(vec3 r) {\n"
            "  vec3 a = abs(r);\n"
            "  float face, s, t, major;\n"
            "  if (a.x > a.y && a.x > a.z) {\n"
            "    face = r.x >= 0.0 ? 0.0 : 1.0;\n"
            "    s = r.x >= 0.0 ? -r.z : r.z; t = -r.y; major = r.x;\n"
            "  } else if (a.y > a.x && a.y > a.z) {\n"
            "    face = r.y >= 0.0 ? 2.0 : 3.0;\n"
            "    s = r.x; t = r.y >= 0.0 ? r.z : -r.z; major = r.y;\n"
            "  } else {\n"
            "    face = r.z >= 0.0 ? 4.0 : 5.0;\n"
            "    s = r.z >= 0.0 ? r.x : -r.x; t = -r.y; major = r.z;\n"
            "  }\n"
            "  return vec4(t, s, 2.0 * major, face);\n"
            "}\n";
    }
    if ((helpers_used_ & kHelperCubeDirection) != 0) {
        text +=
            "vec3 cubeDirection(float s, float t, float face) {\n"
            "  float a = (s - 1.5) * 2.0;\n"
            "  float b = (t - 1.5) * 2.0;\n"
            "  switch (int(face)) {\n"
            "  case 0: return vec3(1.0, -b, -a);\n"
            "  case 1: return vec3(-1.0, -b, a);\n"
            "  case 2: return vec3(a, 1.0, b);\n"
            "  case 3: return vec3(a, -1.0, -b);\n"
            "  case 4: return vec3(a, -b, 1.0);\n"
            "  default: return vec3(-a, -b, -1.0);\n"
            "  }\n"
            "}\n";
    }
    return text;
}

}  // namespace nwii::runtime::latte
