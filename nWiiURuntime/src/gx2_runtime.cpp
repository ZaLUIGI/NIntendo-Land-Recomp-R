#include "runtime/gx2_runtime.h"

#include "nl_gx2.h"
#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/gx2_commands.h"
#include "runtime/gx2_surface_copy.h"
#include "runtime/machine.h"
#include "runtime/memory.h"

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <stdexcept>

namespace nwii::runtime {
namespace {
constexpr uint32_t kDisplayListReplayScratch = 0x50000000;
constexpr uint32_t kDisplayListReplayScratchSize = 0x10000000;

// The state is written in Rust and read here.
#define SAME_PLACE(member)                                                    \
    static_assert(offsetof(Gx2State, member) == offsetof(NlGx2State, member))
static_assert(sizeof(Gx2State) == sizeof(NlGx2State));
SAME_PLACE(flush_count);
SAME_PLACE(depth_stencil);
SAME_PLACE(vertex_uniform_registers);
SAME_PLACE(vertex_uniform_blocks);
SAME_PLACE(blend_controls);
SAME_PLACE(color_clear_count);
SAME_PLACE(depth_stencil_clear_count);
SAME_PLACE(context_state_address);
SAME_PLACE(tv_scan_buffer);
SAME_PLACE(scan_copy_count);
SAME_PLACE(last_vsync);
SAME_PLACE(display_lists);
SAME_PLACE(attribute_buffers);
SAME_PLACE(draw_count);
SAME_PLACE(last_draw);
SAME_PLACE(last_invalidate);
#undef SAME_PLACE

NlText as_text(std::string_view value) {
    return {reinterpret_cast<const uint8_t*>(value.data()), value.size()};
}
} // namespace

bool is_gx2_gpu_command(std::string_view symbol) {
    return nl_gx2_is_gpu_command(as_text(symbol));
}

void copy_guest_surface(GuestMemory& memory, const SurfaceSlice& source,
                        const SurfaceSlice& destination, uint32_t pc) {
    const uint32_t from[] = {source.address, source.level, source.slice};
    const uint32_t to[] = {destination.address, destination.level,
                           destination.slice};
    call_with_console(
        memory, nullptr,
        [&](const NlConsole& console) {
            return nl_gx2_copy_surface(&console, from, to);
        },
        pc);
}

void Gx2Runtime::Free::operator()(NlGx2* gx2) const { nl_gx2_free(gx2); }

Gx2Runtime::Gx2Runtime(ExecutionImage& image)
    : memory_(image.memory), gx2_(nl_gx2_new()),
      state_(reinterpret_cast<const Gx2State*>(nl_gx2_state(gx2_.get()))),
      library_(nl_gx2_library(gx2_.get())) {
    try {
        memory_.validate_range(kDisplayListReplayScratch,
                               kDisplayListReplayScratchSize, 0,
                               MemoryAccess::write);
    } catch (const GuestFault&) {
        memory_.map(kDisplayListReplayScratch, kDisplayListReplayScratchSize,
                    {true, true, false});
    }
}

void Gx2Runtime::register_handlers(CafeRuntime& runtime) {
    library_.register_handlers(runtime);
    const auto call = [this](CPUContext& cpu, GuestMemory&) {
        memory_.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                               MemoryAccess::read);
        if (std::getenv("NWIIU_DL_TRACE") != nullptr) {
            std::fprintf(stderr, "DLCALL address=%08X size=%u\n", cpu.gpr[3],
                         cpu.gpr[4]);
        }
        call_display_list(cpu.gpr[3], cpu.gpr[4], cpu.pc);
        return HleAction::return_to_lr;
    };
    runtime.register_handler("gx2", "GX2CallDisplayList", call);
    runtime.register_handler("gx2", "GX2DirectCallDisplayList", call);
}

void Gx2Runtime::forward_event(void* self, uint32_t event) {
    const auto& gx2 = *static_cast<const Gx2Runtime*>(self);
    gx2.event_callback_(gx2.event_context_, static_cast<Gx2Event>(event),
                        *gx2.state_);
}

void Gx2Runtime::attach_event_callback(void* context,
                                       Gx2EventCallback callback,
                                       bool gpu_surfaces) {
    event_context_ = context;
    event_callback_ = callback;
    const NlHook hook{this, forward_event};
    nl_gx2_set_events(gx2_.get(), callback != nullptr ? &hook : nullptr,
                      gpu_surfaces);
}

const uint8_t* Gx2Runtime::texture_snapshot(bool pixel) const {
    return nl_gx2_texture_bytes(gx2_.get(), pixel);
}

const uint8_t* Gx2Runtime::sampler_snapshot(bool pixel) const {
    return nl_gx2_sampler_bytes(gx2_.get(), pixel);
}

std::vector<std::pair<uint32_t, uint32_t>>
Gx2Runtime::take_texture_invalidates() {
    std::vector<std::pair<uint32_t, uint32_t>> ranges;
    uint32_t address = 0;
    uint32_t size = 0;
    while (nl_gx2_take_invalidate(gx2_.get(), &address, &size)) {
        ranges.emplace_back(address, size);
    }
    return ranges;
}

bool Gx2Runtime::copy_scan_buffer(uint32_t target,
                                  std::span<uint8_t> output) const {
    bool copied = false;
    call_with_console(memory_, nullptr, [&](const NlConsole& console) {
        return nl_gx2_copy_scan_buffer(gx2_.get(), &console, target,
                                       output.data(), output.size(), &copied);
    });
    return copied;
}

uint32_t Gx2Runtime::register_display_list_handler(std::string name,
                                                   HleHandler handler) {
    const uint32_t command =
        nl_gx2_register_command(gx2_.get(), as_text(name));
    display_list_commands_.push_back({std::move(name), std::move(handler)});
    return command;
}

bool Gx2Runtime::record_display_list_command(uint32_t command,
                                             const CPUContext& cpu) {
    const uint32_t core =
        machine_ == nullptr ? 0 : machine_->current_core_id();
    bool recorded = false;
    call_with_console(
        memory_, machine_,
        [&](const NlConsole& console) {
            return nl_gx2_record(gx2_.get(), &console, core, command,
                                 cpu.gpr.data(), cpu.fpr.front().data(),
                                 cpu.pc, cpu.lr, &recorded);
        },
        cpu.pc);
    return recorded;
}

void Gx2Runtime::call_display_list(uint32_t address, uint32_t size,
                                   uint32_t pc) {
    struct Replay {
        Gx2Runtime& gx2;
        uint32_t pc;
        std::exception_ptr fault;
    } replay{*this, pc, {}};

    const auto run = [](void* context, uint32_t command, const uint32_t* gpr,
                        const uint64_t* fpr, uint32_t stack_pointer) {
        auto& replaying = *static_cast<Replay*>(context);
        CPUContext cpu;
        cpu.pc = replaying.pc;
        for (uint32_t index = 0; index < 8; ++index) {
            cpu.gpr[3 + index] = gpr[index];
            cpu.fpr[1 + index][0] = fpr[index];
        }
        cpu.gpr[1] = stack_pointer;
        const auto& recorded =
            replaying.gx2.display_list_commands_[command - 1];
        try {
            if (recorded.handler(cpu, replaying.gx2.memory_) !=
                HleAction::return_to_lr) {
                throw std::runtime_error(
                    "GX2 display list command requested control transfer");
            }
            return true;
        } catch (const GuestFault& fault) {
            replaying.fault = std::make_exception_ptr(GuestFault(
                "GX2 display list " + recorded.name + ": " + fault.what(),
                fault.address, fault.width, replaying.pc, fault.access));
        } catch (...) {
            replaying.fault = std::current_exception();
        }
        return false;
    };

    // A command's own fault is kept here, past the console's.
    call_with_console(
        memory_, nullptr,
        [&](const NlConsole& console) {
            return nl_gx2_call_display_list(gx2_.get(), &console, address,
                                            size, &replay, run) ||
                   replay.fault != nullptr;
        },
        pc);
    if (replay.fault) {
        std::rethrow_exception(replay.fault);
    }
}
} // namespace nwii::runtime
