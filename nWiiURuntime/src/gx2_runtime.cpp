#include "runtime/gx2_runtime.h"

#include "nl_gx2.h"
#include "nl_surface.h"
#include "runtime/cafe_abi.h"
#include "runtime/cafe_runtime.h"
#include "runtime/execution_image.h"
#include "runtime/gx2_commands.h"
#include "runtime/gx2_surface_copy.h"
#include "runtime/machine.h"
#include "runtime/memory.h"
#include "runtime/rust_library.h"

#include <algorithm>
#include <bit>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
#include <limits>
#include <string>
#include <vector>

namespace nwii::runtime {
namespace {
constexpr uint32_t kDisplayListCommandTokenSize = 4;
constexpr uint32_t kDisplayListReplayScratch = 0x50000000;
constexpr uint32_t kDisplayListReplayScratchSize = 0x10000000;
constexpr uint32_t kColorBufferSize = 0x9C;
constexpr uint32_t kTextureSize = 0x9C;
constexpr uint32_t kScanTargetTv = 1;
constexpr uint32_t kScanTargetDrc = 4;
constexpr uint32_t kDepthBufferSize = 0xAC;

NlScanTarget as_scan_target(const Gx2ScanBufferState& scan) {
    return {scan.valid, scan.address, scan.size, scan.width,
            scan.height, scan.pitch};
}

template <typename Function>
void with_gx2(GuestMemory& memory, uint32_t pc, Function function) {
    call_with_console(
        memory, nullptr,
        [&](const NlConsole& console) {
            NlConsole mutable_console = console;
            return function(&mutable_console);
        },
        pc);
}

// The buffer behind a screen, as `size` works it out for one of the two.
NlScanBuffer scan_buffer(decltype(&nl_tv_scan_buffer) size,
                         const char* service, uint32_t mode, uint32_t format,
                         uint32_t buffering, uint32_t pc) {
    NlScanBuffer buffer{};
    NlScanError error{};
    if (!size(mode, format, buffering, &buffer, &error)) {
        throw GuestFault(
            std::string{"unsupported GX2 surface layout: service="} + service +
                " mode=" + std::to_string(mode) +
                " format=" + std::to_string(format) +
                " buffering=" + std::to_string(buffering) +
                " error=" + std::to_string(static_cast<unsigned>(error)),
            mode, 12, pc, MemoryAccess::read);
    }
    return buffer;
}
uint32_t read_be32(const GuestMemory& memory, uint32_t address, uint32_t pc) {
    return (static_cast<uint32_t>(memory.read8(address, pc)) << 24) |
           (static_cast<uint32_t>(memory.read8(address + 1, pc)) << 16) |
           (static_cast<uint32_t>(memory.read8(address + 2, pc)) << 8) |
           memory.read8(address + 3, pc);
}

void clear_color_surface(GuestMemory& memory, uint32_t descriptor,
                         const std::array<uint32_t, 4>& color, uint32_t pc) {
    with_gx2(memory, pc, [&](NlConsole* console) {
        return nl_gx2_clear_color_surface(console, descriptor, color.data());
    });
}
template <std::size_t Count>
void set_uniform_registers(GuestMemory& memory, const CPUContext& cpu,
                           std::array<uint32_t, Count>& registers,
                           bool& valid) {
    static_assert(Count == 1024);
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_set_uniform_registers(console, cpu.gpr[3], cpu.gpr[4],
                                            cpu.gpr[5], registers.data());
    });
    valid = true;
}
void bind_uniform_block(
    GuestMemory& memory, const CPUContext& cpu,
    std::array<Gx2UniformBlockState, 16>& blocks) {
    const uint32_t index = cpu.gpr[3];
    const uint32_t size = cpu.gpr[4];
    const uint32_t address = cpu.gpr[5];
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_validate_uniform_block(console, index, size, address);
    });
    blocks[index] = {true, address, size};
}

template <std::size_t Count>
void bind_texture(GuestMemory& memory, const CPUContext& cpu,
                  std::array<uint32_t, Count>& addresses,
                  StageBindings* bindings, bool pixel) {
    const uint32_t descriptor = cpu.gpr[3];
    const uint32_t unit = cpu.gpr[4];
    if (unit >= addresses.size()) {
        throw GuestFault("invalid GX2 texture unit", unit, 4, cpu.pc,
                         MemoryAccess::read);
    }
    if (descriptor != 0) {
        memory.validate_range(descriptor, kTextureSize, cpu.pc,
                              MemoryAccess::read);
    }
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_bindings_set_texture(bindings, console, pixel, unit,
                                           descriptor);
    });
    addresses[unit] = descriptor;
}
void bind_attrib_buffer(GuestMemory& memory, const CPUContext& cpu,
                        std::array<Gx2AttribBufferState, 16>& buffers) {
    const uint32_t index = cpu.gpr[3];
    const uint32_t size = cpu.gpr[4];
    const uint32_t stride = cpu.gpr[5];
    const uint32_t address = cpu.gpr[6];
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_validate_attrib_buffer(console, index, size, address);
    });
    buffers[index] = size == 0 ? Gx2AttribBufferState{}
                               : Gx2AttribBufferState{true, address, size, stride};
}
void write_be32(GuestMemory& memory, uint32_t address, uint32_t value,
                uint32_t pc) {
    memory.write8(address, static_cast<uint8_t>(value >> 24), pc);
    memory.write8(address + 1, static_cast<uint8_t>(value >> 16), pc);
    memory.write8(address + 2, static_cast<uint8_t>(value >> 8), pc);
    memory.write8(address + 3, static_cast<uint8_t>(value), pc);
}
// The ninth integer argument follows the caller's back chain and saved LR.
constexpr uint32_t kStackArgumentOffset = 8;

template <size_t Count>
std::array<uint32_t, Count> integer_arguments(const CPUContext& cpu,
                                              GuestMemory& memory) {
    std::array<uint32_t, Count> args{};
    constexpr size_t register_count = Count < 8 ? Count : 8;
    for (size_t index = 0; index < register_count; ++index) {
        args[index] = cpu.gpr[3 + index];
    }
    if constexpr (Count > 8) {
        constexpr uint32_t stack_bytes = (Count - 8) * sizeof(uint32_t);
        const auto stack_address =
            static_cast<uint64_t>(cpu.gpr[1]) + kStackArgumentOffset;
        if (stack_address + stack_bytes > 0x100000000ull) {
            throw GuestFault("invalid Cafe stack argument area", cpu.gpr[1],
                             stack_bytes, cpu.pc, MemoryAccess::read);
        }
        memory.validate_range(static_cast<uint32_t>(stack_address), stack_bytes,
                              cpu.pc, MemoryAccess::read);
        for (size_t index = 8; index < Count; ++index) {
            args[index] = read_be32(
                memory,
                static_cast<uint32_t>(stack_address + (index - 8) * 4),
                cpu.pc);
        }
    }
    return args;
}
template <size_t Count>
std::array<uint32_t, Count> float_arguments(const CPUContext& cpu) {
    std::array<uint32_t, Count> args{};
    for (size_t index = 0; index < Count; ++index) {
        const auto value = std::bit_cast<double>(cpu.fpr[1 + index][0]);
        args[index] = std::bit_cast<uint32_t>(static_cast<float>(value));
    }
    return args;
}
void apply_default_state(Gx2State& state) {
    NlDefaultState defaults{};
    nl_gx2_default_state(&defaults);
    std::copy_n(defaults.depth_stencil, 13, state.depth_stencil.args.begin());
    state.depth_stencil.valid = true;
    std::copy_n(defaults.stencil_mask, 6, state.stencil_mask.args.begin());
    state.stencil_mask.valid = true;
    std::copy_n(defaults.polygon_control, 9, state.polygon_control.args.begin());
    state.polygon_control.valid = true;
    std::copy_n(defaults.color_control, 4, state.color_control.args.begin());
    state.color_control.valid = true;
    for (uint32_t target = 0; target < state.blend_controls.size(); ++target) {
        std::copy_n(defaults.blend_controls[target], 8,
                    state.blend_controls[target].args.begin());
        state.blend_controls[target].valid = true;
    }
    std::copy_n(defaults.blend_constant, 4, state.blend_constant.args.begin());
    state.blend_constant.valid = true;
    std::copy_n(defaults.alpha_test, 3, state.alpha_test.args.begin());
    state.alpha_test.valid = true;
    std::copy_n(defaults.target_channel_masks, 8,
                state.target_channel_masks.args.begin());
    state.target_channel_masks.valid = true;
    std::copy_n(defaults.alpha_to_mask, 2, state.alpha_to_mask.args.begin());
    state.alpha_to_mask.valid = true;
    state.primitive_restart_index = {true, {defaults.primitive_restart_index}};
    state.default_state_initialized = true;
}

void copy_context_fields(const Gx2State& from, Gx2State& to) {
    to.depth_stencil = from.depth_stencil;
    to.stencil_mask = from.stencil_mask;
    to.polygon_control = from.polygon_control;
    to.polygon_offset = from.polygon_offset;
    to.shader_mode = from.shader_mode;
    to.vertex_uniforms_valid = from.vertex_uniforms_valid;
    to.pixel_uniforms_valid = from.pixel_uniforms_valid;
    to.vertex_uniform_registers = from.vertex_uniform_registers;
    to.pixel_uniform_registers = from.pixel_uniform_registers;
    to.vertex_uniform_blocks = from.vertex_uniform_blocks;
    to.pixel_uniform_blocks = from.pixel_uniform_blocks;
    to.color_control = from.color_control;
    to.blend_controls = from.blend_controls;
    to.color_buffers = from.color_buffers;
    to.depth_buffer_address = from.depth_buffer_address;
    to.blend_constant = from.blend_constant;
    to.alpha_test = from.alpha_test;
    to.target_channel_masks = from.target_channel_masks;
    to.alpha_to_mask = from.alpha_to_mask;
    to.viewport = from.viewport;
    to.scissor = from.scissor;
    to.primitive_restart_index = from.primitive_restart_index;
    to.conditional_render = from.conditional_render;
    to.vertex_shader_address = from.vertex_shader_address;
    to.pixel_shader_address = from.pixel_shader_address;
    to.fetch_shader_address = from.fetch_shader_address;
    to.pixel_texture_addresses = from.pixel_texture_addresses;
    to.vertex_texture_addresses = from.vertex_texture_addresses;
    to.attribute_buffers = from.attribute_buffers;
    to.pixel_sampler_addresses = from.pixel_sampler_addresses;
    to.vertex_sampler_addresses = from.vertex_sampler_addresses;
}

void init_fetch_shader(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_fetch_shader(console, cpu.gpr[3], cpu.gpr[4],
                                        cpu.gpr[5], cpu.gpr[6], cpu.gpr[7],
                                        cpu.gpr[8]);
    });
}

void init_sampler(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler(console, cpu.gpr[3], cpu.gpr[4],
                                   cpu.gpr[5]);
    });
}

void get_context_state_display_list(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_get_context_state_display_list(
            console, cpu.gpr[3], cpu.gpr[4], cpu.gpr[5]);
    });
}

void calc_depth_buffer_hiz_info(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_calc_depth_buffer_hiz_info(console, cpu.gpr[3],
                                                 cpu.gpr[4], cpu.gpr[5]);
    });
}

void calc_surface_size_and_alignment(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_calc_surface_size_and_alignment(console, cpu.gpr[3]);
    });
}

void init_texture_regs(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_texture_regs(console, cpu.gpr[3]);
    });
}

bool describe_last_frame(GuestMemory& memory, const Gx2ScanBufferState& scan,
                         const CPUContext& cpu) {
    const NlScanTarget target = as_scan_target(scan);
    bool present = false;
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_describe_last_frame(console, cpu.gpr[4], &target,
                                          &present);
    });
    return present;
}

void init_sampler_clamping(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_clamping(console, cpu.gpr[3], cpu.gpr[4],
                                            cpu.gpr[5], cpu.gpr[6]);
    });
}

void init_sampler_xy_filter(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_xy_filter(console, cpu.gpr[3], cpu.gpr[4],
                                             cpu.gpr[5], cpu.gpr[6]);
    });
}

void init_sampler_zm_filter(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_zm_filter(console, cpu.gpr[3], cpu.gpr[4],
                                             cpu.gpr[5]);
    });
}

void init_sampler_lod(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_lod(
            console, cpu.gpr[3], std::bit_cast<double>(cpu.fpr[1][0]),
            std::bit_cast<double>(cpu.fpr[2][0]),
            std::bit_cast<double>(cpu.fpr[3][0]));
    });
}

void init_sampler_depth_compare(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_depth_compare(console, cpu.gpr[3],
                                                 cpu.gpr[4]);
    });
}

void init_sampler_border_type(GuestMemory& memory, CPUContext& cpu) {
    with_gx2(memory, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_init_sampler_border_type(console, cpu.gpr[3],
                                               cpu.gpr[4]);
    });
}

Gx2State parse_init(GuestMemory& memory, uint32_t attributes, uint32_t pc) {
    NlGx2InitParams params{};
    with_gx2(memory, pc, [&](NlConsole* console) {
        return nl_gx2_parse_init(console, attributes, &params);
    });
    Gx2State pending;
    pending.command_buffer_base = params.command_buffer_base;
    pending.command_buffer_size = params.command_buffer_size;
    pending.app_io_stack_base = params.app_io_stack_base;
    pending.app_io_stack_size = params.app_io_stack_size;
    pending.argc = params.argc;
    pending.argv = params.argv;
    pending.profile_mode = params.profile_mode;
    pending.toss_stage = params.toss_stage;
    pending.initialized = true;
    pending.main_core_id = 1;
    pending.events_initialized = true;
    pending.flip_callback_installed = true;
    pending.command_buffer_pool_initialized = true;
    apply_default_state(pending);
    pending.flush_count = 1;
    return pending;
}
} // namespace

void Gx2Runtime::DisplayListsDeleter::operator()(DisplayLists* lists) const {
    nl_gx2_display_lists_free(lists);
}

void Gx2Runtime::StageBindingsDeleter::operator()(
    StageBindings* bindings) const {
    nl_gx2_bindings_free(bindings);
}

const uint8_t* Gx2Runtime::texture_snapshot(bool pixel) const {
    return nl_gx2_bindings_texture_bytes(bindings_.get(), pixel);
}

const uint8_t* Gx2Runtime::sampler_snapshot(bool pixel) const {
    return nl_gx2_bindings_sampler_bytes(bindings_.get(), pixel);
}

Gx2Runtime::Gx2Runtime(ExecutionImage& image)
    : memory_(image.memory),
      display_lists_store_(nl_gx2_display_lists_new()),
      bindings_(nl_gx2_bindings_new()) {
    try {
        memory_.validate_range(kDisplayListReplayScratch,
                               kDisplayListReplayScratchSize, 0,
                               MemoryAccess::write);
    } catch (const GuestFault&) {
        memory_.map(kDisplayListReplayScratch, kDisplayListReplayScratchSize,
                    {true, true, false});
    }
}

bool Gx2Runtime::copy_scan_buffer(uint32_t target,
                                  std::span<uint8_t> output) const {
    const Gx2ScanBufferState* scan =
        target == 1 ? &state_.tv_scan_buffer
                    : target == 4 ? &state_.drc_scan_buffer : nullptr;
    if (scan == nullptr) {
        return false;
    }
    const NlScanTarget flat = as_scan_target(*scan);
    bool copied = false;
    with_gx2(memory_, 0, [&](NlConsole* console) {
        return nl_gx2_copy_scan_buffer(console, &flat, output.data(),
                                       output.size(), &copied);
    });
    return copied;
}

void Gx2Runtime::copy_color_buffer_to_scan(
    uint32_t descriptor, const Gx2ScanBufferState& scan, uint32_t pc) {
    const NlScanTarget target = as_scan_target(scan);
    with_gx2(memory_, pc, [&](NlConsole* console) {
        return nl_gx2_copy_color_buffer_to_scan(console, descriptor, &target);
    });
}

Gx2DisplayListContext& Gx2Runtime::current_display_list() {
    const uint32_t core = machine_ == nullptr ? 0 : machine_->current_core_id();
    return state_.display_lists[core];
}

uint32_t Gx2Runtime::register_display_list_handler(std::string name,
                                                   HleHandler handler) {
    display_list_stack_words_.push_back(
        name == "GX2SetDepthStencilControl" ? 5
        : name == "GX2SetPolygonControl"    ? 1
                                             : 0);
    display_list_payload_bytes_.push_back(
        gx2_command_struct_size(name));
    display_list_handler_names_.push_back(std::move(name));
    display_list_handlers_.push_back(std::move(handler));
    return static_cast<uint32_t>(display_list_handlers_.size());
}

bool Gx2Runtime::record_display_list_command(uint32_t command,
                                             const CPUContext& cpu) {
    auto& display_list = current_display_list();
    if (!display_list.active) {
        return false;
    }
    const uint32_t command_size = kDisplayListCommandTokenSize;
    if (display_list.size > display_list.capacity ||
        display_list.capacity - display_list.size < command_size) {
        throw GuestFault("GX2 display list capacity exceeded",
                         display_list.address + display_list.size,
                         command_size, cpu.pc, MemoryAccess::write);
    }

    std::array<uint32_t, 8> gpr{};
    std::array<uint64_t, 8> fpr{};
    for (uint32_t index = 0; index < 8; ++index) {
        gpr[index] = cpu.gpr[3 + index];
        fpr[index] = cpu.fpr[1 + index][0];
    }
    const auto& name = display_list_handler_names_[command - 1];
    const uint32_t payload = display_list_payload_bytes_[command - 1];
    NlPayloadKind kind = NL_PAYLOAD_KIND_NONE;
    if (name == "GX2DrawIndexedEx") {
        kind = NL_PAYLOAD_KIND_INDEXED_DRAW;
    } else if (name == "GX2SetVertexUniformReg" ||
               name == "GX2SetPixelUniformReg") {
        kind = NL_PAYLOAD_KIND_UNIFORM_REG;
        if (name == "GX2SetVertexUniformReg" &&
            std::getenv("NWIIU_UNIFORM_TRACE") != nullptr &&
            cpu.gpr[3] < 20 && cpu.gpr[3] + cpu.gpr[4] > 12) {
            std::fprintf(stderr,
                         "VS-RECORD pc=%08X lr=%08X data=%08X "
                         "offset=%u count=%u\n",
                         cpu.pc, cpu.lr, cpu.gpr[5], cpu.gpr[3], cpu.gpr[4]);
        }
    } else if (payload != 0 && cpu.gpr[3] != 0) {
        kind = NL_PAYLOAD_KIND_STRUCT;
    }

    const uint32_t core =
        machine_ == nullptr ? 0 : machine_->current_core_id();
    with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
        return nl_gx2_display_lists_record(
            display_lists_store_.get(), console, core, command, gpr.data(),
            fpr.data(), cpu.gpr[1] + kStackArgumentOffset,
            display_list_stack_words_[command - 1], kind, payload);
    });
    display_list.size += command_size;
    return true;
}

// The game may join copied lists, so one call can run several.
void Gx2Runtime::call_display_list(uint32_t address, uint32_t size,
                                   uint32_t pc) {
    struct ReplayContext {
        GuestMemory& memory;
        const std::vector<HleHandler>& handlers;
        const std::vector<std::string>& names;
        uint32_t pc;
        std::exception_ptr fault;
    } ctx{memory_, display_list_handlers_, display_list_handler_names_, pc, {}};

    const auto dispatch = [](void* raw, uint32_t command, const uint32_t* gpr,
                             const uint64_t* fpr, uint32_t stack_pointer,
                             uint32_t data_address) -> bool {
        auto& replay_ctx = *static_cast<ReplayContext*>(raw);
        CPUContext replay;
        replay.pc = replay_ctx.pc;
        for (uint32_t index = 0; index < 8; ++index) {
            replay.gpr[3 + index] = gpr[index];
            replay.fpr[1 + index][0] = fpr[index];
        }
        if (stack_pointer != 0) {
            replay.gpr[1] = stack_pointer;
        }
        const auto& name = replay_ctx.names[command - 1];
        if (data_address != 0) {
            if (name == "GX2DrawIndexedEx") {
                replay.gpr[6] = data_address;
            } else if (name == "GX2SetVertexUniformReg" ||
                       name == "GX2SetPixelUniformReg") {
                replay.gpr[5] = data_address;
            } else {
                replay.gpr[3] = data_address;
            }
        }
        try {
            const auto action =
                replay_ctx.handlers[command - 1](replay, replay_ctx.memory);
            if (action != HleAction::return_to_lr) {
                throw std::runtime_error(
                    "GX2 display list command requested control transfer");
            }
            return true;
        } catch (const GuestFault& fault) {
            replay_ctx.fault = std::make_exception_ptr(
                GuestFault("GX2 display list " + name + ": " + fault.what(),
                           fault.address, fault.width, replay_ctx.pc,
                           fault.access));
            return false;
        } catch (...) {
            replay_ctx.fault = std::current_exception();
            return false;
        }
    };

    with_gx2(memory_, pc, [&](NlConsole* console) {
        return nl_gx2_display_lists_call(display_lists_store_.get(), console,
                                          address, size, &ctx, dispatch);
    });
    if (ctx.fault) {
        std::rethrow_exception(ctx.fault);
    }
}

void Gx2Runtime::register_handlers(CafeRuntime& runtime) {
    // AGL retires command-ring sections once the sampled GPU cycle,
    // converted through GX2GPUTimeToCPUTime (identity here), is in the
    // past. Report the current tick so sampled points always appear
    // consumed; UINT64_MAX would park every ring section forever.
    const auto sample_gpu_cycle = [this](CPUContext& cpu,
                                         GuestMemory& memory) {
        const uint64_t cycle =
            machine_ == nullptr ? 1 : machine_->current_time_ticks();
        memory.write64(cpu.gpr[3], cycle, cpu.pc);
        return HleAction::return_to_lr;
    };
    runtime.register_handler("gx2", "GX2SampleTopGPUCycle",
                             sample_gpu_cycle);
    runtime.register_handler("gx2", "GX2SampleBottomGPUCycle",
                             sample_gpu_cycle);
    runtime.register_handler(
        "gx2", "GX2GPUTimeToCPUTime",
        [](CPUContext&, GuestMemory&) { return HleAction::return_to_lr; });
    runtime.register_handler(
        "gx2", "GX2CPUTimeToGPUTime",
        [](CPUContext&, GuestMemory&) { return HleAction::return_to_lr; });
    runtime.register_handler(
        "gx2", "GX2Flush", [this](CPUContext&, GuestMemory&) {
            ++state_.flush_count;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2DrawDone", [this](CPUContext& cpu, GuestMemory&) {
            ++state_.flush_count;
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2WaitForVsync", [this](CPUContext& cpu, GuestMemory&) {
            ++state_.vsync_wait_count;
            state_.last_vsync =
                machine_ == nullptr
                    ? state_.vsync_wait_count
                    : std::max<uint64_t>(1, machine_->current_time_ticks());
            if (machine_ == nullptr) {
                return HleAction::return_to_lr;
            }
            machine_->sleep_current(abi::kBusClockSpeed / 60);
            cpu.pc = cpu.lr;
            return HleAction::reschedule;
        });
    runtime.register_handler(
        "gx2", "GX2SwapScanBuffers", [this](CPUContext&, GuestMemory&) {
            ++state_.swap_count;
            ++state_.flip_count;
            state_.last_flip =
                machine_ == nullptr
                    ? state_.swap_count
                    : std::max<uint64_t>(1, machine_->current_time_ticks());
            notify(Gx2Event::swap_scan_buffers);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2GetSwapStatus",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const std::array<uint32_t, 4> outputs{
                cpu.gpr[3], cpu.gpr[4], cpu.gpr[5], cpu.gpr[6]};
            for (size_t index = 0; index < outputs.size(); ++index) {
                if (outputs[index] != 0) {
                    memory.validate_range(outputs[index], index < 2 ? 4 : 8,
                                          cpu.pc, MemoryAccess::write);
                }
            }
            if (outputs[0] != 0) {
                memory.write32(outputs[0], state_.swap_count, cpu.pc);
            }
            if (outputs[1] != 0) {
                memory.write32(outputs[1], state_.flip_count, cpu.pc);
            }
            if (outputs[2] != 0) {
                memory.write64(outputs[2], state_.last_flip, cpu.pc);
            }
            if (outputs[3] != 0) {
                memory.write64(outputs[3], state_.last_vsync, cpu.pc);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetContextState",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const uint32_t next = cpu.gpr[3];
            if (next != 0) {
                memory.validate_range(next, 0xA100, cpu.pc,
                                      MemoryAccess::read);
            }
            const uint32_t prev = state_.context_state_address;
            if (next != prev) {
                copy_context_fields(state_, context_snapshots_[prev]);
                nl_gx2_bindings_save_context(bindings_.get(), prev);
                if (auto it = context_snapshots_.find(next);
                    it != context_snapshots_.end()) {
                    copy_context_fields(it->second, state_);
                    nl_gx2_bindings_load_context(bindings_.get(), next);
                }
                state_.context_state_address = next;
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2Init", [this](CPUContext& cpu, GuestMemory&) {
            auto pending = parse_init(memory_, cpu.gpr[3], cpu.pc);
            nl_gx2_bindings_clear(bindings_.get());
            context_snapshots_.clear();
            state_ = pending;
            return HleAction::return_to_lr;
        });
    const auto call_handler = [this](CPUContext& cpu, GuestMemory&) {
        memory_.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                               MemoryAccess::read);
        if (std::getenv("NWIIU_DL_TRACE") != nullptr) {
            std::fprintf(stderr, "DLCALL address=%08X size=%u\n", cpu.gpr[3],
                         cpu.gpr[4]);
        }
        call_display_list(cpu.gpr[3], cpu.gpr[4], cpu.pc);
        return HleAction::return_to_lr;
    };
    runtime.register_handler("gx2", "GX2CallDisplayList", call_handler);
    runtime.register_handler("gx2", "GX2DirectCallDisplayList",
                             call_handler);
    runtime.register_handler(
        "gx2", "GX2BeginDisplayListEx",
        [this](CPUContext& cpu, GuestMemory&) {
            if (cpu.gpr[4] > 0x10000000u) {
                std::fprintf(stderr,
                             "INVALIDDL address=%08X size=%08X lr=%08X\n",
                             cpu.gpr[3], cpu.gpr[4], cpu.lr);
            }
            memory_.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                                   MemoryAccess::write);
            auto& display_list = current_display_list();
            const uint32_t core =
                machine_ == nullptr ? 0 : machine_->current_core_id();
            if (!display_list.active && machine_ != nullptr) {
                machine_->pin_current_core();
            }
            if (display_list.active) {
                if (display_list.depth == display_list.stack.size()) {
                    throw GuestFault("GX2 display list nesting too deep",
                                     cpu.gpr[3], cpu.gpr[4], cpu.pc,
                                     MemoryAccess::write);
                }
                display_list.stack[display_list.depth++] = {
                    display_list.address,
                    display_list.capacity,
                    display_list.size,
                    display_list.profiling};
            }
            nl_gx2_display_lists_begin(display_lists_store_.get(), core,
                                       display_list.active);
            display_list.active = true;
            display_list.address = cpu.gpr[3];
            display_list.capacity = cpu.gpr[4];
            display_list.size = 0;
            display_list.profiling = cpu.gpr[5] != 0;
            if (std::getenv("NWIIU_DL_TRACE") != nullptr) {
                std::fprintf(stderr, "DLBEGIN address=%08X capacity=%u\n",
                             cpu.gpr[3], cpu.gpr[4]);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2GetCurrentDisplayList",
        [this](CPUContext& cpu, GuestMemory&) {
            auto& display_list = current_display_list();
            if (!display_list.active) {
                cpu.gpr[3] = 0;
                return HleAction::return_to_lr;
            }
            const uint32_t out_address = cpu.gpr[3];
            const uint32_t out_capacity = cpu.gpr[4];
            if (out_address != 0) {
                memory_.validate_range(out_address, 4, cpu.pc,
                                       MemoryAccess::write);
            }
            if (out_capacity != 0) {
                memory_.validate_range(out_capacity, 4, cpu.pc,
                                       MemoryAccess::write);
            }
            if (out_address != 0) {
                write_be32(memory_, out_address, display_list.address, cpu.pc);
            }
            if (out_capacity != 0) {
                write_be32(memory_, out_capacity, display_list.capacity,
                           cpu.pc);
            }
            cpu.gpr[3] = 1;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2EndDisplayList",
        [this](CPUContext& cpu, GuestMemory&) {
            auto& display_list = current_display_list();
            const uint32_t size = display_list.size;
            if (size > 0x100000u &&
                std::getenv("NWIIU_POOL_TRACE") != nullptr) {
                std::fprintf(stderr,
                             "LARGEDL address=%08X capacity=%08X size=%08X\n",
                             display_list.address, display_list.capacity,
                             size);
            }
            const uint32_t core =
                machine_ == nullptr ? 0 : machine_->current_core_id();
            const bool nested = display_list.depth != 0;
            const uint32_t id = nl_gx2_display_lists_end(
                display_lists_store_.get(), core, display_list.address, size,
                nested);
            for (uint32_t offset = 0; offset < size;
                 offset += kDisplayListCommandTokenSize) {
                memory_.write32(display_list.address + offset, id, cpu.pc);
            }
            if (std::getenv("NWIIU_DL_TRACE") != nullptr) {
                std::fprintf(stderr, "DLEND size=%u\n", size);
            }
            if (nested) {
                const auto outer = display_list.stack[--display_list.depth];
                display_list.address = outer.address;
                display_list.capacity = outer.capacity;
                display_list.size = outer.size;
                display_list.profiling = outer.profiling;
            } else {
                display_list.active = false;
                display_list.address = 0;
                display_list.capacity = 0;
                display_list.size = 0;
                display_list.profiling = false;
                if (machine_ != nullptr) {
                    machine_->unpin_current_core();
                }
            }
            cpu.gpr[3] = size;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetVertexShader",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], 0x134, cpu.pc,
                                   MemoryAccess::read);
            state_.vertex_shader_address = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPixelShader",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], 0xE8, cpu.pc,
                                   MemoryAccess::read);
            state_.pixel_shader_address = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetFetchShader",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], 0x20, cpu.pc,
                                   MemoryAccess::read);
            state_.fetch_shader_address = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPixelSampler",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t id = cpu.gpr[4];
            if (id >= state_.pixel_sampler_addresses.size()) {
                throw GuestFault("invalid GX2 pixel sampler id", id, 4,
                                 cpu.pc, MemoryAccess::read);
            }
            memory_.validate_range(cpu.gpr[3], 0x0C, cpu.pc,
                                   MemoryAccess::read);
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_bindings_set_sampler(bindings_.get(), console,
                                                   true, id, cpu.gpr[3]);
            });
            state_.pixel_sampler_addresses[id] = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetVertexSampler",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t id = cpu.gpr[4];
            if (id >= state_.vertex_sampler_addresses.size()) {
                throw GuestFault("invalid GX2 vertex sampler id", id, 4,
                                 cpu.pc, MemoryAccess::read);
            }
            memory_.validate_range(cpu.gpr[3], 0x0C, cpu.pc,
                                   MemoryAccess::read);
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_bindings_set_sampler(bindings_.get(), console,
                                                   false, id, cpu.gpr[3]);
            });
            state_.vertex_sampler_addresses[id] = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcColorBufferAuxInfo",
        [this](CPUContext& cpu, GuestMemory&) {
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_calc_color_buffer_aux_info(
                    console, cpu.gpr[3], cpu.gpr[4], cpu.gpr[5]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcDepthBufferHiZInfo",
        [this](CPUContext& cpu, GuestMemory&) {
            calc_depth_buffer_hiz_info(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcSurfaceSizeAndAlignment",
        [this](CPUContext& cpu, GuestMemory&) {
            calc_surface_size_and_alignment(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetSurfaceSwizzle",
        [this](CPUContext& cpu, GuestMemory&) {
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_set_surface_swizzle(console, cpu.gpr[3],
                                                  cpu.gpr[4]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CopySurface", [this](CPUContext& cpu, GuestMemory&) {
            copy_guest_surface(memory_, {cpu.gpr[3], cpu.gpr[4], cpu.gpr[5]},
                               {cpu.gpr[6], cpu.gpr[7], cpu.gpr[8]}, cpu.pc);
            state_.last_surface_copy = {true,
                                        {cpu.gpr[3], cpu.gpr[4], cpu.gpr[5],
                                         cpu.gpr[6], cpu.gpr[7], cpu.gpr[8]}};
            notify(Gx2Event::copy_surface);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2ResolveAAColorBuffer",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.last_surface_copy = {true,
                                        {cpu.gpr[3], 0, 0,
                                         cpu.gpr[4], cpu.gpr[5], cpu.gpr[6]}};
            notify(Gx2Event::copy_surface);
            return HleAction::return_to_lr;
        });
    for (const char* symbol :
         {"GX2ExpandAAColorBuffer", "GX2ExpandColorBuffer",
          "GX2ExpandDepthBuffer"}) {
        runtime.register_handler(
            "gx2", symbol,
            [](CPUContext&, GuestMemory&) {
                return HleAction::return_to_lr;
            });
    }
    runtime.register_handler(
        "gx2", "GX2InitDepthBufferHiZEnable",
        [this](CPUContext& cpu, GuestMemory&) {
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_init_depth_buffer_hiz_enable(
                    console, cpu.gpr[3], cpu.gpr[4] != 0);
            });
            return HleAction::return_to_lr;
        });
    const auto shader_gprs = [this](CPUContext& cpu, GuestMemory&) {
        uint32_t value = 0;
        with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
            return nl_gx2_shader_gprs(console, cpu.gpr[3], &value);
        });
        cpu.gpr[3] = value;
        return HleAction::return_to_lr;
    };
    for (const char* symbol : std::array{
             "GX2GetPixelShaderGPRs", "GX2GetVertexShaderGPRs",
             "GX2GetGeometryShaderGPRs"}) {
        runtime.register_handler("gx2", symbol, shader_gprs);
    }
    const auto shader_stack_entries = [this](CPUContext& cpu, GuestMemory&) {
        uint32_t value = 0;
        with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
            return nl_gx2_shader_stack_entries(console, cpu.gpr[3], &value);
        });
        cpu.gpr[3] = value;
        return HleAction::return_to_lr;
    };
    for (const char* symbol : std::array{
             "GX2GetPixelShaderStackEntries",
             "GX2GetVertexShaderStackEntries",
             "GX2GetGeometryShaderStackEntries"}) {
        runtime.register_handler("gx2", symbol, shader_stack_entries);
    }
    runtime.register_handler(
        "gx2", "GX2InitTextureRegs",
        [this](CPUContext& cpu, GuestMemory&) {
            init_texture_regs(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcTVSize", [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[6], 4, cpu.pc,
                                   MemoryAccess::write);
            memory_.validate_range(cpu.gpr[7], 4, cpu.pc,
                                   MemoryAccess::write);
            const NlScanBuffer layout = scan_buffer(
                nl_tv_scan_buffer, "GX2CalcTVSize", cpu.gpr[3],
                cpu.gpr[4], cpu.gpr[5], cpu.pc);
            write_be32(memory_, cpu.gpr[6], layout.size, cpu.pc);
            write_be32(memory_, cpu.gpr[7], layout.alignment, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcDRCSize", [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[6], 4, cpu.pc,
                                   MemoryAccess::write);
            memory_.validate_range(cpu.gpr[7], 4, cpu.pc,
                                   MemoryAccess::write);
            const NlScanBuffer layout = scan_buffer(
                nl_gamepad_scan_buffer, "GX2CalcDRCSize", cpu.gpr[3],
                cpu.gpr[4], cpu.gpr[5], cpu.pc);
            write_be32(memory_, cpu.gpr[6], layout.size, cpu.pc);
            write_be32(memory_, cpu.gpr[7], layout.alignment, cpu.pc);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetTVBuffer", [this](CPUContext& cpu, GuestMemory&) {
            const NlScanBuffer layout = scan_buffer(
                nl_tv_scan_buffer, "GX2SetTVBuffer", cpu.gpr[5],
                cpu.gpr[6], cpu.gpr[7], cpu.pc);
            if (cpu.gpr[4] != layout.size) {
                throw GuestFault("invalid GX2 TV scan-buffer size", cpu.gpr[3],
                                 cpu.gpr[4], cpu.pc, MemoryAccess::write);
            }
            memory_.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                                   MemoryAccess::write);
            state_.tv_scan_buffer = {
                true,         cpu.gpr[3],   cpu.gpr[4],
                cpu.gpr[5],   cpu.gpr[6],   cpu.gpr[7],
                layout.width, layout.height, layout.width,
            };
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDRCBuffer", [this](CPUContext& cpu, GuestMemory&) {
            const NlScanBuffer layout = scan_buffer(
                nl_gamepad_scan_buffer, "GX2SetDRCBuffer", cpu.gpr[5],
                cpu.gpr[6], cpu.gpr[7], cpu.pc);
            if (cpu.gpr[4] != layout.size) {
                throw GuestFault("invalid GX2 DRC scan-buffer size", cpu.gpr[3],
                                 cpu.gpr[4], cpu.pc, MemoryAccess::write);
            }
            memory_.validate_range(cpu.gpr[3], cpu.gpr[4], cpu.pc,
                                   MemoryAccess::write);
            state_.drc_scan_buffer = {
                true,       cpu.gpr[3], cpu.gpr[4], cpu.gpr[5], cpu.gpr[6],
                cpu.gpr[7], 854,        480,        layout.width,
            };
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetTVEnable", [this](CPUContext& cpu, GuestMemory&) {
            state_.tv_enabled = cpu.gpr[3] != 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDRCEnable", [this](CPUContext& cpu, GuestMemory&) {
            state_.drc_enabled = cpu.gpr[3] != 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CopyColorBufferToScanBuffer",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t target = cpu.gpr[4];
            if (target != 1 && target != 4) {
                throw GuestFault("invalid GX2 scan target", target, 4, cpu.pc,
                                 MemoryAccess::read);
            }
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_mark_color_buffer_copied(console, cpu.gpr[3]);
            });
            if (!gpu_surfaces_) {
                copy_color_buffer_to_scan(cpu.gpr[3],
                                          target == 1 ? state_.tv_scan_buffer
                                                      : state_.drc_scan_buffer,
                                          cpu.pc);
            }
            state_.last_scan_copy = {true, {cpu.gpr[3], target}};
            ++state_.scan_copy_count;
            notify(Gx2Event::copy_scan_buffer);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2GetLastFrame", [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t target = cpu.gpr[3];
            if (target != kScanTargetTv && target != kScanTargetDrc) {
                throw GuestFault("invalid GX2 scan target", target, 4, cpu.pc,
                                 MemoryAccess::read);
            }
            const auto& scan = target == kScanTargetTv
                                   ? state_.tv_scan_buffer
                                   : state_.drc_scan_buffer;
            cpu.gpr[3] = describe_last_frame(memory_, scan, cpu) ? 1 : 0;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetTVScale", [this](CPUContext& cpu, GuestMemory&) {
            state_.tv_scale = {true, {cpu.gpr[3], cpu.gpr[4]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDRCScale", [this](CPUContext& cpu, GuestMemory&) {
            state_.drc_scale = {true, {cpu.gpr[3], cpu.gpr[4]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetSwapInterval", [this](CPUContext& cpu, GuestMemory&) {
            state_.swap_interval = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2GetSwapInterval", [this](CPUContext& cpu, GuestMemory&) {
            cpu.gpr[3] = state_.swap_interval;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2TempGetGPUVersion",
        [](CPUContext& cpu, GuestMemory&) {
            // Decaf gx2_temp.cpp: GX2TempGetGPUVersion() returns literal 2
            // (GPU7/Latte revision). WUT gx2/temp.h: no args, no out pointer.
            cpu.gpr[3] = 2;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2Invalidate", [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t mode = cpu.gpr[3];
            const uint32_t buffer = cpu.gpr[4];
            const uint32_t size = cpu.gpr[5];
            bool active = false;
            uint32_t aligned = 0;
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_validate_invalidate(console, mode, buffer, size,
                                                  &active, &aligned);
            });
            if (!active) {
                return HleAction::return_to_lr;
            }
            state_.last_invalidate = {
                true, state_.last_invalidate.count + 1, mode, buffer, size,
                aligned};
            if (size != 0) {
                pending_texture_invalidates_.emplace_back(buffer, size);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcFetchShaderSizeEx",
        [](CPUContext& cpu, GuestMemory&) {
            // Pure sizing calculator: attribs=r3, type=r4, mode=r5. No guest
            // memory access. Only the NoTessellation path is reached by the
            // title; tessellated fetch shaders are unimplemented and must
            // fault loudly rather than return an unverified size.
            const uint32_t type = cpu.gpr[4];
            if (type != 0) {
                throw GuestFault("unsupported GX2 tessellated fetch-shader type",
                                 type, 4, cpu.pc, MemoryAccess::read);
            }
            cpu.gpr[3] = nl_gx2_calc_fetch_shader_size(cpu.gpr[3]);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitFetchShaderEx",
        [this](CPUContext& cpu, GuestMemory&) {
            init_fetch_shader(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSampler",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerClamping",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_clamping(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerXYFilter",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_xy_filter(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerZMFilter",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_zm_filter(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerLOD",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_lod(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerDepthCompare",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_depth_compare(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitSamplerBorderType",
        [this](CPUContext& cpu, GuestMemory&) {
            init_sampler_border_type(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcGeometryShaderInputRingBufferSize",
        [](CPUContext& cpu, GuestMemory&) {
            // Decaf gx2_shaders.cpp: returns ringItemSize * 16384 (uint32_t).
            // Pure calculator, no guest memory access.
            cpu.gpr[3] = cpu.gpr[3] * 16384u;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2CalcGeometryShaderOutputRingBufferSize",
        [](CPUContext& cpu, GuestMemory&) {
            // Decaf gx2_shaders.cpp: returns ringItemSize * 16384 (uint32_t),
            // identical to the input ring calculator. No guest memory access.
            cpu.gpr[3] = cpu.gpr[3] * 16384u;
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2GetContextStateDisplayList",
        [this](CPUContext& cpu, GuestMemory&) {
            get_context_state_display_list(memory_, cpu);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDepthStencilControl",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<13>(cpu, memory_);
            state_.depth_stencil = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDepthOnlyControl",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const auto args = integer_arguments<3>(cpu, memory);
            // The whole register is rewritten, so stencil testing ends.
            state_.depth_stencil = {true, {args[0], args[1], args[2]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetCullOnlyControl",
        [this](CPUContext& cpu, GuestMemory& memory) {
            const auto args = integer_arguments<3>(cpu, memory);
            // The whole register is rewritten: polygon mode and offsets clear.
            state_.polygon_control = {true, {args[0], args[1], args[2]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPrimitiveRestartIndex",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.primitive_restart_index = {true, {cpu.gpr[3]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetTVGamma", [this](CPUContext& cpu, GuestMemory&) {
            state_.tv_gamma = {true, float_arguments<1>(cpu)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDRCGamma", [this](CPUContext& cpu, GuestMemory&) {
            state_.drc_gamma = {true, float_arguments<1>(cpu)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2QueryBeginConditionalRender",
        [this](CPUContext& cpu, GuestMemory& memory) {
            state_.conditional_render = {
                true, integer_arguments<4>(cpu, memory)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2QueryEndConditionalRender",
        [this](CPUContext&, GuestMemory&) {
            state_.conditional_render = {};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDefaultState", [this](CPUContext&, GuestMemory&) {
            apply_default_state(state_);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetStencilMask",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<6>(cpu, memory_);
            state_.stencil_mask = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPolygonControl",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<9>(cpu, memory_);
            state_.polygon_control = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPolygonOffset",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.polygon_offset = {true, float_arguments<5>(cpu)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetShaderModeEx",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.shader_mode = {true, integer_arguments<7>(cpu, memory_)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetVertexUniformReg",
        [this](CPUContext& cpu, GuestMemory&) {
            set_uniform_registers(memory_, cpu, state_.vertex_uniform_registers,
                                  state_.vertex_uniforms_valid);
            if (std::getenv("NWIIU_UNIFORM_TRACE") != nullptr &&
                cpu.gpr[3] < 20 && cpu.gpr[3] + cpu.gpr[4] > 12) {
                std::fprintf(
                    stderr,
                    "VS-UNIFORM draw#%llu lr=%08X data=%08X offset=%u count=%u "
                    "c3=%08X,%08X,%08X,%08X c4=%08X,%08X,%08X,%08X\n",
                    static_cast<unsigned long long>(state_.draw_count),
                    cpu.lr, cpu.gpr[5], cpu.gpr[3], cpu.gpr[4],
                    state_.vertex_uniform_registers[12],
                    state_.vertex_uniform_registers[13],
                    state_.vertex_uniform_registers[14],
                    state_.vertex_uniform_registers[15],
                    state_.vertex_uniform_registers[16],
                    state_.vertex_uniform_registers[17],
                    state_.vertex_uniform_registers[18],
                    state_.vertex_uniform_registers[19]);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPixelUniformReg",
        [this](CPUContext& cpu, GuestMemory&) {
            set_uniform_registers(memory_, cpu, state_.pixel_uniform_registers,
                                  state_.pixel_uniforms_valid);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetVertexUniformBlock",
        [this](CPUContext& cpu, GuestMemory&) {
            bind_uniform_block(memory_, cpu, state_.vertex_uniform_blocks);
            if (std::getenv("NWIIU_UNIFORM_TRACE") != nullptr) {
                std::fprintf(stderr,
                             "VS-BLOCK draw#%llu index=%u size=%u address=%08X",
                             static_cast<unsigned long long>(state_.draw_count),
                             cpu.gpr[3], cpu.gpr[4], cpu.gpr[5]);
                const uint32_t count = std::min<uint32_t>(cpu.gpr[4] / 4, 24);
                for (uint32_t index = 0; index < count; ++index) {
                    std::fprintf(stderr, " %08X",
                                 read_be32(memory_, cpu.gpr[5] + index * 4,
                                           cpu.pc));
                }
                std::fputc('\n', stderr);
            }
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPixelUniformBlock",
        [this](CPUContext& cpu, GuestMemory&) {
            bind_uniform_block(memory_, cpu, state_.pixel_uniform_blocks);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetGeometryUniformBlock",
        [](CPUContext&, GuestMemory&) {
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetPixelTexture",
        [this](CPUContext& cpu, GuestMemory&) {
            bind_texture(memory_, cpu, state_.pixel_texture_addresses,
                         bindings_.get(), true);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetVertexTexture",
        [this](CPUContext& cpu, GuestMemory&) {
            bind_texture(memory_, cpu, state_.vertex_texture_addresses,
                         bindings_.get(), false);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetAttribBuffer",
        [this](CPUContext& cpu, GuestMemory&) {
            bind_attrib_buffer(memory_, cpu, state_.attribute_buffers);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2DrawEx",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.last_draw = {true, false, cpu.gpr[3], cpu.gpr[4], 0, 0,
                                cpu.gpr[5], cpu.gpr[6]};
            ++state_.draw_count;
            notify(Gx2Event::draw);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2DrawIndexedEx",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t count = cpu.gpr[4];
            const uint32_t index_type = cpu.gpr[5];
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_validate_indexed_draw(console, count, index_type,
                                                    cpu.gpr[6]);
            });
            state_.last_draw = {true, true, cpu.gpr[3], count, index_type,
                                cpu.gpr[6], cpu.gpr[7], cpu.gpr[8]};
            ++state_.draw_count;
            notify(Gx2Event::draw);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetColorControl",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<4>(cpu, memory_);
            state_.color_control = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetBlendControl",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<8>(cpu, memory_);
            if (args[0] >= state_.blend_controls.size()) {
                throw GuestFault("invalid GX2 render target", args[0], 4,
                                 cpu.pc, MemoryAccess::read);
            }
            state_.blend_controls[args[0]] = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitDepthBufferRegs",
        [this](CPUContext& cpu, GuestMemory&) {
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_init_depth_buffer_regs(console, cpu.gpr[3]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetDepthBuffer",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], kDepthBufferSize, cpu.pc,
                                   MemoryAccess::read);
            state_.depth_buffer_address = cpu.gpr[3];
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2ClearColor",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], kColorBufferSize, cpu.pc,
                                   MemoryAccess::read);
            const auto color = float_arguments<4>(cpu);
            if (!gpu_surfaces_) {
                clear_color_surface(memory_, cpu.gpr[3], color, cpu.pc);
            }
            state_.last_color_clear =
                {true, {cpu.gpr[3], color[0], color[1], color[2], color[3]}};
            ++state_.color_clear_count;
            notify(Gx2Event::clear_color);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2ClearBuffersEx",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], kColorBufferSize, cpu.pc,
                                   MemoryAccess::read);
            memory_.validate_range(cpu.gpr[4], kDepthBufferSize, cpu.pc,
                                   MemoryAccess::read);
            const auto values = float_arguments<5>(cpu);
            if (!gpu_surfaces_) {
                clear_color_surface(
                    memory_, cpu.gpr[3],
                    {values[0], values[1], values[2], values[3]}, cpu.pc);
            }
            state_.last_color_clear =
                {true,
                 {cpu.gpr[3], values[0], values[1], values[2], values[3]}};
            ++state_.color_clear_count;
            notify(Gx2Event::clear_color);
            state_.last_depth_stencil_clear =
                {true, {cpu.gpr[4], values[4], cpu.gpr[5] & 0xFFu,
                        cpu.gpr[6]}};
            ++state_.depth_stencil_clear_count;
            notify(Gx2Event::clear_depth_stencil);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2ClearDepthStencilEx",
        [this](CPUContext& cpu, GuestMemory&) {
            memory_.validate_range(cpu.gpr[3], kDepthBufferSize, cpu.pc,
                                   MemoryAccess::read);
            state_.last_depth_stencil_clear =
                {true, {cpu.gpr[3], float_arguments<1>(cpu)[0],
                        cpu.gpr[4] & 0xFFu, cpu.gpr[5]}};
            ++state_.depth_stencil_clear_count;
            notify(Gx2Event::clear_depth_stencil);
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetClearDepthStencil",
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t depth_bits = float_arguments<1>(cpu)[0];
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_set_clear_depth_stencil(
                    console, cpu.gpr[3], depth_bits, cpu.gpr[4]);
            });
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2InitColorBufferRegs",
        [this](CPUContext& cpu, GuestMemory&) {
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_init_color_buffer_regs(console, cpu.gpr[3]);
            });
            return HleAction::return_to_lr;
        });
    const auto set_color_buffer =
        [this](CPUContext& cpu, GuestMemory&) {
            const uint32_t address = cpu.gpr[3];
            const uint32_t target = cpu.gpr[4];
            if (target >= state_.color_buffers.size()) {
                throw GuestFault("invalid GX2 render target", target, 4,
                                 cpu.pc, MemoryAccess::read);
            }
            memory_.validate_range(address, kColorBufferSize, cpu.pc,
                                   MemoryAccess::read);
            state_.color_buffers[target] = {true, {address, target}};
            return HleAction::return_to_lr;
        };
    runtime.register_handler(
        "gx2", "GX2SetColorBufferRegs", set_color_buffer);
    runtime.register_handler(
        "gx2", "GX2SetColorBuffer", set_color_buffer);
    runtime.register_handler(
        "gx2", "GX2SetBlendConstantColor",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = float_arguments<4>(cpu);
            state_.blend_constant = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetViewport",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.viewport = {true, float_arguments<6>(cpu)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetScissor",
        [this](CPUContext& cpu, GuestMemory&) {
            state_.scissor = {true, integer_arguments<4>(cpu, memory_)};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetAlphaTest",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto reference = float_arguments<1>(cpu);
            state_.alpha_test =
                {true, {cpu.gpr[3], cpu.gpr[4], reference[0]}};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetTargetChannelMasks",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<8>(cpu, memory_);
            state_.target_channel_masks = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetAlphaToMask",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto args = integer_arguments<2>(cpu, memory_);
            state_.alpha_to_mask = {true, args};
            return HleAction::return_to_lr;
        });
    runtime.register_handler(
        "gx2", "GX2SetupContextStateEx",
        [this](CPUContext& cpu, GuestMemory&) {
            const auto address = cpu.gpr[3];
            const auto flags = cpu.gpr[4];
            with_gx2(memory_, cpu.pc, [&](NlConsole* console) {
                return nl_gx2_setup_context_state_ex(console, address, flags);
            });
            const uint32_t prev = state_.context_state_address;
            if (address != prev) {
                copy_context_fields(state_, context_snapshots_[prev]);
                nl_gx2_bindings_save_context(bindings_.get(), prev);
            }
            const Gx2State blank{};
            copy_context_fields(blank, state_);
            nl_gx2_bindings_reset_current(bindings_.get());
            apply_default_state(state_);
            state_.context_state_address = address;
            copy_context_fields(state_, context_snapshots_[address]);
            nl_gx2_bindings_save_context(bindings_.get(), address);
            state_.context_setup = {true, {address, flags}};
            return HleAction::return_to_lr;
        });
    register_register_setters(runtime);
    for (const char* symbol :
         {"GX2SetGeometrySampler",
          "GX2SetGeometrySamplerBorderColor", "GX2SetGeometryShader",
          "GX2SetGeometryShaderInputRingBuffer",
          "GX2SetGeometryShaderOutputRingBuffer", "GX2SetGeometryTexture",
          "GX2SetLineWidth",
          "GX2SetMaxTessellationLevel",
          "GX2SetMinTessellationLevel",
          "GX2SetPixelSamplerBorderColor",
          "GX2SetPointLimits", "GX2SetPointSize",
          "GX2SetRasterizerClipControl",
          "GX2SetRasterizerClipControlEx",
          "GX2SetRasterizerClipControlHalfZ",
          "GX2SetHiStencilInfo",
          "GX2SetSpecialState",
          "GX2SetStreamOutEnable",
          "GX2SetTessellation",
          "GX2SetTessellationMode",
          "GX2SetVertexSamplerBorderColor"}) {
        runtime.register_handler(
            "gx2", symbol,
            [](CPUContext&, GuestMemory&) {
                return HleAction::return_to_lr;
            });
    }
}
} // namespace nwii::runtime
