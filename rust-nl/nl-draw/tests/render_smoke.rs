//! Headless Vulkan renderer smoke tests covering texture upload, volume/mip
//! composition, sRGB/plain aliasing, BC1/BC3 block unpacking, and triangle draw.

use nl_draw::HELPER_SHADERS;
use nl_render::Renderer;
use nl_render::api::{
    NlBinding, NlDraw, NlImage, NlPipelineState, NlRenderConfig, NlSampler, NlShader, NlSpirv,
    NlStage, NlStageParameters, NlTextureData, NlTextureKey, NlTextureLevel, NlTextureState,
    NlVertexStream,
};
use nl_shader::{ShaderStage, compile_renderer_shader};
use std::ptr;

const VERTEX_GLSL: &str = r#"#version 450
layout(location = 0) in uvec4 a0;
layout(std140, set = 1, binding = 0) uniform VsRegs { vec4 c[256]; };
layout(std140, set = 1, binding = 1) uniform VsDraw {
    ivec4 block_base[4];
    vec4 clip_adjust;
};
void main() {
    gl_Position = vec4(uintBitsToFloat(a0.xy) + c[0].xy, 0.0, 1.0);
}
"#;

const PIXEL_GLSL: &str = r#"#version 450
layout(std140, set = 3, binding = 0) uniform PsRegs { vec4 c[256]; };
layout(std140, set = 3, binding = 1) uniform PsDraw {
    ivec4 block_base[4];
    vec4 alpha_test;
};
layout(set = 2, binding = 0) uniform sampler2D s;
layout(std430, set = 2, binding = 1) readonly buffer PsBlocks { vec4 v[]; };
layout(location = 0) out vec4 color;
void main() { color = texture(s, vec2(0.5)) * v[block_base[0].x + 1]; }
"#;

struct Shaders {
    vertex: Vec<u32>,
    pixel: Vec<u32>,
    swizzle_vertex: Vec<u32>,
    swizzle_fragment: Vec<u32>,
    block_fragment: Vec<u32>,
    sharpen_fragment: Vec<u32>,
    empty_fragment: Vec<u32>,
}

fn compile(source: &[u8], stage: ShaderStage) -> Vec<u32> {
    compile_renderer_shader(source, stage)
        .unwrap_or_else(|err| panic!("shader compile failed: {}", String::from_utf8_lossy(&err)))
}

fn build_shaders() -> Shaders {
    Shaders {
        vertex: compile(VERTEX_GLSL.as_bytes(), ShaderStage::Vertex),
        pixel: compile(PIXEL_GLSL.as_bytes(), ShaderStage::Fragment),
        swizzle_vertex: compile(HELPER_SHADERS.swizzle_vertex, ShaderStage::Vertex),
        swizzle_fragment: compile(HELPER_SHADERS.swizzle_fragment, ShaderStage::Fragment),
        block_fragment: compile(HELPER_SHADERS.block_fragment, ShaderStage::Fragment),
        sharpen_fragment: compile(HELPER_SHADERS.sharpen_fragment, ShaderStage::Fragment),
        empty_fragment: compile(HELPER_SHADERS.empty_fragment, ShaderStage::Fragment),
    }
}

fn spirv(words: &[u32]) -> NlSpirv {
    NlSpirv {
        words: words.as_ptr(),
        count: words.len(),
    }
}

fn headless(shaders: &Shaders) -> Option<Renderer> {
    let config = NlRenderConfig {
        title_root: ptr::null(),
        title_root_length: 0,
        program_name: ptr::null(),
        program_name_length: 0,
        windows: false,
        debug: true,
        swizzle_vertex: spirv(&shaders.swizzle_vertex),
        swizzle_fragment: spirv(&shaders.swizzle_fragment),
        block_fragment: spirv(&shaders.block_fragment),
        sharpen_fragment: spirv(&shaders.sharpen_fragment),
        empty_fragment: spirv(&shaders.empty_fragment),
    };
    match unsafe { Renderer::new(&config) } {
        Ok(renderer) => Some(renderer),
        Err(err) => {
            eprintln!("skipped, no Vulkan device: {err}");
            None
        }
    }
}

fn screen_buffer() -> NlImage {
    NlImage {
        address: 0x1000,
        format: 0x1A,
        width: 64,
        height: 64,
        bound: true,
        ..NlImage::default()
    }
}

fn blue_texture(renderer: &mut Renderer) -> u64 {
    let key = NlTextureKey {
        image: 0x2000,
        width: 1,
        height: 1,
        select: [2, 1, 0, 3],
        ..NlTextureKey::default()
    };
    let texel = [255u8, 128, 0, 255];
    assert!(renderer.find_texture(&key).state == NlTextureState::NeedBytes);
    assert!(renderer.check_texture(&key, &texel, &[]).state == NlTextureState::NeedData);
    let level = NlTextureLevel {
        width: 1,
        height: 1,
        data: texel.as_ptr(),
        length: texel.len(),
    };
    let data = NlTextureData {
        format: 8,
        levels: &level,
        level_count: 1,
        layers: 1,
    };
    let handle = unsafe { renderer.upload_texture(&key, &data) };
    assert_ne!(handle, 0);
    assert_eq!(renderer.find_texture(&key).handle, handle);
    handle
}

fn check_drawn_slices_form_a_volume(renderer: &mut Renderer) {
    let mut image = screen_buffer();
    image.address = 0x9000;
    image.width = 8;
    image.height = 8;
    for slice in 0..2 {
        image.slice = slice;
        renderer.clear_color(&image, [1.0, 0.0, 0.0, 1.0]).unwrap();
    }
    let mut key = NlTextureKey {
        image: image.address,
        format: image.format,
        width: 8,
        height: 8,
        depth: 2,
        mip_count: 1,
        select: [0, 1, 2, 3],
        kind: 4,
        ..NlTextureKey::default()
    };
    let volume = renderer.find_texture(&key);
    assert!(volume.state == NlTextureState::Ready && volume.handle != 0);
    assert_eq!(renderer.find_texture(&key).handle, volume.handle);
    key.depth = 3;
    assert!(renderer.find_texture(&key).state == NlTextureState::NeedBytes);
}

fn check_volume_gains_levels_drawn_later(renderer: &mut Renderer) {
    let mut image = screen_buffer();
    image.address = 0xA000;
    image.width = 8;
    image.height = 8;
    for slice in 0..2 {
        image.slice = slice;
        renderer.clear_color(&image, [0.0, 1.0, 0.0, 1.0]).unwrap();
    }
    let key = NlTextureKey {
        image: image.address,
        format: image.format,
        width: 8,
        height: 8,
        depth: 2,
        mip_count: 2,
        select: [0, 1, 2, 3],
        kind: 4,
        ..NlTextureKey::default()
    };
    assert!(renderer.find_texture(&key).state == NlTextureState::Ready);
    image.slice = 0;
    image.mip = 1;
    image.width = 4;
    image.height = 4;
    renderer.clear_color(&image, [0.0, 1.0, 0.0, 1.0]).unwrap();
    assert!(renderer.find_texture(&key).state == NlTextureState::Ready);
}

fn draw_triangle(renderer: &mut Renderer, shaders: &Shaders, texture: u64, keep: bool) {
    let bits = f32::to_bits;
    let positions = [
        bits(-1.0),
        bits(-1.0),
        0,
        0,
        bits(-1.0),
        bits(1.0),
        0,
        0,
        bits(1.0),
        bits(-1.0),
        0,
        0,
    ];
    let place = keep.then(|| renderer.keep_vertices(&positions).unwrap());
    let stream = NlVertexStream {
        words: if keep {
            ptr::null()
        } else {
            positions.as_ptr()
        },
        element_count: if keep { 0 } else { 3 },
        location: 0,
        per_instance: false,
        integer: false,
        kept: keep,
        place: place.unwrap_or(0),
    };
    let indices = [0u32, 1, 2];
    let registers = [0u32; 1024];
    let blocks: [f32; 8] = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let block_bytes =
        unsafe { std::slice::from_raw_parts(blocks.as_ptr().cast::<u8>(), size_of_val(&blocks)) };
    let binding = NlBinding {
        texture,
        kind: 0,
        sampler: NlSampler::default(),
    };
    let mut pipeline = NlPipelineState {
        topology: 2,
        ..NlPipelineState::default()
    };
    pipeline.color[0].write_mask = 0xF;
    let params = NlStageParameters {
        block_base: [0; 16],
        values: [0.0; 4],
    };
    let mut colors = [NlImage::default(); 8];
    colors[0] = screen_buffer();
    let draw = NlDraw {
        vertex: NlStage {
            shader: NlShader {
                code: spirv(&shaders.vertex),
                id: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                sampler_count: 0,
                storage_count: 0,
            },
            registers: registers.as_ptr(),
            parameters: params,
            blocks: ptr::null(),
            block_bytes: 0,
            bindings: ptr::null(),
            binding_count: 0,
        },
        pixel: NlStage {
            shader: NlShader {
                code: spirv(&shaders.pixel),
                id: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                sampler_count: 1,
                storage_count: 1,
            },
            registers: registers.as_ptr(),
            parameters: params,
            blocks: block_bytes.as_ptr(),
            block_bytes: block_bytes.len(),
            bindings: &binding,
            binding_count: 1,
        },
        pipeline,
        streams: &stream,
        stream_count: 1,
        indices: indices.as_ptr(),
        index_count: 3,
        rects: false,
        instance_count: 1,
        viewport: [0.0, 0.0, 64.0, 64.0, 0.0, 1.0],
        scissor: [0, 0, 64, 64],
        blend_constant: [0.0; 4],
        stencil_reference: 0,
        colors,
        depth: NlImage::default(),
    };
    unsafe { renderer.draw(&draw) }.unwrap();
}

fn check_srgb_and_plain_share_memory(renderer: &mut Renderer, shaders: &Shaders, texture: u64) {
    let mut image = screen_buffer();
    image.format = 0x41A;
    renderer.clear_color(&image, [1.0, 1.0, 1.0, 1.0]).unwrap();
    draw_triangle(renderer, shaders, texture, true);
    let key = NlTextureKey {
        image: image.address,
        format: 0x1A,
        width: 64,
        height: 64,
        select: [0, 1, 2, 3],
        ..NlTextureKey::default()
    };
    let shown = renderer.find_texture(&key);
    renderer.scan_out(0, shown.handle, 64, 64).unwrap();
    renderer.swap(nl_render::REFRESH);
    let mut pixels = vec![0u8; 64 * 64 * 4];
    renderer.read_screen(0, &mut pixels).unwrap();
    let outside = &pixels[(8 * 64 + 56) * 4..][..3];
    assert_eq!(outside, &[255, 255, 255]);
}

fn check_drawn_blocks(
    renderer: &mut Renderer,
    address: u32,
    target_format: u32,
    texture_format: u32,
    bits: [u32; 4],
) {
    let color = bits.map(f32::from_bits);
    let mut image = screen_buffer();
    image.address = address;
    image.format = target_format;
    image.width = 16;
    image.height = 16;
    renderer.clear_color(&image, color).unwrap();
    let key = NlTextureKey {
        image: image.address,
        format: texture_format,
        width: 64,
        height: 64,
        select: [0, 1, 2, 3],
        ..NlTextureKey::default()
    };
    let shown = renderer.find_texture(&key);
    assert!(shown.state == NlTextureState::Ready && shown.handle != 0);
    renderer.scan_out(0, shown.handle, 64, 64).unwrap();
    renderer.swap(nl_render::REFRESH);
    let mut pixels = vec![0u8; 64 * 64 * 4];
    renderer.read_screen(0, &mut pixels).unwrap();
    let at = |x: usize, y: usize| {
        let p = &pixels[(y * 64 + x) * 4..][..3];
        [p[0], p[1], p[2]]
    };
    assert_eq!(at(9, 4), [0, 255, 0]);
    assert_eq!(at(9, 7), [170, 85, 0]);
}

fn check_drawn_blocks_fill_a_cube(renderer: &mut Renderer) {
    let green_and_red = [0x0000_FFFF, 0, 0x07E0_F800, 0xAAAA_5555].map(f32::from_bits);
    let mut image = screen_buffer();
    image.address = 0xD000;
    image.format = 0x122;
    for (mip, side) in [(0, 2), (1, 1)] {
        for slice in 0..6 {
            image = NlImage {
                mip,
                slice,
                width: side,
                height: side,
                ..image
            };
            renderer.clear_color(&image, green_and_red).unwrap();
        }
    }
    let key = NlTextureKey {
        image: image.address,
        format: 0x033,
        width: 8,
        height: 8,
        depth: 6,
        mip_count: 2,
        select: [0, 1, 2, 3],
        kind: 2,
        ..NlTextureKey::default()
    };
    let cube = renderer.find_texture(&key);
    assert!(cube.state == NlTextureState::Ready && cube.handle != 0);
    let mut pixels = vec![0u8; 8 * 8 * 4];
    renderer.read_texture(cube.handle, &mut pixels).unwrap();
    let at = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..][..4];
    assert_eq!(at(1, 4), [0, 255, 0, 255]);
    assert_eq!(at(1, 7), [170, 85, 0, 255]);
}

#[test]
fn headless_renderer_draws_and_unpacks_surfaces() {
    let shaders = build_shaders();
    let Some(mut renderer) = headless(&shaders) else {
        return;
    };
    let texture = blue_texture(&mut renderer);
    let image = screen_buffer();
    renderer.clear_color(&image, [1.0, 0.0, 0.0, 1.0]).unwrap();
    check_drawn_slices_form_a_volume(&mut renderer);
    check_volume_gains_levels_drawn_later(&mut renderer);
    draw_triangle(&mut renderer, &shaders, texture, false);

    let key = NlTextureKey {
        image: image.address,
        format: image.format,
        width: 64,
        height: 64,
        select: [0, 1, 2, 3],
        ..NlTextureKey::default()
    };
    let shown = renderer.find_texture(&key);
    assert!(shown.state == NlTextureState::Ready && shown.handle != 0);
    renderer.scan_out(0, shown.handle, 64, 64).unwrap();
    renderer.swap(nl_render::REFRESH);
    let mut pixels = vec![0u8; 64 * 64 * 4];
    renderer.read_screen(0, &mut pixels).unwrap();
    let at = |x: usize, y: usize| {
        let p = &pixels[(y * 64 + x) * 4..][..3];
        [p[0], p[1], p[2]]
    };
    assert_eq!(at(8, 56), [0, 128, 255]);
    assert_eq!(at(56, 8), [255, 0, 0]);

    check_srgb_and_plain_share_memory(&mut renderer, &shaders, texture);
    check_drawn_blocks(
        &mut renderer,
        0xB000,
        0x122,
        0x033,
        [0x0000_FFFF, 0, 0x07E0_F800, 0xAAAA_5555],
    );
    check_drawn_blocks(
        &mut renderer,
        0xC000,
        0x11F,
        0x031,
        [0xF800, 0x07E0, 0x5555, 0xAAAA],
    );
    check_drawn_blocks_fill_a_cube(&mut renderer);
    check_sharpen_boosts_edges_without_halos(&mut renderer);
}

fn check_sharpen_boosts_edges_without_halos(renderer: &mut Renderer) {
    // Soft vertical edge (0, 50, 205, 255) and a hard edge (0, 255) to verify
    // contrast increases without overshooting local neighbor bounds.
    let row = [0u8, 0, 50, 205, 255, 255, 0, 255];
    let mut pixels = Vec::with_capacity(8 * 4 * 4);
    for _ in 0..4 {
        for &v in &row {
            pixels.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let key = NlTextureKey {
        image: 0xE000,
        width: 8,
        height: 4,
        select: [0, 1, 2, 3],
        ..NlTextureKey::default()
    };
    let level = NlTextureLevel {
        width: 8,
        height: 4,
        data: pixels.as_ptr(),
        length: pixels.len(),
    };
    let data = NlTextureData {
        format: 8,
        levels: &level,
        level_count: 1,
        layers: 1,
    };
    let src = unsafe { renderer.upload_texture(&key, &data) };
    let dst_image = NlImage {
        address: 0xE800,
        format: 0x1A,
        width: 8,
        height: 4,
        bound: true,
        ..NlImage::default()
    };
    renderer.clear_color(&dst_image, [0.0; 4]).unwrap();
    let dst_key = NlTextureKey {
        image: dst_image.address,
        format: dst_image.format,
        width: 8,
        height: 4,
        select: [0, 1, 2, 3],
        ..NlTextureKey::default()
    };
    let dst = renderer.find_texture(&dst_key).handle;
    assert_ne!(dst, 0);
    let sample = |r: &mut Renderer, pct| {
        r.sharpen_texture(src, dst, pct).unwrap();
        let mut out = vec![0u8; 8 * 4 * 4];
        r.read_texture(dst, &mut out).unwrap();
        (0..8).map(|x| out[(8 + x) * 4]).collect::<Vec<_>>()
    };
    let zero = sample(renderer, 0);
    assert_eq!(zero, row);
    let full = sample(renderer, 100);
    assert!(full[2] < 50);
    assert!(full[3] > 205);
    assert_eq!(full[5], 255);
    assert_eq!(full[6], 0);
    assert_eq!(full[7], 255);
}

#[test]
fn sdl_layout_table_is_consistent() {
    let count = unsafe { nl_render::ffi::nl_render_sdl_layout(ptr::null_mut(), 0) };
    assert!(count > 100);
    let mut table = vec![0u32; count];
    let written = unsafe { nl_render::ffi::nl_render_sdl_layout(table.as_mut_ptr(), table.len()) };
    assert_eq!(written, count);
    assert!(table[0] > 0);
}
