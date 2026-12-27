//! GX2 register packing, surface setup, command classification, and context
//! state helpers shared with the runtime.

mod bindings;
mod buffers;
mod commands;
mod display_list;
mod fetch_shader;
mod ffi;
mod init;
mod memory;
mod sampler;
mod state;
mod texture;

pub use bindings::{SAMPLER_UNITS, StageBindings, TEXTURE_UNITS};
pub use state::NlDefaultState;

pub use buffers::{
    NlScanTarget, calc_depth_buffer_hiz_info, calc_surface_size_and_alignment,
    clear_color_surface, copy_color_buffer_to_scan, get_context_state_display_list,
    init_color_buffer_regs, init_depth_buffer_regs, setup_context_state_ex,
};
pub use commands::{
    decode_alpha_test_reg, decode_blend_control_reg, decode_color_control_reg,
    decode_depth_control_reg, decode_polygon_control_reg, gx2_command_struct_size,
    is_gx2_gpu_command,
};
pub use display_list::{DisplayLists, NlPayloadKind, ReplayDispatch};
pub use fetch_shader::{calc_fetch_shader_size, init_fetch_shader};
pub use init::{NlGx2InitParams, parse_init};
pub use sampler::{
    init_sampler, init_sampler_border_type, init_sampler_clamping, init_sampler_depth_compare,
    init_sampler_lod, init_sampler_xy_filter, init_sampler_zm_filter,
};
pub use texture::{describe_last_frame, init_texture_regs};
