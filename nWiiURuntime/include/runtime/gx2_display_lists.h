#pragma once
#include <array>
#include <cstdint>
#include <unordered_map>
#include <vector>

namespace nwii::runtime {

struct RecordedDisplayListCommand {
    uint32_t command{};
    std::array<uint32_t, 8> gpr{};
    std::array<uint64_t, 8> fpr{};
    std::array<uint32_t, 5> stack{};
    std::vector<uint8_t> data;

    bool operator==(const RecordedDisplayListCommand&) const = default;
};

struct RecordedDisplayList {
    uint32_t address{};
    uint32_t size{};
    uint32_t replay_address{};
    uint32_t replay_capacity{};
    std::vector<RecordedDisplayListCommand> commands;
    // Called at the address it was built at.
    bool called_in_place{};
    // Copies of it may exist, so its commands must not change.
    bool copied{};
};

// The commands behind display lists in guest memory. Every word of a list
// holds its id, so a list the game has copied elsewhere is still found.
class Gx2DisplayLists {
public:
    // Stores the list built at `address` and returns the id for its words.
    uint32_t store(uint32_t address, uint32_t size,
                   std::vector<RecordedDisplayListCommand> commands);
    // The list whose word was read at `address`, or null.
    RecordedDisplayList* called(uint32_t id, uint32_t address);
    size_t count() const { return lists_.size(); }

private:
    uint32_t find_copied(uint64_t hash,
                         const std::vector<RecordedDisplayListCommand>& commands)
        const;

    std::unordered_map<uint32_t, RecordedDisplayList> lists_;
    std::unordered_map<uint32_t, uint32_t> built_at_;
    std::unordered_multimap<uint64_t, uint32_t> copied_by_contents_;
    // No GPU packet starts with this word.
    uint32_t next_id_{0x7D000000};
};

} // namespace nwii::runtime
