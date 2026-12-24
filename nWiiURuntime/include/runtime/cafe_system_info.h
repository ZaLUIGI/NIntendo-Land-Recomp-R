#pragma once

namespace nwii::runtime {
class CafeRuntime;

// Answers about the console that never change on retail hardware.
class CafeSystemInfo {
public:
    void register_handlers(CafeRuntime& runtime);
};
} // namespace nwii::runtime
