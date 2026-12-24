#include "nwiiu/recomp/shader_identity.h"

#include "runtime/latte_program_id.h"

namespace nwiiu::recomp {

std::string ProgramId::hex() const {
    static constexpr char kDigits[] = "0123456789abcdef";
    std::string out;
    out.reserve(bytes.size() * 2);
    for (const uint8_t byte : bytes) {
        out.push_back(kDigits[byte >> 4]);
        out.push_back(kDigits[byte & 0x0F]);
    }
    return out;
}

uint64_t ProgramId::prefix64() const noexcept {
    uint64_t value = 0;
    for (size_t i = 0; i < 8; ++i) value = (value << 8) | bytes[i];
    return value;
}

ProgramId compute_program_id(Stage stage, std::span<const uint8_t> regs,
                             std::span<const uint8_t> program) {
    ProgramId id;
    id.bytes = nwii::runtime::latte_program_id(static_cast<uint8_t>(stage),
                                               regs, program);
    return id;
}

}  // namespace nwiiu::recomp
