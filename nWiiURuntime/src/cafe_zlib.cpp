#include "runtime/cafe_zlib.h"

#include "runtime/cafe_runtime.h"

#include <vector>

namespace nwii::runtime {
namespace {
constexpr uint32_t kNextIn = 0x00;
constexpr uint32_t kAvailIn = 0x04;
constexpr uint32_t kTotalIn = 0x08;
constexpr uint32_t kNextOut = 0x0C;
constexpr uint32_t kAvailOut = 0x10;
constexpr uint32_t kTotalOut = 0x14;
constexpr uint32_t kMessage = 0x18;
constexpr uint32_t kState = 0x1C;
constexpr uint32_t kDataType = 0x2C;
constexpr uint32_t kAdler = 0x30;

// Moves a buffer's position and counters on by what zlib used of it.
void advance(GuestMemory& memory, uint32_t stream, uint32_t next,
             uint32_t available, uint32_t total, uint32_t used,
             uint32_t pc) {
    memory.write32(stream + next, memory.read32(stream + next, pc) + used, pc);
    memory.write32(stream + available,
                   memory.read32(stream + available, pc) - used, pc);
    memory.write32(stream + total, memory.read32(stream + total, pc) + used,
                   pc);
}
} // namespace

CafeZlib::~CafeZlib() {
    for (auto& [address, stream] : streams_) {
        inflateEnd(&stream);
    }
}

int CafeZlib::inflate_init(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t guest = cpu.gpr[3];
    const auto window_bits = static_cast<int32_t>(cpu.gpr[4]);
    const uint32_t version = cpu.gpr[5];
    if (version == 0 || memory.read8(version, cpu.pc) != ZLIB_VERSION[0] ||
        cpu.gpr[6] != kGuestStreamSize) {
        return Z_VERSION_ERROR;
    }
    if (guest == 0) {
        return Z_STREAM_ERROR;
    }
    memory.validate_range(guest, kGuestStreamSize, cpu.pc,
                          MemoryAccess::write);
    inflate_end(guest);
    z_stream& stream = streams_[guest];
    const int result = inflateInit2(&stream, window_bits);
    if (result != Z_OK) {
        streams_.erase(guest);
        return result;
    }
    for (const uint32_t offset : {kTotalIn, kTotalOut, kMessage, kState}) {
        memory.write32(guest + offset, 0, cpu.pc);
    }
    memory.write32(guest + kAdler, static_cast<uint32_t>(stream.adler),
                   cpu.pc);
    return Z_OK;
}

int CafeZlib::inflate_step(CPUContext& cpu, GuestMemory& memory) {
    const uint32_t guest = cpu.gpr[3];
    const auto found = streams_.find(guest);
    if (found == streams_.end()) {
        return Z_STREAM_ERROR;
    }
    const uint32_t input = memory.read32(guest + kNextIn, cpu.pc);
    const uint32_t input_size = memory.read32(guest + kAvailIn, cpu.pc);
    const uint32_t output = memory.read32(guest + kNextOut, cpu.pc);
    const uint32_t output_size = memory.read32(guest + kAvailOut, cpu.pc);
    if (output == 0 || (input == 0 && input_size != 0)) {
        return Z_STREAM_ERROR;
    }
    memory.validate_range(input, input_size, cpu.pc, MemoryAccess::read);
    memory.validate_range(output, output_size, cpu.pc, MemoryAccess::write);

    // zlib rejects null buffers even when they are empty.
    std::vector<uint8_t> source(size_t{input_size} + 1);
    std::vector<uint8_t> destination(size_t{output_size} + 1);
    memory.read_bytes(input, std::span(source.data(), input_size), cpu.pc);
    z_stream& stream = found->second;
    stream.next_in = source.data();
    stream.avail_in = input_size;
    stream.next_out = destination.data();
    stream.avail_out = output_size;
    const int result = inflate(&stream, static_cast<int>(cpu.gpr[4]));

    const uint32_t consumed = input_size - stream.avail_in;
    const uint32_t produced = output_size - stream.avail_out;
    memory.write_bytes(output, std::span(destination.data(), produced),
                       cpu.pc);
    advance(memory, guest, kNextIn, kAvailIn, kTotalIn, consumed, cpu.pc);
    advance(memory, guest, kNextOut, kAvailOut, kTotalOut, produced, cpu.pc);
    memory.write32(guest + kDataType,
                   static_cast<uint32_t>(stream.data_type), cpu.pc);
    memory.write32(guest + kAdler, static_cast<uint32_t>(stream.adler),
                   cpu.pc);
    return result;
}

int CafeZlib::inflate_end(uint32_t stream) {
    const auto found = streams_.find(stream);
    if (found == streams_.end()) {
        return Z_STREAM_ERROR;
    }
    const int result = inflateEnd(&found->second);
    streams_.erase(found);
    return result;
}

void CafeZlib::register_handlers(CafeRuntime& runtime) {
    runtime.register_handler(
        "zlib125", "inflateInit2_",
        [this](CPUContext& cpu, GuestMemory& memory) {
            cpu.gpr[3] = static_cast<uint32_t>(inflate_init(cpu, memory));
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "zlib125", "inflate",
        [this](CPUContext& cpu, GuestMemory& memory) {
            cpu.gpr[3] = static_cast<uint32_t>(inflate_step(cpu, memory));
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "zlib125", "inflateEnd",
        [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = static_cast<uint32_t>(inflate_end(cpu.gpr[3]));
            return HleAction::return_to_lr;
        });
}
} // namespace nwii::runtime
