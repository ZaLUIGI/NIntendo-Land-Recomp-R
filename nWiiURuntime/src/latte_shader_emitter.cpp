#include "runtime/latte_shader_emitter.h"

#include <algorithm>
#include <iomanip>

namespace nwii::runtime::latte {

uint32_t word(std::span<const uint8_t> bytes, size_t offset,
              const char* stage) {
    if (offset > bytes.size() || bytes.size() - offset < 4) {
        throw LatteShaderError("truncated program",
                               std::string{stage} + " byte " +
                                   std::to_string(offset));
    }
    return static_cast<uint32_t>(bytes[offset]) |
           (static_cast<uint32_t>(bytes[offset + 1]) << 8) |
           (static_cast<uint32_t>(bytes[offset + 2]) << 16) |
           (static_cast<uint32_t>(bytes[offset + 3]) << 24);
}

std::string hex(uint32_t value) {
    std::ostringstream text;
    text << "0x" << std::hex << value;
    return text.str();
}

void fail(const std::string& reason) { throw LatteShaderError(reason, {}); }

void fail(const std::string& reason, const char* stage, size_t offset,
          uint32_t first, uint32_t second) {
    std::ostringstream where;
    where << stage << " byte 0x" << std::hex << offset << " raw=0x"
          << std::setw(8) << std::setfill('0') << first << ":0x"
          << std::setw(8) << second;
    throw LatteShaderError(reason, where.str());
}

std::string selected(const std::string& value, uint32_t selection) {
    if (selection < 4) {
        return value + "." + kChannel[selection];
    }
    if (selection == 4 || selection == 7) {
        return "0.0";
    }
    if (selection == 5) {
        return "1.0";
    }
    fail("unsupported component selection " + std::to_string(selection));
}

namespace {
constexpr uint32_t kCfNop = 0x00;
constexpr uint32_t kCfTex = 0x01;
constexpr uint32_t kCfLoopEnd = 0x05;
constexpr uint32_t kCfLoopStartDx10 = 0x06;
constexpr uint32_t kCfLoopStartNoAl = 0x07;
constexpr uint32_t kCfLoopBreak = 0x09;
constexpr uint32_t kCfJump = 0x0A;
constexpr uint32_t kCfPush = 0x0B;
constexpr uint32_t kCfPushElse = 0x0C;
constexpr uint32_t kCfElse = 0x0D;
constexpr uint32_t kCfPop = 0x0E;
constexpr uint32_t kCfCallFs = 0x13;
constexpr uint32_t kCfReturn = 0x14;
constexpr uint32_t kCfWaitAck = 0x19;
constexpr uint32_t kCfExport = 0x27;
constexpr uint32_t kCfExportDone = 0x28;

constexpr uint32_t kExportPixel = 0;
constexpr uint32_t kExportPosition = 1;
constexpr uint32_t kExportParameter = 2;
constexpr uint32_t kPositionBase = 60;
constexpr uint32_t kDepthBase = 61;
constexpr uint32_t kMaxSemantic = 32;
constexpr uint32_t kUnlinkedSemantic = 0xFF;
constexpr uint32_t kMaskedSelection = 7;


bool is_identity_selection(uint32_t w1, uint32_t first_bit) {
    for (uint32_t i = 0; i < 4; ++i) {
        if (((w1 >> (first_bit + i * 3)) & 7u) != i) {
            return false;
        }
    }
    return true;
}

}  // namespace

void add_unique(std::vector<uint32_t>& values, uint32_t value) {
    if (std::find(values.begin(), values.end(), value) == values.end()) {
        values.push_back(value);
    }
}

void write_selected(std::ostringstream& output, const std::string& target,
                    const std::string& value, uint32_t selections) {
    if (is_identity_selection(selections, 0)) {
        output << "  " << target << " = " << value << ";\n";
        return;
    }
    output << "  { vec4 t = " << value << ";\n";
    for (uint32_t i = 0; i < 4; ++i) {
        const uint32_t selection = (selections >> (i * 3)) & 7u;
        if (selection != kMaskedSelection) {
            output << "    " << target << "." << kChannel[i] << " = "
                   << selected("t", selection) << ";\n";
        }
    }
    output << "  }\n";
}

void Emitter::emit(std::ostringstream& output) {
    for (size_t cf_offset = 0; cf_offset + 8 <= program_.size();
         cf_offset += 8) {
        const uint32_t w0 = word(program_, cf_offset, stage_);
        const uint32_t w1 = word(program_, cf_offset + 4, stage_);
        const uint32_t type = (w1 >> 28) & 3u;
        const uint32_t opcode = (w1 >> 23) & 0x7Fu;
        if (type == 2 || type == 3) {
            emit_alu(output, w0, w1);
        } else if (type == 1) {
            if (opcode != kCfExport && opcode != kCfExportDone) {
                fail("unsupported CF opcode " + hex(opcode), stage_,
                     cf_offset, w0, w1);
            }
            emit_export(output, w0, w1);
        } else if (opcode == kCfNop || opcode == kCfJump ||
                   opcode == kCfCallFs || opcode == kCfReturn ||
                   opcode == kCfWaitAck) {
        } else if (opcode == kCfPush || opcode == kCfPushElse) {
            output << "  execStack[execStackIndex++] = execActive;\n";
        } else if (opcode == kCfElse) {
            output << "  if (execStack[execStackIndex - 1]) "
                      "execActive = !execActive;\n";
        } else if (opcode == kCfPop) {
            output << "  execStackIndex -= " << (w1 & 7u)
                   << "; execActive = execStack[execStackIndex];\n";
        } else if (opcode == kCfTex) {
            emit_texture(output, w0, w1);
        } else if (opcode == kCfLoopStartDx10 || opcode == kCfLoopStartNoAl ||
                   opcode == kCfLoopEnd || opcode == kCfLoopBreak) {
            emit_loop(output, opcode, cf_offset, w0, w1);
        } else {
            fail("unsupported CF opcode " + hex(opcode), stage_, cf_offset,
                 w0, w1);
        }
        if (((type == 0 || type == 1) && ((w1 >> 21) & 1u) != 0) ||
            (opcode == kCfReturn && type == 0)) {
            break;
        }
    }
    finish();
}

// Signed 7-bit LOD bias with four fractional bits.
std::string lod_bias_text(uint32_t field) {
    int value = static_cast<int>(field & 0x7Fu);
    if (value >= 64) {
        value -= 128;
    }
    std::ostringstream text;
    text << static_cast<float>(value) / 16.0f;
    std::string result = text.str();
    if (result.find('.') == std::string::npos) {
        result += ".0";
    }
    return result;
}

// Half-texel offsets; the sampling function takes whole texels.
std::string texel_offset_text(uint32_t w2, size_t offset, uint32_t w0,
                              const char* stage) {
    int values[2];
    for (uint32_t i = 0; i < 2; ++i) {
        int value = static_cast<int>((w2 >> (i * 5)) & 0x1Fu);
        values[i] = value >= 16 ? value - 32 : value;
    }
    if (((values[0] | values[1]) & 1) != 0) {
        fail("odd texture offset", stage, offset, w0, w2);
    }
    return ", ivec2(" + std::to_string(values[0] / 2) + ", " +
           std::to_string(values[1] / 2) + ")";
}

// Loops of this kind have no counter: they run until a break, and only while
// the invocation is active.
void Emitter::emit_loop(std::ostringstream& output, uint32_t opcode,
                        size_t cf_offset, uint32_t w0, uint32_t w1) {
    if (opcode == kCfLoopEnd) {
        if (open_loops_.empty()) {
            fail("loop end without start", stage_, cf_offset, w0, w1);
        }
        open_loops_.pop_back();
        output << "  }\n";
    } else if (opcode == kCfLoopBreak) {
        if (open_loops_.empty()) {
            fail("loop break outside loop", stage_, cf_offset, w0, w1);
        }
        output << "  if (execActive) { execStackIndex = loopStack"
               << open_loops_.back() << "; break; }\n";
    } else {
        const uint32_t loop = loop_count_++;
        open_loops_.push_back(loop);
        output << "  int loopStack" << loop << " = execStackIndex;\n"
               << "  while (execActive) {\n";
    }
}

void Emitter::emit_texture(std::ostringstream& output, uint32_t address,
                           uint32_t cf) {
    if (!is_pixel() && !per_stage_) {
        fail("vertex texture fetch");
    }
    const uint32_t count = ((cf >> 10) & 7u) + (((cf >> 19) & 1u) << 3) + 1;
    for (uint32_t i = 0; i < count; ++i) {
        const size_t offset = static_cast<size_t>(address) * 8 + i * 16;
        const uint32_t w0 = word(program_, offset, stage_);
        const uint32_t w1 = word(program_, offset + 4, stage_);
        const uint32_t w2 = word(program_, offset + 8, stage_);
        if (per_stage_ && (w0 & 0x1Fu) == kTexVertexFetch) {
            emit_block_fetch(output, offset, w0, w1, w2);
            continue;
        }
        if (per_stage_ && (w0 & 0x1Fu) == kTexSetCubeIndex) {
            emit_cube_index(output, offset, w0, w1, w2);
            continue;
        }
        const std::string fetch =
            per_stage_ ? stage_texture_fetch(offset, w0, w1, w2)
                       : texture_fetch(offset, w0, w1, w2);
        output << "  if (execActive) {\n";
        write_selected(output, "R[" + std::to_string(w1 & 0x7Fu) + "]", fetch,
                       (w1 >> 9) & 0xFFFu);
        output << "  }\n";
    }
}

void Emitter::check_sample_unit(size_t offset, uint32_t w0, uint32_t w1,
                                uint32_t w2) const {
    if (((w0 >> 8) & 0xFFu) != ((w2 >> 15) & 0x1Fu)) {
        fail("separate resource and sampler slots", stage_, offset, w0, w1);
    }
    if (((w0 >> 23) & 1u) != 0 || ((w1 >> 7) & 1u) != 0) {
        fail("relative texture register", stage_, offset, w0, w1);
    }
}

void Emitter::check_sample_fields(size_t offset, uint32_t w0, uint32_t w1,
                                  uint32_t w2) const {
    check_sample_unit(offset, w0, w1, w2);
    if (((w1 >> 28) & 3u) != 3u) {
        fail("unnormalized texture coordinates", stage_, offset, w0, w1);
    }
}

std::string Emitter::texture_fetch(size_t offset, uint32_t w0, uint32_t w1,
                                   uint32_t w2) {
    const uint32_t opcode = w0 & 0x1Fu;
    if (opcode != kTexFetch4 && opcode != kTexSample &&
        opcode != kTexSampleLevel && opcode != kTexSampleLevelBias &&
        opcode != kTexSampleLevelZero) {
        fail("unsupported TEX opcode " + hex(opcode), stage_, offset, w0, w1);
    }
    check_sample_fields(offset, w0, w1, w2);
    const uint32_t resource = (w0 >> 8) & 0xFFu;
    add_unique(samplers_, resource);
    const std::string source =
        "R[" + std::to_string((w0 >> 16) & 0x7Fu) + "]";
    const std::string lod_bias = lod_bias_text(w1 >> 21);
    const bool has_bias = lod_bias != "0.0";
    const bool has_offset = (w2 & 0x3FFu) != 0;
    std::ostringstream fetch;
    const bool explicit_level =
        opcode == kTexSampleLevel || opcode == kTexSampleLevelZero;
    fetch << (explicit_level ? "textureLod" : "texture")
          << (has_offset ? "Offset" : "") << "(tex" << resource << ", vec2("
          << selected(source, (w2 >> 20) & 7u) << ", "
          << selected(source, (w2 >> 23) & 7u) << ")";
    if (opcode == kTexSampleLevel) {
        fetch << ", " << source << ".w";
    } else if (opcode == kTexSampleLevelZero) {
        fetch << ", 0.0";
    }
    if (has_offset) {
        fetch << texel_offset_text(w2, offset, w0, stage_);
    }
    if (opcode == kTexSampleLevelBias) {
        fetch << ", " << source << ".w" << (has_bias ? " + " + lod_bias : "");
    } else if (has_bias && !explicit_level) {
        fetch << ", " << lod_bias;
    }
    fetch << ")";
    return fetch.str();
}

void Emitter::emit_export(std::ostringstream& output, uint32_t w0,
                          uint32_t w1) {
    const uint32_t base = w0 & 0x1FFFu;
    const uint32_t type = (w0 >> 13) & 3u;
    const uint32_t gpr = (w0 >> 15) & 0x7Fu;
    const uint32_t burst = ((w1 >> 17) & 0xFu) + 1;
    output << "  if (execActive) {\n";
    for (uint32_t i = 0; i < burst; ++i) {
        emit_one_export(output, type, base + i, gpr + i, w1);
    }
    output << "  }\n";
}

void Emitter::emit_one_export(std::ostringstream& output, uint32_t type,
                              uint32_t base, uint32_t gpr, uint32_t w1) {
    const std::string source = "R[" + std::to_string(gpr) + "]";
    std::string target;
    if (!is_pixel()) {
        if (type == kExportPosition && base == kPositionBase) {
            target = "gl_Position";
        } else if (type == kExportParameter && !by_semantic_ && base < 32) {
            target = "v" + std::to_string(base);
        } else if (type == kExportParameter && by_semantic_) {
            if (base >= param_semantics_.size()) {
                fail("parameter export without semantic id");
            }
            const uint32_t semantic = param_semantics_[base];
            if (semantic == kUnlinkedSemantic) {
                return;
            }
            if (semantic >= kMaxSemantic) {
                fail("semantic id out of range");
            }
            add_unique(output_semantics_, semantic);
            target = "v" + std::to_string(semantic);
        } else {
            fail("unsupported vertex export type=" + std::to_string(type) +
                 " base=" + std::to_string(base));
        }
    } else if (type == kExportPixel && base < 8) {
        add_unique(color_outputs_, base);
        target = "outColor" + std::to_string(base);
    } else if (type == kExportPixel && base == kDepthBase) {
        output << "  gl_FragDepth = " << source << ".x;\n";
        return;
    } else if (type == kExportPosition && base == kDepthBase) {
        output << "  gl_FragDepth = " << source << ".x;\n";
        return;
    } else {
        fail("unsupported pixel export type=" + std::to_string(type) +
             " base=" + std::to_string(base));
    }
    write_selected(output, target, source, w1 & 0xFFFu);
}

}  // namespace nwii::runtime::latte
