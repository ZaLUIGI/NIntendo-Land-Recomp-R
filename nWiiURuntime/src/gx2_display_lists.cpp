#include "runtime/gx2_display_lists.h"

#include <utility>

namespace nwii::runtime {
namespace {

uint64_t contents_hash(const std::vector<RecordedDisplayListCommand>& commands) {
    uint64_t hash = 0xCBF29CE484222325u;
    const auto mix = [&hash](uint64_t value) {
        hash = (hash ^ value) * 0x100000001B3u;
    };
    for (const auto& command : commands) {
        mix(command.command);
        for (const uint32_t value : command.gpr) {
            mix(value);
        }
        for (const uint8_t value : command.data) {
            mix(value);
        }
    }
    return hash;
}

} // namespace

uint32_t Gx2DisplayLists::find_copied(
    uint64_t hash,
    const std::vector<RecordedDisplayListCommand>& commands) const {
    const auto [first, last] = copied_by_contents_.equal_range(hash);
    for (auto entry = first; entry != last; ++entry) {
        if (lists_.at(entry->second).commands == commands) {
            return entry->second;
        }
    }
    return 0;
}

uint32_t Gx2DisplayLists::store(
    uint32_t address, uint32_t size,
    std::vector<RecordedDisplayListCommand> commands) {
    const auto built = built_at_.find(address);
    if (built != built_at_.end()) {
        const uint32_t id = built->second;
        RecordedDisplayList& previous = lists_.at(id);
        if (previous.called_in_place && !previous.copied) {
            previous.size = size;
            previous.commands = std::move(commands);
            previous.called_in_place = false;
            return id;
        }
        // Built but not called here: the game built it to copy it.
        if (!previous.copied) {
            previous.copied = true;
            copied_by_contents_.emplace(contents_hash(previous.commands), id);
        }
        if (const uint32_t same =
                find_copied(contents_hash(commands), commands)) {
            built->second = same;
            return same;
        }
    }
    const uint32_t id = next_id_++;
    RecordedDisplayList list;
    list.address = address;
    list.size = size;
    list.commands = std::move(commands);
    lists_.emplace(id, std::move(list));
    built_at_[address] = id;
    return id;
}

RecordedDisplayList* Gx2DisplayLists::called(uint32_t id, uint32_t address) {
    const auto found = lists_.find(id);
    if (found == lists_.end()) {
        return nullptr;
    }
    RecordedDisplayList& list = found->second;
    if (address == list.address) {
        list.called_in_place = true;
    } else if (!list.copied) {
        list.copied = true;
        copied_by_contents_.emplace(contents_hash(list.commands), id);
    }
    return &list;
}

} // namespace nwii::runtime
