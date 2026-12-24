#pragma once

namespace nwii::runtime {
class CafeRuntime;

// nn::boss on a console that is offline: tasks can be set up, but they never
// run and have nothing to report.
void register_nn_boss_handlers(CafeRuntime& runtime);
} // namespace nwii::runtime
