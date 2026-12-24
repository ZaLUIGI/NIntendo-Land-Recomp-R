//! Sizes, offsets and values of the hand-written SDL declarations, in the
//! order the C++ test builds the same list from SDL's headers.

use crate::sdl::*;
use std::mem::{offset_of, size_of};

/// Events are only read, so their offsets are what matters.
macro_rules! offsets {
    ($table:ident, $type:ty, $($field:ident),+) => {
        $($table.push(offset_of!($type, $field) as u32);)+
    };
}

macro_rules! fields {
    ($table:ident, $type:ty, $($field:ident),+) => {
        $table.push(size_of::<$type>() as u32);
        $($table.push(offset_of!($type, $field) as u32);)+
    };
}

pub fn table() -> Vec<u32> {
    let mut t = Vec::new();
    structs(&mut t);
    pipeline_structs(&mut t);
    host_structs(&mut t);
    values(&mut t);
    t
}

fn structs(t: &mut Vec<u32>) {
    fields!(t, Viewport, x, y, w, h, min_depth, max_depth);
    fields!(
        t,
        TextureTransferInfo,
        transfer_buffer,
        offset,
        pixels_per_row,
        rows_per_layer
    );
    fields!(t, TransferBufferLocation, transfer_buffer, offset);
    fields!(t, TextureLocation, texture, mip_level, layer, x, y, z);
    fields!(
        t,
        TextureRegion,
        texture,
        mip_level,
        layer,
        x,
        y,
        z,
        w,
        h,
        d
    );
    fields!(
        t,
        BlitRegion,
        texture,
        mip_level,
        layer_or_depth_plane,
        x,
        y,
        w,
        h
    );
    fields!(t, BufferRegion, buffer, offset, size);
    fields!(
        t,
        SamplerCreateInfo,
        min_filter,
        mag_filter,
        mipmap_mode,
        address_mode_u,
        address_mode_v,
        address_mode_w,
        mip_lod_bias,
        max_anisotropy,
        compare_op,
        min_lod,
        max_lod,
        enable_anisotropy,
        enable_compare,
        props
    );
    fields!(
        t,
        ShaderCreateInfo,
        code_size,
        code,
        entrypoint,
        format,
        stage,
        num_samplers,
        num_storage_textures,
        num_storage_buffers,
        num_uniform_buffers,
        props
    );
    fields!(
        t,
        TextureCreateInfo,
        kind,
        format,
        usage,
        width,
        height,
        layer_count_or_depth,
        num_levels,
        sample_count,
        props
    );
    fields!(t, BufferCreateInfo, usage, size, props);
    fields!(t, TransferBufferCreateInfo, usage, size, props);
    fields!(
        t,
        ColorTargetInfo,
        texture,
        mip_level,
        layer_or_depth_plane,
        clear_color,
        load_op,
        store_op,
        resolve_texture,
        resolve_mip_level,
        resolve_layer,
        cycle,
        cycle_resolve_texture
    );
    fields!(
        t,
        DepthStencilTargetInfo,
        texture,
        clear_depth,
        load_op,
        store_op,
        stencil_load_op,
        stencil_store_op,
        cycle,
        clear_stencil,
        mip_level,
        layer
    );
    fields!(
        t,
        BlitInfo,
        source,
        destination,
        load_op,
        clear_color,
        flip_mode,
        filter,
        cycle
    );
    fields!(t, BufferBinding, buffer, offset);
    fields!(t, TextureSamplerBinding, texture, sampler);
}

fn pipeline_structs(t: &mut Vec<u32>) {
    fields!(
        t,
        VertexBufferDescription,
        slot,
        pitch,
        input_rate,
        instance_step_rate
    );
    fields!(t, VertexAttribute, location, buffer_slot, format, offset);
    fields!(
        t,
        VertexInputState,
        vertex_buffer_descriptions,
        num_vertex_buffers,
        vertex_attributes,
        num_vertex_attributes
    );
    fields!(
        t,
        StencilOpState,
        fail_op,
        pass_op,
        depth_fail_op,
        compare_op
    );
    fields!(
        t,
        ColorTargetBlendState,
        src_color_blendfactor,
        dst_color_blendfactor,
        color_blend_op,
        src_alpha_blendfactor,
        dst_alpha_blendfactor,
        alpha_blend_op,
        color_write_mask,
        enable_blend,
        enable_color_write_mask
    );
    fields!(
        t,
        RasterizerState,
        fill_mode,
        cull_mode,
        front_face,
        depth_bias_constant_factor,
        depth_bias_clamp,
        depth_bias_slope_factor,
        enable_depth_bias,
        enable_depth_clip
    );
    fields!(
        t,
        MultisampleState,
        sample_count,
        sample_mask,
        enable_mask,
        enable_alpha_to_coverage
    );
    fields!(
        t,
        DepthStencilState,
        compare_op,
        back_stencil_state,
        front_stencil_state,
        compare_mask,
        write_mask,
        enable_depth_test,
        enable_depth_write,
        enable_stencil_test
    );
    fields!(t, ColorTargetDescription, format, blend_state);
    fields!(
        t,
        GraphicsPipelineTargetInfo,
        color_target_descriptions,
        num_color_targets,
        depth_stencil_format,
        has_depth_stencil_target
    );
    fields!(
        t,
        GraphicsPipelineCreateInfo,
        vertex_shader,
        fragment_shader,
        vertex_input_state,
        primitive_type,
        rasterizer_state,
        multisample_state,
        depth_stencil_state,
        target_info,
        props
    );
}

fn host_structs(t: &mut Vec<u32>) {
    offsets!(t, KeyboardEvent, scancode, down);
    offsets!(t, MouseButtonEvent, button, down, x, y);
    offsets!(t, MouseMotionEvent, x, y, xrel, yrel);
    offsets!(t, GamepadButtonEvent, button, down);
    offsets!(t, GamepadAxisEvent, axis, value);
    offsets!(t, GamepadSensorEvent, sensor, data, sensor_timestamp);
    fields!(t, AudioSpec, format, channels, freq);
    t.extend([INIT_AUDIO, INIT_GAMEPAD, EVENT_WINDOW_FOCUS_LOST]);
    t.extend([EVENT_KEY_DOWN, EVENT_KEY_UP, EVENT_MOUSE_MOTION]);
    t.extend([EVENT_MOUSE_BUTTON_DOWN, EVENT_MOUSE_BUTTON_UP]);
    t.extend([EVENT_GAMEPAD_AXIS_MOTION, EVENT_GAMEPAD_BUTTON_DOWN]);
    t.extend([
        EVENT_GAMEPAD_BUTTON_UP,
        EVENT_GAMEPAD_ADDED,
        EVENT_GAMEPAD_REMOVED,
        EVENT_GAMEPAD_SENSOR_UPDATE,
    ]);
    t.extend([MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT].map(u32::from));
    t.extend([SENSOR_ACCELEROMETER as u32, SENSOR_GYROSCOPE as u32]);
    t.extend([AUDIO_S16, DEFAULT_PLAYBACK]);
}

fn values(t: &mut Vec<u32>) {
    let formats = [
        FORMAT_R8,
        FORMAT_RG8,
        FORMAT_RGBA8,
        FORMAT_R16,
        FORMAT_RG16,
        FORMAT_RGBA16,
        FORMAT_RGB10A2,
        FORMAT_BC1,
        FORMAT_BC2,
        FORMAT_BC3,
        FORMAT_BC4,
        FORMAT_BC5,
        FORMAT_R8_SNORM,
        FORMAT_RG8_SNORM,
        FORMAT_RGBA8_SNORM,
        FORMAT_R16_SNORM,
        FORMAT_RG16_SNORM,
        FORMAT_RGBA16_SNORM,
        FORMAT_R16F,
        FORMAT_RG16F,
        FORMAT_RGBA16F,
        FORMAT_R32F,
        FORMAT_RG32F,
        FORMAT_RGBA32F,
        FORMAT_R11G11B10F,
        FORMAT_RGBA8_SRGB,
        FORMAT_BC1_SRGB,
        FORMAT_BC2_SRGB,
        FORMAT_BC3_SRGB,
        FORMAT_D16,
        FORMAT_D32F,
        FORMAT_D24S8,
        FORMAT_D32FS8,
    ];
    t.extend(formats.map(|value| value as u32));
    t.extend([
        INIT_VIDEO,
        EVENT_QUIT,
        EVENT_WINDOW_CLOSE_REQUESTED,
        ASSERTION_IGNORE as u32,
    ]);
    t.extend([
        SHADER_SPIRV,
        USAGE_SAMPLER,
        USAGE_COLOR_TARGET,
        USAGE_DEPTH_TARGET,
    ]);
    t.extend([BUFFER_VERTEX, BUFFER_INDEX, BUFFER_STORAGE_READ]);
    t.extend(
        [
            TRANSFER_UPLOAD,
            TRANSFER_DOWNLOAD,
            TEXTURE_CUBE,
            TEXTURE_CUBE_ARRAY,
            TEXTURE_3D,
            TEXTURE_2D_ARRAY,
        ]
        .map(|value| value as u32),
    );
    t.extend([CLEAR, DONT_CARE, VERTEX_UINT4, ADDRESS_CLAMP, INDEX_32BIT].map(|v| v as u32));
}
