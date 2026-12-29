use nl_shader::{
    NlSamplerEntry, NlSamplerKind, ShaderStage, compile_latte_shader, translate_latte_pixel,
    translate_latte_vertex,
};

const END: u32 = 1 << 21;
const LAST: u32 = 1 << 31;
const EXPORT: u32 = 0x27 << 23;
const ALU_CLAUSE: u32 = 0x08 << 26;
const TEX_CLAUSE: u32 = 0x01 << 23;
const WRITE: u32 = 1 << 4;
const XYZW: u32 = 1 << 3 | 2 << 6 | 3 << 9;
const IDENTITY_DST: u32 = (1 << 12) | (2 << 15) | (3 << 18);
const ONE_CH_DST: u32 = 0xF000_0000 | (7 << 12) | (7 << 15) | (7 << 18);

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn export(kind: u32, base: u32, gpr: u32) -> [u32; 2] {
    [base | (kind << 13) | (gpr << 15), EXPORT | END | XYZW]
}

fn cf_normal(addr: u32, opcode: u32, count: u32) -> u32 {
    (addr & 0xFFFF) | ((count.saturating_sub(1)) << 10) | (opcode << 23) | LAST
}

fn two_src(a_chan: u32, b_chan: u32) -> u32 {
    1 | (a_chan << 10) | (1 << 13) | (b_chan << 23) | LAST
}

fn single_alu_program(w0: u32, w1: u32, pixel: bool) -> Vec<u8> {
    let kind = if pixel { 0 } else { 1 };
    let base = if pixel { 0 } else { 60 };
    let mut words = vec![2, ALU_CLAUSE | LAST];
    words.extend(export(kind, base, 0));
    words.extend([w0, w1]);
    bytes(&words)
}

fn tex_program(opcode: u32, w1: u32, w2: u32, pixel: bool) -> Vec<u8> {
    let kind = if pixel { 0 } else { 1 };
    let base = if pixel { 0 } else { 60 };
    let mut words = vec![2, TEX_CLAUSE | LAST];
    words.extend(export(kind, base, 0));
    words.extend([opcode, w1, w2, 0]);
    bytes(&words)
}

fn block_fetch_program(resource: u32, w1_extra: u32, w2: u32) -> Vec<u8> {
    let mut words = vec![2, TEX_CLAUSE | LAST];
    words.extend(export(1, 60, 0));
    words.extend([
        (2 << 5) | (resource << 8) | (1 << 16) | (15 << 26),
        IDENTITY_DST | w1_extra,
        w2,
        0,
    ]);
    bytes(&words)
}

fn dot_vertex_program(ieee: bool, times_two: bool, clamp: bool) -> Vec<u8> {
    let opcode = if ieee { 0x51 } else { 0x50 };
    let flags = (u32::from(times_two) << 5) | (u32::from(clamp) << 31);
    let mut words = vec![2, ALU_CLAUSE | (7 << 18) | LAST];
    words.extend(export(1, 60, 0));
    for slot in 0..2 {
        for ch in 0..4 {
            let last = if ch == 3 { LAST } else { 0 };
            let write = if ch == slot { WRITE } else { 0 };
            let w0 = 1 | (ch << 10) | (256 << 13) | (ch << 23) | last;
            let w1 = (opcode << 7) | write | flags | (ch << 29);
            words.extend([w0, w1]);
        }
    }
    bytes(&words)
}

#[test]
fn dot4_variants_scale_clamp_and_ieee() {
    let legacy = translate_latte_vertex(&[], &dot_vertex_program(false, false, false)).unwrap();
    assert!(legacy.glsl.contains("mulLegacy(") && legacy.glsl.contains("dotResult"));

    let ieee = translate_latte_vertex(&[], &dot_vertex_program(true, false, false)).unwrap();
    assert!(!ieee.glsl.contains("mulLegacy("));
    assert!(
        ieee.glsl
            .contains("float dotResult1 = (R[1].x * c[0].x) + (R[1].y * c[0].y)")
    );

    let scaled = translate_latte_vertex(&[], &dot_vertex_program(false, true, true)).unwrap();
    assert!(scaled.glsl.contains("clamp(2.0 * ("));
    assert!(scaled.glsl.contains(", 0.0, 1.0);"));
}

#[test]
fn integer_set_unary_and_scalar_clamps() {
    let src = two_src(0, 1);
    for (op, expected) in [
        (0x31, "floatBitsToUint(R[1].x) | floatBitsToUint(R[1].y)"),
        (0x32, "floatBitsToUint(R[1].x) ^ floatBitsToUint(R[1].y)"),
        (0x35, "floatBitsToUint(R[1].x) - floatBitsToUint(R[1].y)"),
        (0x36, "max(floatBitsToInt(R[1].x), floatBitsToInt(R[1].y))"),
        (
            0x39,
            "min(floatBitsToUint(R[1].x), floatBitsToUint(R[1].y))",
        ),
        (0x0C, "intBitsToFloat((R[1].x == R[1].y ? -1 : 0))"),
        (0x0E, "intBitsToFloat((R[1].x >= R[1].y ? -1 : 0))"),
        (0x0F, "intBitsToFloat((R[1].x != R[1].y ? -1 : 0))"),
    ] {
        let glsl = translate_latte_vertex(&[], &single_alu_program(src, (op << 7) | WRITE, false))
            .unwrap()
            .glsl;
        assert!(glsl.contains(expected), "op {op:#x}: {glsl}");
    }

    for (op, expected) in [
        (0x11, "trunc(R[1].x)"),
        (0x33, "~floatBitsToUint(R[1].x)"),
        (0x62, "max(log2(max(0.0, R[1].x)), -3.40282347E+38)"),
        (0x63, "log2(max(0.0, R[1].x))"),
        (0x64, "clamp(1.0 / R[1].x, -3.40282347E+38, 3.40282347E+38)"),
        (0x65, "flushInfinity(1.0 / R[1].x)"),
        (0x66, "(1.0 / R[1].x)"),
        (
            0x67,
            "clamp(1.0 / sqrt(R[1].x), -3.40282347E+38, 3.40282347E+38)",
        ),
        (0x68, "flushInfinity(1.0 / sqrt(R[1].x))"),
        (0x69, "inversesqrt(R[1].x)"),
        (0x6E, "sin(R[1].x * 6.2831853)"),
        (0x6F, "cos(R[1].x * 6.2831853)"),
    ] {
        let glsl =
            translate_latte_vertex(&[], &single_alu_program(1 | LAST, (op << 7) | WRITE, false))
                .unwrap()
                .glsl;
        assert!(glsl.contains(expected), "op {op:#x}: {glsl}");
    }
}

#[test]
fn mul_vs_ieee_and_address_register_relative_ops() {
    let src = two_src(0, 1);
    let legacy = translate_latte_vertex(&[], &single_alu_program(src, (0x01 << 7) | WRITE, false))
        .unwrap()
        .glsl;
    assert!(legacy.contains("mulLegacy(R[1].x, R[1].y)"));
    let ieee = translate_latte_vertex(&[], &single_alu_program(src, (0x02 << 7) | WRITE, false))
        .unwrap()
        .glsl;
    assert!(ieee.contains("R[1].x * R[1].y") && !ieee.contains("mulLegacy"));
    let mad = translate_latte_vertex(
        &[],
        &single_alu_program(src, 1 | (2 << 10) | (0x10 << 13), false),
    )
    .unwrap()
    .glsl;
    assert!(mad.contains("mulLegacy(R[1].x, R[1].y) + R[1].z"));
    let mad_ieee = translate_latte_vertex(
        &[],
        &single_alu_program(src, 1 | (2 << 10) | (0x14 << 13), false),
    )
    .unwrap()
    .glsl;
    assert!(mad_ieee.contains("R[1].x * R[1].y + R[1].z"));

    let mova_floor = translate_latte_vertex(&[], &single_alu_program(1 | LAST, 0x16 << 7, false))
        .unwrap()
        .glsl;
    assert!(mova_floor.contains("AR.x = int(clamp(floor(R[1].x), -256.0, 255.0));"));
    assert!(mova_floor.contains("float alu0_0 = float(int(clamp(floor("));
    let mova_int = translate_latte_vertex(&[], &single_alu_program(1 | LAST, 0x18 << 7, false))
        .unwrap()
        .glsl;
    assert!(mova_int.contains("AR.x = clamp(floatBitsToInt(R[1].x), -256, 255);"));
    assert!(mova_int.contains("float alu0_0 = intBitsToFloat(clamp("));

    let rel_src = translate_latte_vertex(
        &[],
        &single_alu_program(1 | (1 << 9) | LAST, (0x19 << 7) | WRITE, false),
    )
    .unwrap()
    .glsl;
    assert!(rel_src.contains("R[clamp(1 + AR.x, 0, 127)].x"));
    let rel_const = translate_latte_vertex(
        &[],
        &single_alu_program(
            256 | (1 << 9) | (1 << 26) | LAST,
            (0x19 << 7) | WRITE,
            false,
        ),
    )
    .unwrap()
    .glsl;
    assert!(rel_const.contains("c[clamp(0 + AR.y, 0, 255)].x"));
    let rel_dst = translate_latte_vertex(
        &[],
        &single_alu_program(1 | LAST, (0x19 << 7) | WRITE | (3 << 21) | (1 << 28), false),
    )
    .unwrap()
    .glsl;
    assert!(rel_dst.contains("R[clamp(3 + AR.x, 0, 127)].x ="));
}

#[test]
fn kills_and_unsupported_alu_opcodes() {
    let src = two_src(0, 1);
    let fkill = translate_latte_pixel(&[], &single_alu_program(src, 0x2D << 7, true))
        .unwrap()
        .glsl;
    assert!(fkill.contains("if (R[1].x > R[1].y) discard;"));
    let ikill = translate_latte_pixel(&[], &single_alu_program(src, 0x48 << 7, true))
        .unwrap()
        .glsl;
    assert!(ikill.contains("if (floatBitsToInt(R[1].x) >= floatBitsToInt(R[1].y)) discard;"));
    assert_eq!(
        translate_latte_vertex(&[], &single_alu_program(src, 0x2C << 7, false))
            .unwrap_err()
            .reason,
        "kill in vertex shader"
    );
    assert_eq!(
        translate_latte_vertex(&[], &single_alu_program(src, 0x7E << 7, false))
            .unwrap_err()
            .reason,
        "unsupported ALU op2 0x7e"
    );
    assert_eq!(
        translate_latte_vertex(&[], &single_alu_program(src, 0x52 << 7, false))
            .unwrap_err()
            .reason,
        "CUBE group without four lanes"
    );
}

#[test]
fn texture_sampling_offsets_dimensions_gather_and_gradients() {
    let bias = translate_latte_pixel(&[], &tex_program(0x12, 0xF00D_1000, 0x1080_0000, true))
        .unwrap()
        .glsl;
    assert!(bias.contains("texture(tex0, vec2(R[0].x, R[0].y), R[0].w)"));

    let swiz = (7 << 12) | (4 << 15) | (5 << 18);
    let masked = translate_latte_pixel(
        &[],
        &tex_program(0x10, 0xF000_0000 | swiz, 0x1080_0000, true),
    )
    .unwrap()
    .glsl;
    assert!(masked.contains("R[0].x = t.x;") && !masked.contains("R[0].y ="));
    assert!(masked.contains("R[0].z = 0.0;") && masked.contains("R[0].w = 1.0;"));

    let off_bits = 2 | (((-2i32 as u32) & 0x1F) << 5);
    let off = translate_latte_pixel(
        &[],
        &tex_program(0x10, 0xF00D_1000, 0x1080_0000 | off_bits, true),
    )
    .unwrap()
    .glsl;
    assert!(off.contains("textureOffset(tex0, vec2(R[0].x, R[0].y), ivec2(1, -1))"));
    assert_eq!(
        translate_latte_pixel(&[], &tex_program(0x10, 0xF00D_1000, 0x1080_0001, true))
            .unwrap_err()
            .reason,
        "odd texture offset"
    );

    let other_slot = 5 << 15;
    let split = translate_latte_pixel(
        &[],
        &tex_program(0x10, 0xF00D_1000, 0x1080_0000 | other_slot, true),
    )
    .unwrap();
    assert_eq!((split.samplers[0].unit, split.samplers[0].sampler), (0, 5));
    assert!(split.glsl.contains("uniform sampler2D tex0_5;"));

    let vol =
        translate_latte_pixel(&[], &tex_program(0x10, 0xF00D_1000, 0x688 << 20, true)).unwrap();
    assert_eq!(vol.samplers[0].kind, NlSamplerKind::Volume);
    assert!(vol.glsl.contains("uniform sampler3D volume0;"));
    let arr =
        translate_latte_pixel(&[], &tex_program(0x10, 0xB00D_1000, 0x688 << 20, true)).unwrap();
    assert_eq!(arr.samplers[0].kind, NlSamplerKind::Array2D);
    assert!(arr.glsl.contains("uniform sampler2DArray layers0;"));

    assert_eq!(
        translate_latte_pixel(&[], &tex_program(0x06, 0xF00D_1000, 0x1080_0000, true))
            .unwrap_err()
            .reason,
        "unsupported TEX opcode 0x6"
    );
    assert_eq!(
        translate_latte_pixel(&[], &tex_program(0x10, 0xD00D_1000, 0x1080_0000, true))
            .unwrap_err()
            .reason,
        "unnormalized texture coordinates"
    );

    let gather = translate_latte_pixel(&[], &tex_program(0x0F, 0xF00D_1000, 0x1080_0000, true))
        .unwrap()
        .glsl;
    assert!(gather.contains("textureGather(tex0, vec2(R[0].x, R[0].y)).zxyw"));
    assert_eq!(
        translate_latte_pixel(&[], &tex_program(0x0F, 0xF00D_1000, 0x1080_0001, true))
            .unwrap_err()
            .reason,
        "fetch4 with a texel offset"
    );

    let grads_sel = 1 << 23 | 4 << 26 | 4 << 29;
    let gx = translate_latte_pixel(
        &[],
        &tex_program(0x07, 0xF000_0000 | IDENTITY_DST, grads_sel, true),
    )
    .unwrap()
    .glsl;
    let gy = translate_latte_pixel(
        &[],
        &tex_program(0x08, 0xF000_0000 | IDENTITY_DST, grads_sel, true),
    )
    .unwrap()
    .glsl;
    assert!(gx.contains("dFdxFine(vec4(R[0].x, R[0].y, 0.0, 0.0))"));
    assert!(gy.contains("dFdyFine(vec4(R[0].x, R[0].y, 0.0, 0.0))"));
    assert_eq!(
        translate_latte_vertex(&[], &tex_program(0x07, 0xF000_0000, grads_sel, false))
            .unwrap_err()
            .reason,
        "gradient in a vertex shader"
    );

    // Vertex texture sample uses explicit level.
    let vs_z =
        translate_latte_vertex(&[], &tex_program(0x13, 0xF00D_1000, 0x1080_0000, false)).unwrap();
    assert!(
        vs_z.glsl
            .contains("textureLod(tex0, vec2(R[0].x, R[0].y), 0.0)")
    );
    assert_eq!(
        translate_latte_vertex(&[], &tex_program(0x12, 0xF00D_1000, 0x1080_0000, false))
            .unwrap_err()
            .reason,
        "vertex texture sample with a bias"
    );
}

#[test]
fn depth_compare_cube_and_cube_array_compile_to_spirv() {
    let w2 = 0x1080_0000 | (3 << 29);
    let shadow = translate_latte_pixel(&[], &tex_program(0x18, ONE_CH_DST, w2, true)).unwrap();
    assert_eq!(
        shadow.samplers,
        [NlSamplerEntry {
            unit: 0,
            sampler: 0,
            kind: NlSamplerKind::DepthCompare2D
        }]
    );
    assert!(shadow.glsl.contains("uniform sampler2DShadow shadow0;"));
    assert_eq!(
        translate_latte_pixel(&[], &tex_program(0x18, 0xF00D_1000, w2, true))
            .unwrap_err()
            .reason,
        "depth compare result channel"
    );

    let cube = |with_sample: bool, with_index: bool, op: u32| {
        let mut words = vec![
            3,
            (8 << 26) | (3 << 18) | LAST,
            7,
            cf_normal(0, 1, if with_index { 2 } else { 1 }),
        ];
        words.extend(export(0, 0, if with_sample { 2 } else { 0 }));
        let (first, second) = ([2, 2, 0, 1], [1, 0, 2, 2]);
        for lane in 0..4 {
            words.push(
                1 | (first[lane] << 10)
                    | (1 << 13)
                    | (second[lane] << 23)
                    | if lane == 3 { LAST } else { 0 },
            );
            words.push((0x52 << 7) | WRITE | (2 << 21) | ((lane as u32) << 29));
        }
        if with_index {
            words.extend([0x0E | (1 << 16), 0xFFF << 9, 0x6DB << 20, 0]);
        }
        words.extend([
            op | (2 << 16),
            3 | 0xF000_0000 | IDENTITY_DST,
            (1 << 20) | (3 << 26) | (3 << 29),
            0,
        ]);
        bytes(&words)
    };

    let cm = translate_latte_pixel(&[], &cube(true, false, 0x10)).unwrap();
    assert_eq!(cm.samplers[0].kind, NlSamplerKind::Cube);
    assert!(cm.glsl.contains("uniform samplerCube cube0;"));
    assert_eq!(
        compile_latte_shader(cm.glsl.as_bytes(), ShaderStage::Fragment, false).unwrap()[0],
        0x0723_0203
    );
    assert_eq!(
        translate_latte_pixel(&[], &cube(true, false, 0x12))
            .unwrap_err()
            .reason,
        "cube sample form"
    );

    let cma = translate_latte_pixel(&[], &cube(true, true, 0x10)).unwrap();
    assert_eq!(cma.samplers[0].kind, NlSamplerKind::CubeArray);
    assert!(cma.glsl.contains("uniform samplerCubeArray cubeArray0;"));
    assert!(cma.glsl.contains("cubeIndex0 = R[1].w;"));
}

#[test]
fn block_fetch_endianness_errors_and_stage_epilogues() {
    let swapped = translate_latte_vertex(
        &[],
        &block_fetch_program(0x81, (35 << 22) | (2 << 28), (1 << 19) | (2 << 16)),
    )
    .unwrap()
    .glsl;
    assert!(swapped.contains("swap32(v[block_base[0][1] + "));
    let halves = translate_latte_vertex(
        &[],
        &block_fetch_program(0x81, 35 << 22, (1 << 19) | (1 << 16)),
    )
    .unwrap()
    .glsl;
    assert!(halves.contains("swap16(v[block_base[0][1] + "));
    assert_eq!(
        translate_latte_vertex(&[], &block_fetch_program(0x81, 13 << 22, 1 << 19))
            .unwrap_err()
            .reason,
        "block fetch format"
    );
    assert_eq!(
        translate_latte_vertex(&[], &block_fetch_program(0x81, 35 << 22, (1 << 19) | 8))
            .unwrap_err()
            .reason,
        "block fetch offset"
    );

    // Clip-space depth adjustment and alpha test.
    let vs = translate_latte_vertex(&[0, 0, 0, 1, 0], &bytes(&export(1, 60, 0))).unwrap();
    assert!(vs.glsl.contains(
        "gl_Position.z = gl_Position.z * clip_adjust.x + gl_Position.w * clip_adjust.y;"
    ));
    let ps = translate_latte_pixel(&[], &bytes(&export(0, 0, 0))).unwrap();
    assert!(ps.glsl.contains("switch (int(alpha_test.x))"));
    assert_eq!(
        compile_latte_shader(ps.glsl.as_bytes(), ShaderStage::Fragment, false).unwrap()[0],
        0x0723_0203
    );
    let ps1 = translate_latte_pixel(&[], &bytes(&export(0, 1, 0))).unwrap();
    assert!(!ps1.glsl.contains("discard"));

    // Pixel inputs: position, linear, centroid, semantic 0xFF, and count.
    let regs = [0, 0, (1 << 8) | 2, 0, 255, 0xFF, 4 | (1 << 12)];
    let inp = translate_latte_pixel(&regs, &bytes(&export(0, 0, 0))).unwrap();
    assert!(inp.inputs[0].position && !inp.inputs[1].position && inp.inputs[1].linear);
    assert!(inp.glsl.contains("R[0] = gl_FragCoord;"));
    assert!(
        inp.glsl
            .contains("layout(location=4) in noperspective vec4 v4;")
    );
    let cent =
        translate_latte_pixel(&[0, 0, 1, 0, 0, 6 | (1 << 11)], &bytes(&export(0, 0, 0))).unwrap();
    assert!(cent.inputs[0].centroid && cent.glsl.contains("centroid in vec4 v6;"));
    let ff =
        translate_latte_pixel(&[0, 0, 1, 0, 0, 0xFF | (1 << 8)], &bytes(&export(0, 0, 0))).unwrap();
    assert_eq!(ff.inputs[0].semantic, 0xFF);
    assert!(!ff.glsl.contains("v255"));

    // Loop, break, and ALU break.
    let mut loop_words = vec![
        0,
        cf_normal(0, 0x06, 1),
        0,
        cf_normal(0, 0x09, 1),
        0,
        cf_normal(0, 0x05, 1),
    ];
    loop_words.extend(export(1, 60, 0));
    let loop_glsl = translate_latte_vertex(&[], &bytes(&loop_words))
        .unwrap()
        .glsl;
    assert!(
        loop_glsl.contains("int loopStack0 = execStackIndex;")
            && loop_glsl.contains("while (execActive) {")
    );
    let stray = bytes(&[0, cf_normal(0, 0x09, 1)]);
    assert_eq!(
        translate_latte_vertex(&[], &stray).unwrap_err().reason,
        "loop break outside loop"
    );

    let mut alu_brk = vec![
        0,
        cf_normal(0, 0x06, 1),
        4,
        (0x0E << 26) | LAST,
        0,
        cf_normal(0, 0x05, 1),
    ];
    alu_brk.extend(export(1, 60, 0));
    alu_brk.extend([two_src(0, 1), 0x20 << 7]);
    let ab_glsl = translate_latte_vertex(&[], &bytes(&alu_brk)).unwrap().glsl;
    assert!(ab_glsl.contains("if (!pred0_0) { execStackIndex = loopStack0; break; }"));
}
