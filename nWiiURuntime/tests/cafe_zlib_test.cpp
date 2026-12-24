#include "cafe_call.h"
#include <cstring>
#include <zlib.h>

namespace {
using cafe_test::Guest;
using cafe_test::kCode;
using cafe_test::kData;
constexpr uint32_t kStream = kData;
constexpr uint32_t kVersion = kData + 0x40;
constexpr uint32_t kInput = kData + 0x100;
constexpr uint32_t kOutput = kData + 0x1000;

void test_inflate_in_pieces() {
    const char text[] = "black black black black black black";
    uint8_t packed[128];
    uLongf packed_size = sizeof(packed);
    compress(packed, &packed_size,
             reinterpret_cast<const Bytef*>(text), sizeof(text));

    Guest guest({{"zlib125", "inflateInit2_"},
                 {"zlib125", "inflate"},
                 {"zlib125", "inflateEnd"}});
    guest.write_string(kVersion, "1.2.5");
    for (uint32_t index = 0; index < packed_size; ++index) {
        guest.image.memory.write8(kInput + index, packed[index], 0);
    }
    test::require(
        guest.call("inflateInit2_", {kStream, 15, kVersion, 0x38}) == Z_OK,
        "the stream opens");
    guest.write(kStream + 0x00, kInput);
    guest.write(kStream + 0x04, static_cast<uint32_t>(packed_size));
    guest.write(kStream + 0x0C, kOutput);
    guest.write(kStream + 0x10, 8);
    test::require(guest.call("inflate", {kStream, Z_NO_FLUSH}) == Z_OK,
                  "a full output buffer stops early");
    test::require(guest.read(kStream + 0x14) == 8 &&
                      guest.read(kStream + 0x0C) == kOutput + 8,
                  "the guest counters follow");
    guest.write(kStream + 0x10, 0x100);
    test::require(
        guest.call("inflate", {kStream, Z_FINISH}) == Z_STREAM_END,
        "the rest inflates");
    test::require(guest.read(kStream + 0x14) == sizeof(text) &&
                      guest.read(kStream + 0x04) == 0 &&
                      guest.read_string(kOutput) == text,
                  "the text comes out whole");
    test::require(guest.call("inflateEnd", {kStream}) == Z_OK &&
                      static_cast<int32_t>(guest.call(
                          "inflateEnd", {kStream})) == Z_STREAM_ERROR,
                  "the stream closes once");
}
} // namespace

int main() { test_inflate_in_pieces(); }
