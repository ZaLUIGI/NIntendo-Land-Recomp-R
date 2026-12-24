#include "runtime/latte_shader_pack.h"

#include <algorithm>
#include <bit>
#include <cstring>
#include <fstream>
#include <stdexcept>

namespace nwii::runtime {
namespace {

static_assert(std::endian::native == std::endian::little,
              "the pack is read in place as little-endian words");

constexpr uint32_t kMagic = 0x4E575350;  // "NWSP"
constexpr uint32_t kVersion = 3;
constexpr size_t kHeaderWords = 4;
constexpr size_t kIndexWords = 6;
constexpr size_t kRecordCountWords = 6;
constexpr uint32_t kMaxShaders = 1u << 20;
constexpr uint32_t kMaxListEntries = 4096;
constexpr uint32_t kSpirvMagic = 0x07230203;
constexpr uint32_t kSpirvHeaderWords = 5;
constexpr uint32_t kBlockCount = 16;
constexpr uint32_t kSamplerKindCount = 6;

constexpr uint32_t kFlagDefaultMask = 3;
constexpr uint32_t kFlagFlat = 1u << 2;
constexpr uint32_t kFlagLinear = 1u << 3;
constexpr uint32_t kFlagPosition = 1u << 4;
constexpr uint32_t kFlagCentroid = 1u << 5;
constexpr uint32_t kFlagsKnown = kFlagDefaultMask | kFlagFlat | kFlagLinear |
                                 kFlagPosition | kFlagCentroid;

void append(std::vector<uint32_t>& words, const std::vector<uint32_t>& more) {
    words.insert(words.end(), more.begin(), more.end());
}

uint32_t input_flags(const LattePixelInput& input) {
    return (input.default_value & kFlagDefaultMask) |
           (input.flat ? kFlagFlat : 0u) | (input.linear ? kFlagLinear : 0u) |
           (input.position ? kFlagPosition : 0u) |
           (input.centroid ? kFlagCentroid : 0u);
}

std::vector<uint32_t> sampler_words(
    const std::vector<LatteSamplerEntry>& samplers) {
    std::vector<uint32_t> words;
    for (const auto& entry : samplers) {
        words.push_back(entry.unit);
        words.push_back(static_cast<uint32_t>(entry.kind));
    }
    return words;
}

bool fail(std::string& error, const char* reason) {
    error = reason;
    return false;
}

// Reads the words of one record, never past `end`.
class RecordReader {
public:
    RecordReader(std::span<const uint32_t> words, size_t first)
        : words_(words), position_(first) {}

    bool take(size_t count, std::span<const uint32_t>& out) {
        if (position_ > words_.size() || count > words_.size() - position_) {
            return false;
        }
        out = words_.subspan(position_, count);
        position_ += count;
        return true;
    }

private:
    std::span<const uint32_t> words_;
    size_t position_;
};

bool valid_blocks(std::span<const uint32_t> blocks) {
    for (size_t i = 0; i < blocks.size(); ++i) {
        if (blocks[i] >= kBlockCount || (i != 0 && blocks[i] <= blocks[i - 1])) {
            return false;
        }
    }
    return true;
}

}  // namespace

void LatteShaderPackWriter::add_vertex(const LatteProgramId& id,
                                       const LatteVertexStage& stage) {
    Entry entry;
    entry.id = id;
    entry.stage = kProgramStageVertex;
    entry.spirv = stage.spirv;
    for (const auto& slot : stage.input_slots) {
        entry.slots.push_back(slot.slot);
        entry.slots.push_back(slot.semantic);
    }
    entry.exports = stage.output_semantics;
    entry.samplers = sampler_words(stage.samplers);
    entry.blocks = stage.uniform_blocks;
    entries_.push_back(std::move(entry));
}

void LatteShaderPackWriter::add_pixel(const LatteProgramId& id,
                                      const LattePixelStage& stage) {
    Entry entry;
    entry.id = id;
    entry.stage = kProgramStagePixel;
    entry.spirv = stage.spirv;
    for (const auto& input : stage.inputs) {
        entry.inputs.push_back(input.semantic);
        entry.inputs.push_back(input_flags(input));
    }
    entry.exports = stage.color_outputs;
    entry.samplers = sampler_words(stage.samplers);
    entry.blocks = stage.uniform_blocks;
    entries_.push_back(std::move(entry));
}

std::vector<uint8_t> LatteShaderPackWriter::serialize() const {
    std::vector<const Entry*> sorted;
    for (const auto& entry : entries_) {
        sorted.push_back(&entry);
    }
    std::sort(sorted.begin(), sorted.end(),
              [](const Entry* a, const Entry* b) { return a->id < b->id; });
    for (size_t i = 1; i < sorted.size(); ++i) {
        if (sorted[i]->id == sorted[i - 1]->id) {
            throw std::invalid_argument("shader pack with a repeated id");
        }
    }

    std::vector<uint32_t> index;
    std::vector<uint32_t> records;
    const size_t records_start = kHeaderWords + sorted.size() * kIndexWords;
    for (const Entry* entry : sorted) {
        std::array<uint32_t, 4> id_words{};
        std::memcpy(id_words.data(), entry->id.data(), entry->id.size());
        index.insert(index.end(), id_words.begin(), id_words.end());
        index.push_back(entry->stage);
        index.push_back(static_cast<uint32_t>((records_start + records.size()) *
                                              sizeof(uint32_t)));
        records.insert(
            records.end(),
            {static_cast<uint32_t>(entry->spirv.size()),
             static_cast<uint32_t>(entry->slots.size() / 2),
             static_cast<uint32_t>(entry->exports.size()),
             static_cast<uint32_t>(entry->inputs.size() / 2),
             static_cast<uint32_t>(entry->samplers.size() / 2),
             static_cast<uint32_t>(entry->blocks.size())});
        append(records, entry->spirv);
        append(records, entry->slots);
        append(records, entry->exports);
        append(records, entry->inputs);
        append(records, entry->samplers);
        append(records, entry->blocks);
    }

    std::vector<uint32_t> words{
        kMagic, kVersion, static_cast<uint32_t>(sorted.size()),
        static_cast<uint32_t>((records_start + records.size()) *
                              sizeof(uint32_t))};
    append(words, index);
    append(words, records);
    std::vector<uint8_t> bytes(words.size() * sizeof(uint32_t));
    std::memcpy(bytes.data(), words.data(), bytes.size());
    return bytes;
}

bool LatteShaderPack::parse(std::span<const uint8_t> bytes,
                            std::string& error) {
    words_.clear();
    records_.clear();
    if (bytes.size() < kHeaderWords * sizeof(uint32_t) ||
        bytes.size() % sizeof(uint32_t) != 0) {
        return fail(error, "shader pack size is not a whole header");
    }
    words_.resize(bytes.size() / sizeof(uint32_t));
    std::memcpy(words_.data(), bytes.data(), bytes.size());
    const auto reject = [&](const char* reason) {
        words_.clear();
        records_.clear();
        return fail(error, reason);
    };

    if (words_[0] != kMagic) {
        return reject("not a shader pack");
    }
    if (words_[1] != kVersion) {
        return reject("unsupported shader pack version");
    }
    const uint32_t count = words_[2];
    if (count > kMaxShaders || words_[3] != bytes.size()) {
        return reject("shader pack header disagrees with the file");
    }
    const uint64_t index_end =
        kHeaderWords + static_cast<uint64_t>(count) * kIndexWords;
    if (index_end > words_.size()) {
        return reject("shader pack index runs past the file");
    }

    const std::span<const uint32_t> all(words_);
    records_.reserve(count);
    for (uint32_t i = 0; i < count; ++i) {
        const auto entry = all.subspan(kHeaderWords + i * kIndexWords,
                                       kIndexWords);
        Record record;
        std::memcpy(record.id.data(), entry.data(), record.id.size());
        if (i != 0 && !(records_.back().id < record.id)) {
            return reject("shader pack index is not sorted");
        }
        if ((entry[4] != kProgramStageVertex &&
             entry[4] != kProgramStagePixel) ||
            entry[5] % sizeof(uint32_t) != 0 ||
            entry[5] / sizeof(uint32_t) < index_end) {
            return reject("shader pack entry is out of place");
        }
        record.stage = static_cast<uint8_t>(entry[4]);

        RecordReader reader(all, entry[5] / sizeof(uint32_t));
        std::span<const uint32_t> counts;
        if (!reader.take(kRecordCountWords, counts)) {
            return reject("shader pack record runs past the file");
        }
        for (size_t k = 1; k < counts.size(); ++k) {
            if (counts[k] > kMaxListEntries) {
                return reject("shader pack list is too long");
            }
        }
        std::span<const uint32_t> slots, exports, inputs, samplers, blocks;
        if (!reader.take(counts[0], record.spirv) ||
            !reader.take(static_cast<size_t>(counts[1]) * 2, slots) ||
            !reader.take(counts[2], exports) ||
            !reader.take(static_cast<size_t>(counts[3]) * 2, inputs) ||
            !reader.take(static_cast<size_t>(counts[4]) * 2, samplers) ||
            !reader.take(counts[5], blocks)) {
            return reject("shader pack record runs past the file");
        }
        if (record.spirv.size() < kSpirvHeaderWords ||
            record.spirv[0] != kSpirvMagic) {
            return reject("shader pack holds no SPIR-V");
        }
        if ((record.stage == kProgramStageVertex && !inputs.empty()) ||
            (record.stage == kProgramStagePixel && !slots.empty()) ||
            !valid_blocks(blocks)) {
            return reject("shader pack lists do not fit the stage");
        }
        for (size_t k = 0; k < slots.size(); k += 2) {
            record.slots.push_back({slots[k], slots[k + 1]});
        }
        for (size_t k = 0; k < inputs.size(); k += 2) {
            const uint32_t flags = inputs[k + 1];
            if ((flags & ~kFlagsKnown) != 0) {
                return reject("shader pack input has unknown flags");
            }
            record.inputs.push_back({inputs[k], flags & kFlagDefaultMask,
                                     (flags & kFlagFlat) != 0,
                                     (flags & kFlagLinear) != 0,
                                     (flags & kFlagCentroid) != 0,
                                     (flags & kFlagPosition) != 0});
        }
        for (size_t k = 0; k < samplers.size(); k += 2) {
            if (samplers[k + 1] >= kSamplerKindCount) {
                return reject("shader pack sampler has an unknown kind");
            }
            record.samplers.push_back(
                {samplers[k], static_cast<LatteSamplerKind>(samplers[k + 1])});
        }
        record.exports.assign(exports.begin(), exports.end());
        record.blocks.assign(blocks.begin(), blocks.end());
        records_.push_back(std::move(record));
    }
    return true;
}

bool LatteShaderPack::load_file(const std::filesystem::path& path,
                                std::string& error) {
    std::ifstream in(path, std::ios::binary | std::ios::ate);
    if (!in) {
        return fail(error, "cannot open the shader pack");
    }
    const std::streamoff size = in.tellg();
    if (size < 0) {
        return fail(error, "cannot read the shader pack");
    }
    std::vector<uint8_t> bytes(static_cast<size_t>(size));
    in.seekg(0);
    if (!bytes.empty() &&
        !in.read(reinterpret_cast<char*>(bytes.data()), size)) {
        return fail(error, "cannot read the shader pack");
    }
    return parse(bytes, error);
}

const LatteShaderPack::Record* LatteShaderPack::find(const LatteProgramId& id,
                                                     uint8_t stage) const {
    const auto found = std::lower_bound(
        records_.begin(), records_.end(), id,
        [](const Record& record, const LatteProgramId& wanted) {
            return record.id < wanted;
        });
    if (found == records_.end() || found->id != id || found->stage != stage) {
        return nullptr;
    }
    return &*found;
}

std::optional<LatteVertexShaderView>
LatteShaderPack::find_vertex(const LatteProgramId& id) const {
    const Record* record = find(id, kProgramStageVertex);
    if (record == nullptr) {
        return std::nullopt;
    }
    return LatteVertexShaderView{record->spirv, record->slots,
                                 record->exports, record->samplers,
                                 record->blocks};
}

std::optional<LattePixelShaderView>
LatteShaderPack::find_pixel(const LatteProgramId& id) const {
    const Record* record = find(id, kProgramStagePixel);
    if (record == nullptr) {
        return std::nullopt;
    }
    return LattePixelShaderView{record->spirv, record->inputs, record->exports,
                                record->samplers, record->blocks};
}

}  // namespace nwii::runtime
