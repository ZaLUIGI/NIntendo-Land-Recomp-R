#pragma once

namespace nwii::runtime {
class CafeRuntime;
class CafeSerialInterface;
class CafeVideoInterface;

// Routes the memory-mapped register imports to the model that owns the interface.
class CafeRegisterBus {
public:
    CafeRegisterBus(CafeSerialInterface& serial, CafeVideoInterface& video)
        : serial_(serial), video_(video) {}

    void register_handlers(CafeRuntime& runtime);

private:
    CafeSerialInterface& serial_;
    CafeVideoInterface& video_;
};
} // namespace nwii::runtime
