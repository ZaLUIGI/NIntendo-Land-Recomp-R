//! Everything the title has set on the graphics processor. The runtime reads
//! these structures through its own declarations of the same layout.

use crate::buffers::ScanTarget;
use crate::init::InitParams;
use crate::state::{self, UNIFORM_REG_COUNT};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlGx2Scalar<const N: usize> {
    pub valid: bool,
    pub args: [u32; N],
}

impl<const N: usize> Default for NlGx2Scalar<N> {
    fn default() -> Self {
        Self {
            valid: false,
            args: [0; N],
        }
    }
}

impl<const N: usize> NlGx2Scalar<N> {
    pub fn set(&mut self, args: [u32; N]) {
        *self = Self { valid: true, args };
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2ScanBuffer {
    pub valid: bool,
    pub address: u32,
    pub size: u32,
    pub mode: u32,
    pub format: u32,
    pub buffering: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
}

impl NlGx2ScanBuffer {
    pub(crate) fn target(&self) -> ScanTarget {
        ScanTarget {
            valid: self.valid,
            address: self.address,
            size: self.size,
            width: self.width,
            height: self.height,
            pitch: self.pitch,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2AttribBuffer {
    pub valid: bool,
    pub address: u32,
    pub size: u32,
    pub stride: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2UniformBlock {
    pub valid: bool,
    pub address: u32,
    pub size: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2Draw {
    pub valid: bool,
    pub indexed: bool,
    pub mode: u32,
    pub count: u32,
    pub index_type: u32,
    pub indices: u32,
    pub offset: u32,
    pub instances: u32,
}

/// A display list set aside while another is recorded inside it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2DisplayList {
    pub address: u32,
    pub capacity: u32,
    pub size: u32,
    pub profiling: bool,
}

/// What one core is recording.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2DisplayListContext {
    pub active: bool,
    pub address: u32,
    pub capacity: u32,
    pub size: u32,
    pub profiling: bool,
    pub stack: [NlGx2DisplayList; 4],
    pub depth: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NlGx2Invalidate {
    pub valid: bool,
    pub count: u32,
    pub mode: u32,
    pub buffer: u32,
    pub size: u32,
    pub aligned_size: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlGx2State {
    pub initialized: bool,
    pub main_core_id: u32,
    pub command_buffer_base: u32,
    pub command_buffer_size: u32,
    pub app_io_stack_base: u32,
    pub app_io_stack_size: u32,
    pub argc: u32,
    pub argv: u32,
    pub profile_mode: u32,
    pub toss_stage: u32,
    pub events_initialized: bool,
    pub flip_callback_installed: bool,
    pub command_buffer_pool_initialized: bool,
    pub default_state_initialized: bool,
    pub flush_count: u32,
    pub depth_stencil: NlGx2Scalar<13>,
    pub stencil_mask: NlGx2Scalar<6>,
    pub polygon_control: NlGx2Scalar<9>,
    /// Register values: front scale and offset, the same for the back, clamp.
    pub polygon_offset: NlGx2Scalar<5>,
    pub shader_mode: NlGx2Scalar<7>,
    pub vertex_uniforms_valid: bool,
    pub pixel_uniforms_valid: bool,
    pub vertex_uniform_registers: [u32; 1024],
    pub pixel_uniform_registers: [u32; 1024],
    pub vertex_uniform_blocks: [NlGx2UniformBlock; 16],
    pub pixel_uniform_blocks: [NlGx2UniformBlock; 16],
    pub color_control: NlGx2Scalar<4>,
    pub blend_controls: [NlGx2Scalar<8>; 8],
    pub color_buffers: [NlGx2Scalar<2>; 8],
    pub depth_buffer_address: u32,
    pub last_color_clear: NlGx2Scalar<5>,
    pub color_clear_count: u64,
    pub last_depth_stencil_clear: NlGx2Scalar<4>,
    pub depth_stencil_clear_count: u64,
    /// Source surface, level, slice, then the destination's.
    pub last_surface_copy: NlGx2Scalar<6>,
    pub blend_constant: NlGx2Scalar<4>,
    pub alpha_test: NlGx2Scalar<3>,
    pub target_channel_masks: NlGx2Scalar<8>,
    pub alpha_to_mask: NlGx2Scalar<2>,
    pub context_setup: NlGx2Scalar<2>,
    pub viewport: NlGx2Scalar<6>,
    pub scissor: NlGx2Scalar<4>,
    pub primitive_restart_index: NlGx2Scalar<1>,
    pub tv_gamma: NlGx2Scalar<1>,
    pub drc_gamma: NlGx2Scalar<1>,
    pub conditional_render: NlGx2Scalar<4>,
    pub context_state_address: u32,
    pub tv_scan_buffer: NlGx2ScanBuffer,
    pub drc_scan_buffer: NlGx2ScanBuffer,
    pub tv_enabled: bool,
    pub drc_enabled: bool,
    pub last_scan_copy: NlGx2Scalar<2>,
    pub scan_copy_count: u64,
    pub tv_scale: NlGx2Scalar<2>,
    pub drc_scale: NlGx2Scalar<2>,
    pub swap_interval: u32,
    pub vsync_wait_count: u64,
    pub swap_count: u32,
    pub flip_count: u32,
    pub last_flip: u64,
    pub last_vsync: u64,
    pub display_lists: [NlGx2DisplayListContext; 3],
    pub vertex_shader_address: u32,
    pub pixel_shader_address: u32,
    pub fetch_shader_address: u32,
    pub pixel_texture_addresses: [u32; 32],
    pub vertex_texture_addresses: [u32; 32],
    pub attribute_buffers: [NlGx2AttribBuffer; 16],
    pub draw_count: u64,
    pub last_draw: NlGx2Draw,
    pub pixel_sampler_addresses: [u32; 18],
    pub vertex_sampler_addresses: [u32; 18],
    pub last_invalidate: NlGx2Invalidate,
}

impl Default for NlGx2State {
    fn default() -> Self {
        Self {
            initialized: false,
            main_core_id: u32::MAX,
            command_buffer_base: 0,
            command_buffer_size: 0,
            app_io_stack_base: 0,
            app_io_stack_size: 0x1000,
            argc: 0,
            argv: 0,
            profile_mode: 0,
            toss_stage: 0,
            events_initialized: false,
            flip_callback_installed: false,
            command_buffer_pool_initialized: false,
            default_state_initialized: false,
            flush_count: 0,
            depth_stencil: Default::default(),
            stencil_mask: Default::default(),
            polygon_control: Default::default(),
            polygon_offset: Default::default(),
            shader_mode: Default::default(),
            vertex_uniforms_valid: false,
            pixel_uniforms_valid: false,
            vertex_uniform_registers: [0; UNIFORM_REG_COUNT],
            pixel_uniform_registers: [0; UNIFORM_REG_COUNT],
            vertex_uniform_blocks: Default::default(),
            pixel_uniform_blocks: Default::default(),
            color_control: Default::default(),
            blend_controls: Default::default(),
            color_buffers: Default::default(),
            depth_buffer_address: 0,
            last_color_clear: Default::default(),
            color_clear_count: 0,
            last_depth_stencil_clear: Default::default(),
            depth_stencil_clear_count: 0,
            last_surface_copy: Default::default(),
            blend_constant: Default::default(),
            alpha_test: Default::default(),
            target_channel_masks: Default::default(),
            alpha_to_mask: Default::default(),
            context_setup: Default::default(),
            viewport: Default::default(),
            scissor: Default::default(),
            primitive_restart_index: Default::default(),
            tv_gamma: Default::default(),
            drc_gamma: Default::default(),
            conditional_render: Default::default(),
            context_state_address: 0,
            tv_scan_buffer: Default::default(),
            drc_scan_buffer: Default::default(),
            tv_enabled: false,
            drc_enabled: false,
            last_scan_copy: Default::default(),
            scan_copy_count: 0,
            tv_scale: Default::default(),
            drc_scale: Default::default(),
            swap_interval: 1,
            vsync_wait_count: 0,
            swap_count: 0,
            flip_count: 0,
            last_flip: 0,
            last_vsync: 0,
            display_lists: Default::default(),
            vertex_shader_address: 0,
            pixel_shader_address: 0,
            fetch_shader_address: 0,
            pixel_texture_addresses: [0; 32],
            vertex_texture_addresses: [0; 32],
            attribute_buffers: Default::default(),
            draw_count: 0,
            last_draw: Default::default(),
            pixel_sampler_addresses: [0; 18],
            vertex_sampler_addresses: [0; 18],
            last_invalidate: Default::default(),
        }
    }
}

impl NlGx2State {
    /// The state `GX2Init` leaves behind.
    pub(crate) fn initialized(params: InitParams) -> Self {
        let mut state = Self {
            command_buffer_base: params.command_buffer_base,
            command_buffer_size: params.command_buffer_size,
            app_io_stack_base: params.app_io_stack_base,
            app_io_stack_size: params.app_io_stack_size,
            argc: params.argc,
            argv: params.argv,
            profile_mode: params.profile_mode,
            toss_stage: params.toss_stage,
            initialized: true,
            main_core_id: 1,
            events_initialized: true,
            flip_callback_installed: true,
            command_buffer_pool_initialized: true,
            flush_count: 1,
            ..Self::default()
        };
        state.apply_defaults();
        state
    }

    pub(crate) fn apply_defaults(&mut self) {
        let defaults = state::default_state();
        self.depth_stencil.set(defaults.depth_stencil);
        self.stencil_mask.set(defaults.stencil_mask);
        self.polygon_control.set(defaults.polygon_control);
        self.color_control.set(defaults.color_control);
        for (slot, control) in self.blend_controls.iter_mut().zip(defaults.blend_controls) {
            slot.set(control);
        }
        self.blend_constant.set(defaults.blend_constant);
        self.alpha_test.set(defaults.alpha_test);
        self.target_channel_masks.set(defaults.target_channel_masks);
        self.alpha_to_mask.set(defaults.alpha_to_mask);
        self.primitive_restart_index
            .set([defaults.primitive_restart_index]);
        self.default_state_initialized = true;
    }

    /// Takes over what belongs to a context state from `from`.
    pub(crate) fn copy_context(&mut self, from: &Self) {
        self.depth_stencil = from.depth_stencil;
        self.stencil_mask = from.stencil_mask;
        self.polygon_control = from.polygon_control;
        self.polygon_offset = from.polygon_offset;
        self.shader_mode = from.shader_mode;
        self.vertex_uniforms_valid = from.vertex_uniforms_valid;
        self.pixel_uniforms_valid = from.pixel_uniforms_valid;
        self.vertex_uniform_registers = from.vertex_uniform_registers;
        self.pixel_uniform_registers = from.pixel_uniform_registers;
        self.vertex_uniform_blocks = from.vertex_uniform_blocks;
        self.pixel_uniform_blocks = from.pixel_uniform_blocks;
        self.color_control = from.color_control;
        self.blend_controls = from.blend_controls;
        self.color_buffers = from.color_buffers;
        self.depth_buffer_address = from.depth_buffer_address;
        self.blend_constant = from.blend_constant;
        self.alpha_test = from.alpha_test;
        self.target_channel_masks = from.target_channel_masks;
        self.alpha_to_mask = from.alpha_to_mask;
        self.viewport = from.viewport;
        self.scissor = from.scissor;
        self.primitive_restart_index = from.primitive_restart_index;
        self.conditional_render = from.conditional_render;
        self.vertex_shader_address = from.vertex_shader_address;
        self.pixel_shader_address = from.pixel_shader_address;
        self.fetch_shader_address = from.fetch_shader_address;
        self.pixel_texture_addresses = from.pixel_texture_addresses;
        self.vertex_texture_addresses = from.vertex_texture_addresses;
        self.attribute_buffers = from.attribute_buffers;
        self.pixel_sampler_addresses = from.pixel_sampler_addresses;
        self.vertex_sampler_addresses = from.vertex_sampler_addresses;
    }
}
