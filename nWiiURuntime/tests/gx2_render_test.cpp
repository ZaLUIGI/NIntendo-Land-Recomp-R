// The renderer behind the GX2 events: its hand-written SDL declarations
// against SDL's headers, and a triangle drawn without a window.

#include "gx2_helper_shaders.h"
#include "nl_render.h"
#include "test_support.h"

#include <SDL3/SDL.h>
#include <shaderc/shaderc.hpp>

#include <algorithm>
#include <array>
#include <bit>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

namespace {
using namespace nwii::runtime;

constexpr int kSkipped = 77;

#define SIZE(type) table.push_back(sizeof(type))
#define FIELD(type, field) table.push_back(offsetof(type, field))

void structs(std::vector<uint32_t>& table) {
#define S SDL_GPUViewport
    SIZE(S); FIELD(S, x); FIELD(S, y); FIELD(S, w); FIELD(S, h);
    FIELD(S, min_depth); FIELD(S, max_depth);
#undef S
#define S SDL_GPUTextureTransferInfo
    SIZE(S); FIELD(S, transfer_buffer); FIELD(S, offset);
    FIELD(S, pixels_per_row); FIELD(S, rows_per_layer);
#undef S
#define S SDL_GPUTransferBufferLocation
    SIZE(S); FIELD(S, transfer_buffer); FIELD(S, offset);
#undef S
#define S SDL_GPUTextureLocation
    SIZE(S); FIELD(S, texture); FIELD(S, mip_level); FIELD(S, layer);
    FIELD(S, x); FIELD(S, y); FIELD(S, z);
#undef S
#define S SDL_GPUTextureRegion
    SIZE(S); FIELD(S, texture); FIELD(S, mip_level); FIELD(S, layer);
    FIELD(S, x); FIELD(S, y); FIELD(S, z); FIELD(S, w); FIELD(S, h);
    FIELD(S, d);
#undef S
#define S SDL_GPUBlitRegion
    SIZE(S); FIELD(S, texture); FIELD(S, mip_level);
    FIELD(S, layer_or_depth_plane); FIELD(S, x); FIELD(S, y); FIELD(S, w);
    FIELD(S, h);
#undef S
#define S SDL_GPUBufferRegion
    SIZE(S); FIELD(S, buffer); FIELD(S, offset); FIELD(S, size);
#undef S
#define S SDL_GPUSamplerCreateInfo
    SIZE(S); FIELD(S, min_filter); FIELD(S, mag_filter);
    FIELD(S, mipmap_mode); FIELD(S, address_mode_u);
    FIELD(S, address_mode_v); FIELD(S, address_mode_w);
    FIELD(S, mip_lod_bias); FIELD(S, max_anisotropy); FIELD(S, compare_op);
    FIELD(S, min_lod); FIELD(S, max_lod); FIELD(S, enable_anisotropy);
    FIELD(S, enable_compare); FIELD(S, props);
#undef S
#define S SDL_GPUShaderCreateInfo
    SIZE(S); FIELD(S, code_size); FIELD(S, code); FIELD(S, entrypoint);
    FIELD(S, format); FIELD(S, stage); FIELD(S, num_samplers);
    FIELD(S, num_storage_textures); FIELD(S, num_storage_buffers);
    FIELD(S, num_uniform_buffers); FIELD(S, props);
#undef S
#define S SDL_GPUTextureCreateInfo
    SIZE(S); FIELD(S, type); FIELD(S, format); FIELD(S, usage);
    FIELD(S, width); FIELD(S, height); FIELD(S, layer_count_or_depth);
    FIELD(S, num_levels); FIELD(S, sample_count); FIELD(S, props);
#undef S
#define S SDL_GPUBufferCreateInfo
    SIZE(S); FIELD(S, usage); FIELD(S, size); FIELD(S, props);
#undef S
#define S SDL_GPUTransferBufferCreateInfo
    SIZE(S); FIELD(S, usage); FIELD(S, size); FIELD(S, props);
#undef S
#define S SDL_GPUColorTargetInfo
    SIZE(S); FIELD(S, texture); FIELD(S, mip_level);
    FIELD(S, layer_or_depth_plane); FIELD(S, clear_color);
    FIELD(S, load_op); FIELD(S, store_op); FIELD(S, resolve_texture);
    FIELD(S, resolve_mip_level); FIELD(S, resolve_layer); FIELD(S, cycle);
    FIELD(S, cycle_resolve_texture);
#undef S
#define S SDL_GPUDepthStencilTargetInfo
    SIZE(S); FIELD(S, texture); FIELD(S, clear_depth); FIELD(S, load_op);
    FIELD(S, store_op); FIELD(S, stencil_load_op);
    FIELD(S, stencil_store_op); FIELD(S, cycle); FIELD(S, clear_stencil);
    FIELD(S, mip_level); FIELD(S, layer);
#undef S
#define S SDL_GPUBlitInfo
    SIZE(S); FIELD(S, source); FIELD(S, destination); FIELD(S, load_op);
    FIELD(S, clear_color); FIELD(S, flip_mode); FIELD(S, filter);
    FIELD(S, cycle);
#undef S
#define S SDL_GPUBufferBinding
    SIZE(S); FIELD(S, buffer); FIELD(S, offset);
#undef S
#define S SDL_GPUTextureSamplerBinding
    SIZE(S); FIELD(S, texture); FIELD(S, sampler);
#undef S
}

void pipeline_structs(std::vector<uint32_t>& table) {
#define S SDL_GPUVertexBufferDescription
    SIZE(S); FIELD(S, slot); FIELD(S, pitch); FIELD(S, input_rate);
    FIELD(S, instance_step_rate);
#undef S
#define S SDL_GPUVertexAttribute
    SIZE(S); FIELD(S, location); FIELD(S, buffer_slot); FIELD(S, format);
    FIELD(S, offset);
#undef S
#define S SDL_GPUVertexInputState
    SIZE(S); FIELD(S, vertex_buffer_descriptions);
    FIELD(S, num_vertex_buffers); FIELD(S, vertex_attributes);
    FIELD(S, num_vertex_attributes);
#undef S
#define S SDL_GPUStencilOpState
    SIZE(S); FIELD(S, fail_op); FIELD(S, pass_op); FIELD(S, depth_fail_op);
    FIELD(S, compare_op);
#undef S
#define S SDL_GPUColorTargetBlendState
    SIZE(S); FIELD(S, src_color_blendfactor);
    FIELD(S, dst_color_blendfactor); FIELD(S, color_blend_op);
    FIELD(S, src_alpha_blendfactor); FIELD(S, dst_alpha_blendfactor);
    FIELD(S, alpha_blend_op); FIELD(S, color_write_mask);
    FIELD(S, enable_blend); FIELD(S, enable_color_write_mask);
#undef S
#define S SDL_GPURasterizerState
    SIZE(S); FIELD(S, fill_mode); FIELD(S, cull_mode); FIELD(S, front_face);
    FIELD(S, depth_bias_constant_factor); FIELD(S, depth_bias_clamp);
    FIELD(S, depth_bias_slope_factor); FIELD(S, enable_depth_bias);
    FIELD(S, enable_depth_clip);
#undef S
#define S SDL_GPUMultisampleState
    SIZE(S); FIELD(S, sample_count); FIELD(S, sample_mask);
    FIELD(S, enable_mask); FIELD(S, enable_alpha_to_coverage);
#undef S
#define S SDL_GPUDepthStencilState
    SIZE(S); FIELD(S, compare_op); FIELD(S, back_stencil_state);
    FIELD(S, front_stencil_state); FIELD(S, compare_mask);
    FIELD(S, write_mask); FIELD(S, enable_depth_test);
    FIELD(S, enable_depth_write); FIELD(S, enable_stencil_test);
#undef S
#define S SDL_GPUColorTargetDescription
    SIZE(S); FIELD(S, format); FIELD(S, blend_state);
#undef S
#define S SDL_GPUGraphicsPipelineTargetInfo
    SIZE(S); FIELD(S, color_target_descriptions); FIELD(S, num_color_targets);
    FIELD(S, depth_stencil_format); FIELD(S, has_depth_stencil_target);
#undef S
#define S SDL_GPUGraphicsPipelineCreateInfo
    SIZE(S); FIELD(S, vertex_shader); FIELD(S, fragment_shader);
    FIELD(S, vertex_input_state); FIELD(S, primitive_type);
    FIELD(S, rasterizer_state); FIELD(S, multisample_state);
    FIELD(S, depth_stencil_state); FIELD(S, target_info); FIELD(S, props);
#undef S
}

void values(std::vector<uint32_t>& table) {
#define F(name) SDL_GPU_TEXTUREFORMAT_##name
    const uint32_t formats[] = {
        F(R8_UNORM), F(R8G8_UNORM), F(R8G8B8A8_UNORM), F(R16_UNORM),
        F(R16G16_UNORM), F(R16G16B16A16_UNORM), F(R10G10B10A2_UNORM),
        F(BC1_RGBA_UNORM), F(BC2_RGBA_UNORM), F(BC3_RGBA_UNORM),
        F(BC4_R_UNORM), F(BC5_RG_UNORM), F(R8_SNORM), F(R8G8_SNORM),
        F(R8G8B8A8_SNORM), F(R16_SNORM), F(R16G16_SNORM),
        F(R16G16B16A16_SNORM), F(R16_FLOAT), F(R16G16_FLOAT),
        F(R16G16B16A16_FLOAT), F(R32_FLOAT), F(R32G32_FLOAT),
        F(R32G32B32A32_FLOAT), F(R11G11B10_UFLOAT), F(R8G8B8A8_UNORM_SRGB),
        F(BC1_RGBA_UNORM_SRGB), F(BC2_RGBA_UNORM_SRGB),
        F(BC3_RGBA_UNORM_SRGB), F(D16_UNORM), F(D32_FLOAT),
        F(D24_UNORM_S8_UINT), F(D32_FLOAT_S8_UINT)};
#undef F
    table.insert(table.end(), std::begin(formats), std::end(formats));
    const uint32_t others[] = {
        SDL_INIT_VIDEO, SDL_EVENT_QUIT, SDL_EVENT_WINDOW_CLOSE_REQUESTED,
        SDL_ASSERTION_IGNORE, SDL_GPU_SHADERFORMAT_SPIRV,
        SDL_GPU_TEXTUREUSAGE_SAMPLER, SDL_GPU_TEXTUREUSAGE_COLOR_TARGET,
        SDL_GPU_TEXTUREUSAGE_DEPTH_STENCIL_TARGET,
        SDL_GPU_BUFFERUSAGE_VERTEX, SDL_GPU_BUFFERUSAGE_INDEX,
        SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ,
        SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,
        SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD, SDL_GPU_TEXTURETYPE_CUBE,
        SDL_GPU_TEXTURETYPE_CUBE_ARRAY, SDL_GPU_TEXTURETYPE_3D,
        SDL_GPU_TEXTURETYPE_2D_ARRAY,
        SDL_GPU_LOADOP_CLEAR, SDL_GPU_LOADOP_DONT_CARE,
        SDL_GPU_VERTEXELEMENTFORMAT_UINT4,
        SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE,
        SDL_GPU_INDEXELEMENTSIZE_32BIT};
    table.insert(table.end(), std::begin(others), std::end(others));
}

void host_structs(std::vector<uint32_t>& table) {
    const auto add = [&table](std::initializer_list<size_t> values) {
        for (const size_t value : values) {
            table.push_back(static_cast<uint32_t>(value));
        }
    };
    add({offsetof(SDL_KeyboardEvent, scancode),
         offsetof(SDL_KeyboardEvent, down)});
    add({offsetof(SDL_MouseButtonEvent, button),
         offsetof(SDL_MouseButtonEvent, down),
         offsetof(SDL_MouseButtonEvent, x),
         offsetof(SDL_MouseButtonEvent, y)});
    add({offsetof(SDL_MouseMotionEvent, x),
         offsetof(SDL_MouseMotionEvent, y),
         offsetof(SDL_MouseMotionEvent, xrel),
         offsetof(SDL_MouseMotionEvent, yrel)});
    add({offsetof(SDL_GamepadButtonEvent, button),
         offsetof(SDL_GamepadButtonEvent, down)});
    add({offsetof(SDL_GamepadAxisEvent, axis),
         offsetof(SDL_GamepadAxisEvent, value)});
    add({offsetof(SDL_GamepadSensorEvent, sensor),
         offsetof(SDL_GamepadSensorEvent, data),
         offsetof(SDL_GamepadSensorEvent, sensor_timestamp)});
    add({sizeof(SDL_AudioSpec), offsetof(SDL_AudioSpec, format),
         offsetof(SDL_AudioSpec, channels), offsetof(SDL_AudioSpec, freq)});
    add({SDL_INIT_AUDIO, SDL_INIT_GAMEPAD, SDL_EVENT_WINDOW_FOCUS_LOST,
         SDL_EVENT_KEY_DOWN, SDL_EVENT_KEY_UP, SDL_EVENT_MOUSE_MOTION,
         SDL_EVENT_MOUSE_BUTTON_DOWN, SDL_EVENT_MOUSE_BUTTON_UP,
         SDL_EVENT_GAMEPAD_AXIS_MOTION, SDL_EVENT_GAMEPAD_BUTTON_DOWN,
         SDL_EVENT_GAMEPAD_BUTTON_UP, SDL_EVENT_GAMEPAD_ADDED,
         SDL_EVENT_GAMEPAD_REMOVED, SDL_EVENT_GAMEPAD_SENSOR_UPDATE,
         SDL_BUTTON_LEFT, SDL_BUTTON_RIGHT, SDL_SENSOR_ACCEL,
         SDL_SENSOR_GYRO, SDL_AUDIO_S16LE,
         SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK});
}

void test_sdl_layout() {
    std::vector<uint32_t> table;
    structs(table);
    pipeline_structs(table);
    host_structs(table);
    values(table);
    std::vector<uint32_t> ours(nl_render_sdl_layout(nullptr, 0));
    nl_render_sdl_layout(ours.data(), ours.size());
    test::require(ours.size() == table.size(), "layout table length");
    for (size_t i = 0; i < table.size(); ++i) {
        test::require(ours[i] == table[i],
                      "SDL layout entry " + std::to_string(i));
    }
}

std::vector<uint32_t> compile(const char* source, shaderc_shader_kind kind) {
    const shaderc::Compiler compiler;
    const auto result = compiler.CompileGlslToSpv(source, kind, "test");
    test::require(result.GetCompilationStatus() ==
                      shaderc_compilation_status_success,
                  result.GetErrorMessage());
    return {result.cbegin(), result.cend()};
}

// The bindings the translated shaders use.
constexpr const char* kVertex = R"(#version 450
layout(location = 0) in uvec4 a0;
layout(std140, set = 1, binding = 0) uniform VsRegs { vec4 c[256]; };
layout(std140, set = 1, binding = 1) uniform VsDraw {
    ivec4 block_base[4];
    vec4 clip_adjust;
};
void main() {
    gl_Position = vec4(uintBitsToFloat(a0.xy) + c[0].xy, 0.0, 1.0);
}
)";
constexpr const char* kPixel = R"(#version 450
layout(std140, set = 3, binding = 0) uniform PsRegs { vec4 c[256]; };
layout(std140, set = 3, binding = 1) uniform PsDraw {
    ivec4 block_base[4];
    vec4 alpha_test;
};
layout(set = 2, binding = 0) uniform sampler2D s;
layout(std430, set = 2, binding = 1) readonly buffer PsBlocks { vec4 v[]; };
layout(location = 0) out vec4 color;
void main() { color = texture(s, vec2(0.5)) * v[block_base[0].x + 1]; }
)";
struct Shaders {
    std::vector<uint32_t> vertex =
        compile(kVertex, shaderc_glsl_vertex_shader);
    std::vector<uint32_t> pixel =
        compile(kPixel, shaderc_glsl_fragment_shader);
    std::vector<uint32_t> swizzle_vertex =
        compile(kSwizzleVertex, shaderc_glsl_vertex_shader);
    std::vector<uint32_t> swizzle_fragment =
        compile(kSwizzleFragment, shaderc_glsl_fragment_shader);
    std::vector<uint32_t> block =
        compile(kBlockFragment, shaderc_glsl_fragment_shader);
    std::vector<uint32_t> empty =
        compile(kEmptyFragment, shaderc_glsl_fragment_shader);
};

Renderer* headless(const Shaders& shaders) {
    NlRenderConfig config{};
    config.debug = true;
    config.swizzle_vertex = {shaders.swizzle_vertex.data(),
                             shaders.swizzle_vertex.size()};
    config.swizzle_fragment = {shaders.swizzle_fragment.data(),
                               shaders.swizzle_fragment.size()};
    config.block_fragment = {shaders.block.data(), shaders.block.size()};
    config.empty_fragment = {shaders.empty.data(), shaders.empty.size()};
    std::array<uint8_t, 256> error{};
    Renderer* renderer = nl_render_create(&config, error.data(), error.size());
    if (renderer == nullptr) {
        std::printf("skipped, no Vulkan device: %s\n",
                    reinterpret_cast<const char*>(error.data()));
    }
    return renderer;
}

// A one-texel orange texture whose red and blue are asked for swapped.
uint64_t blue_texture(Renderer* renderer) {
    NlTextureKey key{};
    key.image = 0x2000;
    key.width = key.height = 1;
    key.select[0] = 2;
    key.select[1] = 1;
    key.select[2] = 0;
    key.select[3] = 3;
    const std::array<uint8_t, 4> texel{255, 128, 0, 255};
    test::require(nl_render_find_texture(renderer, &key).state == NeedBytes,
                  "a new texture asks for its bytes");
    test::require(nl_render_check_texture(renderer, &key, texel.data(), 4,
                                          nullptr, 0)
                          .state == NeedData,
                  "new bytes ask for the texture");
    const NlTextureLevel level{1, 1, texel.data(), texel.size()};
    const NlTextureData data{8, &level, 1, 1};
    const uint64_t texture = nl_render_upload_texture(renderer, &key, &data);
    test::require(texture != 0, "texture upload");
    test::require(nl_render_find_texture(renderer, &key).handle == texture,
                  "a texture is checked once a frame");
    return texture;
}

NlImage screen_buffer() {
    NlImage image{};
    image.address = 0x1000;
    image.format = 0x1A;
    image.width = image.height = 64;
    image.bound = true;
    return image;
}

void test_drawn_slices_form_a_volume(Renderer* renderer) {
    const float color[4] = {1, 0, 0, 1};
    std::array<uint8_t, 128> error{};
    NlImage image = screen_buffer();
    image.address = 0x9000;
    image.width = image.height = 8;
    for (image.slice = 0; image.slice < 2; ++image.slice) {
        test::require(nl_render_clear_color(renderer, &image, color,
                                            error.data(), error.size()),
                      "a slice is cleared");
    }
    NlTextureKey key{};
    key.image = image.address;
    key.format = image.format;
    key.width = key.height = 8;
    key.depth = 2;
    key.mip_count = 1;
    for (uint8_t i = 0; i < 4; ++i) {
        key.select[i] = i;
    }
    constexpr uint32_t kVolumeSampler = 4;
    key.kind = kVolumeSampler;
    const auto volume = nl_render_find_texture(renderer, &key);
    test::require(volume.state == Ready && volume.handle != 0,
                  "drawn slices are sampled as a volume");
    test::require(nl_render_find_texture(renderer, &key).handle ==
                      volume.handle,
                  "an unchanged volume is kept");
    key.depth = 3;
    test::require(nl_render_find_texture(renderer, &key).state == NeedBytes,
                  "a volume with a slice not drawn comes from memory");
}

void test_a_volume_gains_levels_drawn_later(Renderer* renderer) {
    const float color[4] = {0, 1, 0, 1};
    std::array<uint8_t, 128> error{};
    NlImage image = screen_buffer();
    image.address = 0xA000;
    image.width = image.height = 8;
    const auto clear = [&](const char* what) {
        test::require(nl_render_clear_color(renderer, &image, color,
                                            error.data(), error.size()),
                      what);
    };
    for (image.slice = 0; image.slice < 2; ++image.slice) {
        clear("a slice of the first level is cleared");
    }
    NlTextureKey key{};
    key.image = image.address;
    key.format = image.format;
    key.width = key.height = 8;
    key.depth = 2;
    key.mip_count = 2;
    for (uint8_t i = 0; i < 4; ++i) {
        key.select[i] = i;
    }
    constexpr uint32_t kVolumeSampler = 4;
    key.kind = kVolumeSampler;
    test::require(nl_render_find_texture(renderer, &key).state == Ready,
                  "a volume is sampled with one level drawn");
    image.slice = 0;
    image.mip = 1;
    image.width = image.height = 4;
    clear("the second level is cleared");
    test::require(nl_render_find_texture(renderer, &key).state == Ready,
                  "a level drawn later joins the volume");
}

// A white-scaled textured triangle over the left and bottom half.
void draw_triangle(Renderer* renderer, const Shaders& shaders,
                   uint64_t texture) {
    const auto bits = [](float value) { return std::bit_cast<uint32_t>(value); };
    const std::array<uint32_t, 12> positions{
        bits(-1), bits(-1), 0, 0, bits(-1), bits(1),
        0,        0,        bits(1), bits(-1), 0, 0};
    const NlVertexStream stream{positions.data(), 3, 0, false, false};
    const std::array<uint32_t, 3> indices{0, 1, 2};
    std::array<uint32_t, 1024> registers{};
    const std::array<float, 8> blocks{0, 0, 0, 0, 1, 1, 1, 1};
    const NlBinding binding{texture, 0, {}};

    NlDraw draw{};
    draw.vertex.shader.code = {shaders.vertex.data(), shaders.vertex.size()};
    draw.vertex.shader.id[0] = 1;
    draw.vertex.registers = registers.data();
    draw.pixel.shader.code = {shaders.pixel.data(), shaders.pixel.size()};
    draw.pixel.shader.id[0] = 2;
    draw.pixel.shader.sampler_count = 1;
    draw.pixel.shader.storage_count = 1;
    draw.pixel.registers = registers.data();
    draw.pixel.blocks = reinterpret_cast<const uint8_t*>(blocks.data());
    draw.pixel.block_bytes = sizeof(blocks);
    draw.pixel.bindings = &binding;
    draw.pixel.binding_count = 1;
    draw.pipeline.topology = 2;
    draw.pipeline.color[0].write_mask = 0xF;
    draw.streams = &stream;
    draw.stream_count = 1;
    draw.indices = indices.data();
    draw.index_count = 3;
    draw.instance_count = 1;
    const float viewport[6] = {0, 0, 64, 64, 0, 1};
    std::copy(std::begin(viewport), std::end(viewport), draw.viewport);
    draw.scissor[2] = draw.scissor[3] = 64;
    draw.colors[0] = screen_buffer();
    std::array<uint8_t, 256> error{};
    const bool drawn =
        nl_render_draw(renderer, &draw, error.data(), error.size());
    test::require(drawn, reinterpret_cast<const char*>(error.data()));
}

// Drawing over an sRGB picture through the plain format keeps the rest of it.
void test_srgb_and_plain_share_memory(Renderer* renderer,
                                      const Shaders& shaders,
                                      uint64_t texture) {
    const std::array<float, 4> white{1, 1, 1, 1};
    std::array<uint8_t, 256> error{};
    NlImage image = screen_buffer();
    image.format = 0x41A;
    test::require(nl_render_clear_color(renderer, &image, white.data(),
                                        error.data(), error.size()),
                  "the sRGB form is cleared");
    draw_triangle(renderer, shaders, texture);
    NlTextureKey key{};
    key.image = image.address;
    key.format = 0x1A;
    key.width = key.height = 64;
    for (uint8_t i = 0; i < 4; ++i) {
        key.select[i] = i;
    }
    const auto shown = nl_render_find_texture(renderer, &key);
    test::require(nl_render_scan_out(renderer, 0, shown.handle, 64, 64,
                                     error.data(), error.size()),
                  "shared memory scan-out");
    nl_render_swap(renderer);
    std::vector<uint8_t> pixels(64 * 64 * 4);
    test::require(nl_render_read_screen(renderer, 0, pixels.data(),
                                        pixels.size(), error.data(),
                                        error.size()),
                  "shared memory read back");
    const uint8_t* outside = pixels.data() + (8 * 64 + 56) * 4;
    test::require(outside[0] == 255 && outside[1] == 255 && outside[2] == 255,
                  "the sRGB picture is still there outside the triangle");
}

void test_triangle(Renderer* renderer, const Shaders& shaders) {
    const uint64_t texture = blue_texture(renderer);
    const NlImage image = screen_buffer();
    const std::array<float, 4> red{1, 0, 0, 1};
    std::array<uint8_t, 256> error{};
    test::require(nl_render_clear_color(renderer, &image, red.data(),
                                        error.data(), error.size()),
                  "clear");
    test_drawn_slices_form_a_volume(renderer);
    test_a_volume_gains_levels_drawn_later(renderer);
    draw_triangle(renderer, shaders, texture);

    NlTextureKey key{};
    key.image = image.address;
    key.format = image.format;
    key.width = key.height = 64;
    key.select[1] = 1;
    key.select[2] = 2;
    key.select[3] = 3;
    const auto shown = nl_render_find_texture(renderer, &key);
    test::require(shown.state == Ready && shown.handle != 0,
                  "a drawn buffer is found as a texture");
    test::require(nl_render_scan_out(renderer, 0, shown.handle, 64, 64,
                                     error.data(), error.size()),
                  "scan-out");
    nl_render_swap(renderer);
    std::vector<uint8_t> pixels(64 * 64 * 4);
    test::require(nl_render_read_screen(renderer, 0, pixels.data(),
                                        pixels.size(), error.data(),
                                        error.size()),
                  "read back");
    const auto at = [&](int x, int y) {
        const uint8_t* p = pixels.data() + (y * 64 + x) * 4;
        return std::array<int, 3>{p[0], p[1], p[2]};
    };
    // Clip space has y up and the picture's rows start at the top.
    test::require(at(8, 56) == std::array<int, 3>{0, 128, 255},
                  "triangle shows the swizzled texture");
    test::require(at(56, 8) == std::array<int, 3>{255, 0, 0},
                  "outside the triangle keeps the clear colour");
    test_srgb_and_plain_share_memory(renderer, shaders, texture);
}


struct DrawnBlock {
    uint32_t address;
    uint32_t target_format;
    uint32_t texture_format;
    std::array<uint32_t, 4> bits;
};

// Red and green ends; two rows of green, then two a third of the way.
constexpr DrawnBlock kBc3Block{
    0xB000, 0x122, 0x033, {0x0000FFFF, 0, 0x07E0F800, 0xAAAA5555}};
constexpr DrawnBlock kBc1Block{
    0xC000, 0x11F, 0x031, {0xF800, 0x07E0, 0x5555, 0xAAAA}};

void test_drawn_blocks_are_unpacked(Renderer* renderer,
                                    const DrawnBlock& block) {
    const auto color = std::bit_cast<std::array<float, 4>>(block.bits);
    std::array<uint8_t, 256> error{};
    NlImage image = screen_buffer();
    image.address = block.address;
    image.format = block.target_format;
    image.width = image.height = 16;
    test::require(nl_render_clear_color(renderer, &image, color.data(),
                                        error.data(), error.size()),
                  "blocks are written");
    NlTextureKey key{};
    key.image = image.address;
    key.format = block.texture_format;
    key.width = key.height = 64;
    for (uint8_t i = 0; i < 4; ++i) {
        key.select[i] = i;
    }
    const auto shown = nl_render_find_texture(renderer, &key);
    test::require(shown.state == Ready && shown.handle != 0,
                  "drawn blocks are found as a texture");
    test::require(nl_render_scan_out(renderer, 0, shown.handle, 64, 64,
                                     error.data(), error.size()),
                  "blocks scan-out");
    nl_render_swap(renderer);
    std::vector<uint8_t> pixels(64 * 64 * 4);
    test::require(nl_render_read_screen(renderer, 0, pixels.data(),
                                        pixels.size(), error.data(),
                                        error.size()),
                  "blocks read back");
    const auto at = [&](int x, int y) {
        const uint8_t* p = pixels.data() + (y * 64 + x) * 4;
        return std::array<int, 3>{p[0], p[1], p[2]};
    };
    test::require(at(9, 4) == std::array<int, 3>{0, 255, 0},
                  "a block's first rows show its second colour");
    test::require(at(9, 7) == std::array<int, 3>{170, 85, 0},
                  "a block's last rows show the mix");
}

// Events go through the same pump the windows' events do.
void test_controls(Renderer* renderer) {
    std::array<uint8_t, 0xAC> sample{};
    SDL_Event event{};
    event.key.type = SDL_EVENT_KEY_DOWN;
    event.key.scancode = SDL_SCANCODE_SPACE;
    event.key.down = true;
    test::require(SDL_PushEvent(&event), "the key event is queued");
    test::require(nl_render_pump_events(renderer), "a key does not close");
    nl_render_read_gamepad(renderer, sample.data());
    test::require(sample[2] == 0x80 && sample[0x59] == 3,
                  "space holds A and nothing is touched");

    event.key.type = SDL_EVENT_KEY_UP;
    event.key.down = false;
    test::require(SDL_PushEvent(&event), "the release is queued");
    nl_render_pump_events(renderer);
    nl_render_read_gamepad(renderer, sample.data());
    test::require(sample[2] == 0, "A is released");

    event = {};
    event.type = SDL_EVENT_QUIT;
    test::require(SDL_PushEvent(&event), "the quit event is queued");
    test::require(!nl_render_pump_events(renderer), "quit closes");
}
}  // namespace

int main() {
    test_sdl_layout();
    const Shaders shaders;
    Renderer* renderer = headless(shaders);
    if (renderer == nullptr) {
        return kSkipped;
    }
    test_triangle(renderer, shaders);
    test_drawn_blocks_are_unpacked(renderer, kBc3Block);
    test_drawn_blocks_are_unpacked(renderer, kBc1Block);
    test_controls(renderer);
    nl_render_destroy(renderer);
    return 0;
}
