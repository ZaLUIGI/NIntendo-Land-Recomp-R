//! What the C++ runtime calls into.

use crate::bindings::{SAMPLER_UNITS, StageBindings, TEXTURE_UNITS};
use crate::buffers::{self, NlScanTarget};
use crate::commands;
use crate::display_list::{DisplayLists, NlPayloadKind, ReplayDispatch};
use crate::fetch_shader;
use crate::init::{self, NlGx2InitParams};
use crate::sampler;
use crate::state::{self, NlDefaultState, UNIFORM_REG_COUNT};
use crate::texture;
use nl_guest::{NlConsole, NlText};
use std::ffi::c_void;

unsafe fn text<'a>(value: NlText) -> &'a str {
    unsafe { value.as_str() }.unwrap_or("")
}

/// # Safety
/// `symbol` must be null or valid UTF-8 for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_is_gpu_command(symbol: NlText) -> bool {
    commands::is_gx2_gpu_command(unsafe { text(symbol) })
}

/// # Safety
/// `symbol` must be null or valid UTF-8 for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_command_struct_size(symbol: NlText) -> u32 {
    commands::gx2_command_struct_size(unsafe { text(symbol) })
}

/// # Safety
/// `out` must be writable for 3 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_decode_alpha_test_reg(
    control: u32,
    reference: u32,
    out: *mut u32,
) {
    unsafe { out.cast::<[u32; 3]>().write(commands::decode_alpha_test_reg(control, reference)) };
}

/// # Safety
/// `out` must be writable for 8 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_decode_blend_control_reg(
    target: u32,
    value: u32,
    out: *mut u32,
) {
    unsafe { out.cast::<[u32; 8]>().write(commands::decode_blend_control_reg(target, value)) };
}

/// # Safety
/// `out` must be writable for 4 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_decode_color_control_reg(value: u32, out: *mut u32) {
    unsafe { out.cast::<[u32; 4]>().write(commands::decode_color_control_reg(value)) };
}

/// # Safety
/// `out` must be writable for 13 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_decode_depth_control_reg(value: u32, out: *mut u32) {
    unsafe { out.cast::<[u32; 13]>().write(commands::decode_depth_control_reg(value)) };
}

/// # Safety
/// `out` must be writable for 9 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_decode_polygon_control_reg(value: u32, out: *mut u32) {
    unsafe { out.cast::<[u32; 9]>().write(commands::decode_polygon_control_reg(value)) };
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_calc_fetch_shader_size(attribs: u32) -> u32 {
    fetch_shader::calc_fetch_shader_size(attribs)
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_fetch_shader(
    console: *mut NlConsole,
    fetch_shader: u32,
    buffer: u32,
    attrib_count: u32,
    attribs: u32,
    shader_type: u32,
    tess_mode: u32,
) -> bool {
    let memory = unsafe { &mut *console };
    fetch_shader::init_fetch_shader(
        memory,
        fetch_shader,
        buffer,
        attrib_count,
        attribs,
        shader_type,
        tess_mode,
    )
    .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler(
    console: *mut NlConsole,
    sampler: u32,
    clamp_mode: u32,
    min_mag_filter: u32,
) -> bool {
    sampler::init_sampler(unsafe { &mut *console }, sampler, clamp_mode, min_mag_filter).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_clamping(
    console: *mut NlConsole,
    sampler: u32,
    clamp_x: u32,
    clamp_y: u32,
    clamp_z: u32,
) -> bool {
    sampler::init_sampler_clamping(unsafe { &mut *console }, sampler, clamp_x, clamp_y, clamp_z)
        .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_xy_filter(
    console: *mut NlConsole,
    sampler: u32,
    filter_mag: u32,
    filter_min: u32,
    max_aniso: u32,
) -> bool {
    sampler::init_sampler_xy_filter(
        unsafe { &mut *console },
        sampler,
        filter_mag,
        filter_min,
        max_aniso,
    )
    .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_zm_filter(
    console: *mut NlConsole,
    sampler: u32,
    filter_z: u32,
    filter_mip: u32,
) -> bool {
    sampler::init_sampler_zm_filter(unsafe { &mut *console }, sampler, filter_z, filter_mip).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_lod(
    console: *mut NlConsole,
    sampler: u32,
    lod_min: f64,
    lod_max: f64,
    lod_bias: f64,
) -> bool {
    sampler::init_sampler_lod(unsafe { &mut *console }, sampler, lod_min, lod_max, lod_bias).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_depth_compare(
    console: *mut NlConsole,
    sampler: u32,
    depth_compare: u32,
) -> bool {
    sampler::init_sampler_depth_compare(unsafe { &mut *console }, sampler, depth_compare).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_sampler_border_type(
    console: *mut NlConsole,
    sampler: u32,
    border_type: u32,
) -> bool {
    sampler::init_sampler_border_type(unsafe { &mut *console }, sampler, border_type).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_texture_regs(console: *mut NlConsole, address: u32) -> bool {
    texture::init_texture_regs(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` and `scan` must be valid; `present` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_describe_last_frame(
    console: *mut NlConsole,
    texture: u32,
    scan: *const NlScanTarget,
    present: *mut bool,
) -> bool {
    match texture::describe_last_frame(unsafe { &mut *console }, texture, unsafe { &*scan }) {
        Ok(value) => {
            unsafe { present.write(value) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_calc_surface_size_and_alignment(
    console: *mut NlConsole,
    address: u32,
) -> bool {
    buffers::calc_surface_size_and_alignment(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_calc_depth_buffer_hiz_info(
    console: *mut NlConsole,
    depth_buffer: u32,
    out_size: u32,
    out_alignment: u32,
) -> bool {
    buffers::calc_depth_buffer_hiz_info(
        unsafe { &mut *console },
        depth_buffer,
        out_size,
        out_alignment,
    )
    .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_depth_buffer_regs(
    console: *mut NlConsole,
    address: u32,
) -> bool {
    buffers::init_depth_buffer_regs(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_color_buffer_regs(
    console: *mut NlConsole,
    address: u32,
) -> bool {
    buffers::init_color_buffer_regs(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` must be valid; `color` holds four float bit patterns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_clear_color_surface(
    console: *mut NlConsole,
    descriptor: u32,
    color: *const u32,
) -> bool {
    buffers::clear_color_surface(unsafe { &mut *console }, descriptor, unsafe {
        *color.cast()
    })
    .is_ok()
}

/// # Safety
/// `console` and `scan` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_copy_color_buffer_to_scan(
    console: *mut NlConsole,
    descriptor: u32,
    scan: *const NlScanTarget,
) -> bool {
    buffers::copy_color_buffer_to_scan(unsafe { &mut *console }, descriptor, unsafe { &*scan })
        .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_get_context_state_display_list(
    console: *mut NlConsole,
    state: u32,
    out_display_list: u32,
    out_size: u32,
) -> bool {
    buffers::get_context_state_display_list(
        unsafe { &mut *console },
        state,
        out_display_list,
        out_size,
    )
    .is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_setup_context_state_ex(
    console: *mut NlConsole,
    address: u32,
    flags: u32,
) -> bool {
    buffers::setup_context_state_ex(unsafe { &mut *console }, address, flags).is_ok()
}

/// # Safety
/// `console` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_parse_init(
    console: *mut NlConsole,
    attributes: u32,
    out: *mut NlGx2InitParams,
) -> bool {
    match init::parse_init(unsafe { &mut *console }, attributes) {
        Ok(params) => {
            unsafe { out.write(params) };
            true
        }
        Err(_) => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_display_lists_new() -> *mut DisplayLists {
    Box::into_raw(Box::default())
}

/// # Safety
/// `lists` must come from `nl_gx2_display_lists_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_display_lists_free(lists: *mut DisplayLists) {
    if !lists.is_null() {
        drop(unsafe { Box::from_raw(lists) });
    }
}

/// # Safety
/// `lists` must be valid and `core` in `0..3`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_display_lists_begin(
    lists: *mut DisplayLists,
    core: u32,
    nested: bool,
) {
    unsafe { (*lists).begin(core as usize, nested) };
}

/// # Safety
/// `lists` and `console` must be valid, `core` in `0..3`, `gpr` readable for
/// 8 words, `fpr` readable for 8 words.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn nl_gx2_display_lists_record(
    lists: *mut DisplayLists,
    console: *mut NlConsole,
    core: u32,
    command: u32,
    gpr: *const u32,
    fpr: *const u64,
    stack_base: u32,
    stack_words: u8,
    payload_kind: NlPayloadKind,
    payload_bytes: u32,
) -> bool {
    unsafe {
        (*lists)
            .record(
                &mut *console,
                core as usize,
                command,
                *gpr.cast(),
                *fpr.cast(),
                stack_base,
                stack_words,
                payload_kind,
                payload_bytes,
            )
            .is_ok()
    }
}

/// # Safety
/// `lists` must be valid and `core` in `0..3`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_display_lists_end(
    lists: *mut DisplayLists,
    core: u32,
    address: u32,
    size: u32,
    pop: bool,
) -> u32 {
    unsafe { (*lists).end(core as usize, address, size, pop) }
}

/// # Safety
/// `lists` and `console` must be valid, and `dispatch` safe for `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_display_lists_call(
    lists: *mut DisplayLists,
    console: *mut NlConsole,
    address: u32,
    size: u32,
    context: *mut c_void,
    dispatch: ReplayDispatch,
) -> bool {
    unsafe { (*lists).call(&mut *console, address, size, context, dispatch) }.is_ok()
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_bindings_new() -> *mut StageBindings {
    Box::into_raw(Box::new(StageBindings::new()))
}

/// # Safety
/// `bindings` must be null or returned by `nl_gx2_bindings_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_free(bindings: *mut StageBindings) {
    if !bindings.is_null() {
        drop(unsafe { Box::from_raw(bindings) });
    }
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_clear(bindings: *mut StageBindings) {
    unsafe { (*bindings).clear() };
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_reset_current(bindings: *mut StageBindings) {
    unsafe { (*bindings).reset_current() };
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_save_context(bindings: *mut StageBindings, context: u32) {
    unsafe { (*bindings).save_context(context) };
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_load_context(
    bindings: *mut StageBindings,
    context: u32,
) -> bool {
    unsafe { (*bindings).load_context(context) }
}

/// # Safety
/// `bindings` and `console` must be valid, `unit < 32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_set_texture(
    bindings: *mut StageBindings,
    console: *const NlConsole,
    pixel: bool,
    unit: u32,
    descriptor: u32,
) -> bool {
    if (unit as usize) >= TEXTURE_UNITS {
        return false;
    }
    unsafe { (*bindings).set_texture(&*console, pixel, unit as usize, descriptor) }.is_ok()
}

/// # Safety
/// `bindings` and `console` must be valid, `unit < 18`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_set_sampler(
    bindings: *mut StageBindings,
    console: *const NlConsole,
    pixel: bool,
    unit: u32,
    descriptor: u32,
) -> bool {
    if (unit as usize) >= SAMPLER_UNITS {
        return false;
    }
    unsafe { (*bindings).set_sampler(&*console, pixel, unit as usize, descriptor) }.is_ok()
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_texture_bytes(
    bindings: *const StageBindings,
    pixel: bool,
) -> *const u8 {
    unsafe { (*bindings).texture_bytes(pixel) }
}

/// # Safety
/// `bindings` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_bindings_sampler_bytes(
    bindings: *const StageBindings,
    pixel: bool,
) -> *const u8 {
    unsafe { (*bindings).sampler_bytes(pixel) }
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_default_state(out: *mut NlDefaultState) {
    unsafe { out.write(state::default_state()) };
}

/// # Safety
/// `console` must be valid and `registers` writable for 1024 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_set_uniform_registers(
    console: *mut NlConsole,
    offset: u32,
    count: u32,
    data: u32,
    registers: *mut u32,
) -> bool {
    let regs = unsafe { &mut *registers.cast::<[u32; UNIFORM_REG_COUNT]>() };
    state::set_uniform_registers(unsafe { &mut *console }, offset, count, data, regs).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_uniform_block(
    console: *mut NlConsole,
    index: u32,
    size: u32,
    address: u32,
) -> bool {
    state::validate_uniform_block(unsafe { &mut *console }, index, size, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_attrib_buffer(
    console: *mut NlConsole,
    index: u32,
    size: u32,
    address: u32,
) -> bool {
    state::validate_attrib_buffer(unsafe { &mut *console }, index, size, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_indexed_draw(
    console: *mut NlConsole,
    count: u32,
    index_type: u32,
    indices: u32,
) -> bool {
    state::validate_indexed_draw(unsafe { &mut *console }, count, index_type, indices).is_ok()
}

/// # Safety
/// `console` must be valid; `active` and `aligned_size` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_invalidate(
    console: *mut NlConsole,
    mode: u32,
    buffer: u32,
    size: u32,
    active: *mut bool,
    aligned_size: *mut u32,
) -> bool {
    match state::validate_invalidate(unsafe { &mut *console }, mode, buffer, size) {
        Ok(Some(aligned)) => {
            unsafe {
                active.write(true);
                aligned_size.write(aligned);
            }
            true
        }
        Ok(None) => {
            unsafe { active.write(false) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_calc_color_buffer_aux_info(
    console: *mut NlConsole,
    buffer: u32,
    out_size: u32,
    out_align: u32,
) -> bool {
    state::calc_color_buffer_aux_info(unsafe { &mut *console }, buffer, out_size, out_align).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_set_surface_swizzle(
    console: *mut NlConsole,
    surface: u32,
    swizzle: u32,
) -> bool {
    state::set_surface_swizzle(unsafe { &mut *console }, surface, swizzle).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_init_depth_buffer_hiz_enable(
    console: *mut NlConsole,
    buffer: u32,
    enable: bool,
) -> bool {
    state::init_depth_buffer_hiz_enable(unsafe { &mut *console }, buffer, enable).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_set_clear_depth_stencil(
    console: *mut NlConsole,
    buffer: u32,
    depth_bits: u32,
    stencil: u32,
) -> bool {
    state::set_clear_depth_stencil(unsafe { &mut *console }, buffer, depth_bits, stencil).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_mark_color_buffer_copied(
    console: *mut NlConsole,
    descriptor: u32,
) -> bool {
    state::mark_color_buffer_copied(unsafe { &mut *console }, descriptor).is_ok()
}

/// # Safety
/// `console` must be valid; `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_shader_gprs(
    console: *const NlConsole,
    shader: u32,
    out: *mut u32,
) -> bool {
    match state::shader_gprs(unsafe { &*console }, shader) {
        Ok(value) => {
            unsafe { out.write(value) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `console` must be valid; `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_shader_stack_entries(
    console: *const NlConsole,
    shader: u32,
    out: *mut u32,
) -> bool {
    match state::shader_stack_entries(unsafe { &*console }, shader) {
        Ok(value) => {
            unsafe { out.write(value) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `console` and `scan` must be valid; `output` must be writable for `len`
/// bytes and `copied` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_copy_scan_buffer(
    console: *const NlConsole,
    scan: *const NlScanTarget,
    output: *mut u8,
    len: usize,
    copied: *mut bool,
) -> bool {
    let bytes = if len == 0 {
        &mut []
    } else {
        unsafe { std::slice::from_raw_parts_mut(output, len) }
    };
    match state::copy_scan_buffer(unsafe { &*console }, unsafe { &*scan }, bytes) {
        Ok(done) => {
            unsafe { copied.write(done) };
            true
        }
        Err(_) => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_gpu_version() -> u32 {
    state::gpu_version()
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_gx2_calc_gs_ring_buffer_size(ring_item_size: u32) -> u32 {
    state::calc_gs_ring_buffer_size(ring_item_size)
}

/// # Safety
/// `console` and `out` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_calc_fetch_shader_size_ex(
    console: *mut NlConsole,
    attribs: u32,
    shader_type: u32,
    out: *mut u32,
) -> bool {
    match state::calc_fetch_shader_size_ex(unsafe { &mut *console }, attribs, shader_type) {
        Ok(size) => {
            unsafe { out.write(size) };
            true
        }
        Err(_) => false,
    }
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_shader_struct(
    console: *mut NlConsole,
    kind: u32,
    address: u32,
) -> bool {
    state::validate_shader_struct(unsafe { &mut *console }, kind, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_sampler_binding(
    console: *mut NlConsole,
    pixel: bool,
    id: u32,
    descriptor: u32,
) -> bool {
    state::validate_sampler_binding(unsafe { &mut *console }, pixel, id, descriptor).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_blend_target(
    console: *mut NlConsole,
    target: u32,
) -> bool {
    state::validate_blend_target(unsafe { &mut *console }, target).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_render_target(
    console: *mut NlConsole,
    target: u32,
    address: u32,
) -> bool {
    state::validate_render_target(unsafe { &mut *console }, target, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_depth_buffer(
    console: *mut NlConsole,
    address: u32,
) -> bool {
    state::validate_depth_buffer(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_scan_target(
    console: *mut NlConsole,
    target: u32,
) -> bool {
    state::validate_scan_target(unsafe { &mut *console }, target).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_validate_context_state(
    console: *mut NlConsole,
    address: u32,
) -> bool {
    state::validate_context_state(unsafe { &mut *console }, address).is_ok()
}

/// # Safety
/// `console` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_gx2_write_scan_size_outputs(
    console: *mut NlConsole,
    out_size: u32,
    out_alignment: u32,
    size: u32,
    alignment: u32,
) -> bool {
    state::write_scan_size_outputs(
        unsafe { &mut *console },
        out_size,
        out_alignment,
        size,
        alignment,
    )
    .is_ok()
}
