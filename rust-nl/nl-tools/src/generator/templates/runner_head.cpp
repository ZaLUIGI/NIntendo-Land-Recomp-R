#define SDL_MAIN_HANDLED
#include <SDL3/SDL.h>

#include "nwiiu/recomp/runner_cli.h"

#include "nwiiu/analyzer/rpx.h"
#include "nwiiu/analyzer/target.h"
#include "runtime/machine.h"
#include "runtime/wwhd_renderer.h"
#ifdef NWIIU_NL_CORE
#include "runtime/gx2_render_bridge.h"
#endif

#include <algorithm>
#include <cstdint>
#include <exception>
#include <iostream>
#include <map>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

void register_recompiled_blocks(nwii::runtime::Executor& executor);

