use crate::fetch::tests::{input, program as fetch_program};
use crate::{
    NlSamplerEntry, NlSamplerKind, NlUniformBlockRef, translate_latte, translate_latte_pixel,
    translate_latte_vertex,
};

const END: u32 = 1 << 21;
const LAST: u32 = 1 << 31;
const EXPORT: u32 = 0x27 << 23;
const ALU_CLAUSE: u32 = 0x08 << 26;
const TEX_CLAUSE: u32 = 0x01 << 23;
const PIXEL: u32 = 0;
const PARAMETER: u32 = 2;
const WRITE: u32 = 1 << 4;
const XYZW: u32 = 1 << 3 | 2 << 6 | 3 << 9;
const LITERAL: u32 = 253;

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

fn export(kind: u32, base: u32, gpr: u32) -> [u32; 2] {
    [base | kind << 13 | gpr << 15, EXPORT | END | XYZW]
}

fn op2(opcode: u32, a: u32, b: u32, gpr: u32, channel: u32) -> [u32; 2] {
    [a | b << 13, WRITE | opcode << 7 | gpr << 21 | channel << 29]
}

/// An ALU clause of these slots, then a colour export of R1.
fn alu_program(slots: &[[u32; 2]]) -> Vec<u8> {
    let count = slots.len() as u32 - 1;
    let mut words = vec![2, ALU_CLAUSE | count << 18];
    words.extend(export(PIXEL, 0, 1));
    words.extend(slots.iter().flatten());
    bytes(&words)
}

fn pixel_glsl(program: &[u8]) -> String {
    translate_latte_pixel(&[], program).unwrap().glsl
}

#[test]
fn an_export_writes_the_register_to_its_colour_target() {
    let stage = translate_latte_pixel(&[], &bytes(&export(PIXEL, 2, 5))).unwrap();
    assert_eq!(stage.color_outputs, [2]);
    assert!(stage.glsl.contains("  outColor2 = R[5];\n"));
}

#[test]
fn a_vertex_export_lands_at_its_semantic_location() {
    let regs = [0, 0, 0, 1, 7];
    let stage = translate_latte_vertex(&regs, &bytes(&export(PARAMETER, 0, 3))).unwrap();
    assert_eq!(stage.output_semantics, [7]);
    assert!(stage.glsl.contains("layout(location=7) out vec4 v7;\n"));
    assert!(stage.glsl.contains("  v7 = R[3];\n"));
}

#[test]
fn a_group_reads_every_operand_before_it_writes() {
    let mut first = op2(0x19, 2, 0, 1, 0);
    let mut second = op2(0x19, 1, 0, 2, 1);
    first[0] &= !LAST;
    second[0] |= LAST;
    let glsl = pixel_glsl(&alu_program(&[first, second]));
    let last_read = glsl.find("float alu0_1 = R[1].x;").unwrap();
    assert!(glsl.find("R[1].x = alu0_0;").unwrap() > last_read);
}

#[test]
fn a_literal_follows_its_group() {
    let mut mov = op2(0x19, LITERAL, 0, 1, 0);
    mov[0] |= LAST;
    let glsl = pixel_glsl(&alu_program(&[mov, [0x3F80_0000, 0]]));
    assert!(glsl.contains("float alu0_0 = uintBitsToFloat(1065353216u);"));
}

#[test]
fn a_one_stage_multiply_gives_zero_when_an_operand_is_zero() {
    let mut mul = op2(0x01, 2, 3, 1, 0);
    mul[0] |= LAST;
    let glsl = pixel_glsl(&alu_program(&[mul]));
    assert!(glsl.contains("float mulLegacy(float a, float b)"));
    assert!(glsl.contains("float alu0_0 = mulLegacy(R[2].x, R[3].x);"));
}

#[test]
fn a_dot_product_numbers_the_blocks_of_its_second_operand_first() {
    let lanes = [0, 1, 2, 3].map(|channel| {
        let mut lane = op2(0x50, 128, 129, 1, channel);
        lane[0] |= if channel == 3 { LAST } else { 0 };
        lane
    });
    let program = alu_program(&lanes);
    let fetch = fetch_program(&[input()]);
    let pair = translate_latte(&[], &bytes(&export(1, 60, 1)), &program, &fetch).unwrap();
    let block = |vector| NlUniformBlockRef { block: 0, vector };
    assert_eq!(pair.fragment_uniform_blocks, [block(1), block(0)]);
}

#[test]
fn a_texture_sample_declares_a_sampler_for_its_unit() {
    let sample = [0x10 | 4 << 8, 1 | XYZW << 9 | 3 << 28 | 8 << 21];
    let coordinates = 4 << 15 | 1 << 23 | 4 << 26;
    let mut words = vec![2, TEX_CLAUSE];
    words.extend(export(PIXEL, 0, 1));
    words.extend(sample);
    words.extend([coordinates, 0]);
    let stage = translate_latte_pixel(&[], &bytes(&words)).unwrap();
    let unit = NlSamplerEntry {
        unit: 4,
        sampler: 4,
        kind: NlSamplerKind::Plain2D,
    };
    assert_eq!(stage.samplers, [unit]);
    assert!(stage.glsl.contains("uniform sampler2D tex4;"));
    assert!(
        stage
            .glsl
            .contains("texture(tex4, vec2(R[0].x, R[0].y), 0.5)")
    );
}

#[test]
fn a_block_fetch_reads_the_block_buffer() {
    let fetch = [
        2 << 5 | 0x82 << 8,
        1 | XYZW << 9 | 35 << 22,
        32 | 2 << 16,
        0,
    ];
    let mut words = vec![2, TEX_CLAUSE];
    words.extend(export(PIXEL, 0, 1));
    words.extend(fetch);
    let stage = translate_latte_pixel(&[], &bytes(&words)).unwrap();
    assert_eq!(stage.uniform_blocks, [2]);
    assert!(stage.computed_block_index);
    assert!(stage.glsl.contains("binding=0) readonly buffer PsBlocks"));
    let read = "swap32(v[block_base[0][2] + floatBitsToInt(R[0].x) + 2])";
    assert!(stage.glsl.contains(read));
}

#[test]
fn a_pixel_input_with_no_vertex_output_takes_its_default() {
    let regs = [0, 0, 2, 0, 0, 5 | 1 << 10, 0xFF | 1 << 8];
    let stage = translate_latte_pixel(&regs, &bytes(&export(PIXEL, 0, 1))).unwrap();
    assert!(stage.glsl.contains("layout(location=5) in flat vec4 v5;\n"));
    assert!(stage.glsl.contains("  R[1] = vec4(0.0, 0.0, 0.0, 1.0);\n"));
}

#[test]
fn a_loop_end_without_a_start_is_refused() {
    let program = bytes(&[0, 0x05 << 23 | END]);
    let error = translate_latte_pixel(&[], &program).unwrap_err();
    assert_eq!(error.reason, "loop end without start");
}

#[test]
fn an_unsupported_instruction_names_its_stage_offset_and_words() {
    let program = bytes(&[1, 0x1F << 23]);
    let error = translate_latte_pixel(&[], &program).unwrap_err();
    assert_eq!(error.reason, "unsupported CF opcode 0x1f");
    assert_eq!(error.place, "pixel byte 0x0 raw=0x00000001:0x0f800000");
}

#[test]
fn a_clause_past_the_end_of_the_program_is_refused() {
    let program = bytes(&[100, ALU_CLAUSE]);
    let error = translate_latte_vertex(&[], &program).unwrap_err();
    assert_eq!(error.reason, "truncated program");
    assert_eq!(error.place, "vertex byte 800");
}

#[test]
fn a_shader_pair_puts_attributes_in_the_registers_the_semantic_table_names() {
    let mut regs = [0; 20];
    regs[16] = 2;
    regs[17] = 9;
    let vertex = bytes(&export(1, 60, 1));
    let pixel = bytes(&export(PIXEL, 0, 1));
    let fetch = fetch_program(&[input()]);
    let pair = translate_latte(&regs, &vertex, &pixel, &fetch).unwrap();
    assert!(
        pair.vertex_glsl
            .contains("layout(location=0) in vec4 a0;\n")
    );
    assert!(
        pair.vertex_glsl
            .contains("  R[2] = vec4(a0.x, a0.y, a0.z, a0.w);\n")
    );
}

#[test]
fn a_texel_fetch_and_texture_info_emit_integer_queries() {
    let info_sel = 1 << 3 | 7 << 6 | 7 << 9;
    let info = [
        0x04,
        1 | info_sel << 9 | 0xF << 28,
        3 << 20 | 3 << 23 | 4 << 26 | 3 << 29,
        0,
    ];
    let ld = [0x03 | 2 << 16, XYZW << 9, 1 << 23 | 4 << 26 | 3 << 29, 0];
    let mut words = vec![2, TEX_CLAUSE | 1 << 10];
    words.extend(export(PIXEL, 0, 0));
    words.extend(info);
    words.extend(ld);
    let stage = translate_latte_pixel(&[], &bytes(&words)).unwrap();
    let unit = NlSamplerEntry {
        unit: 0,
        sampler: 0,
        kind: NlSamplerKind::Plain2D,
    };
    assert_eq!(stage.samplers, [unit]);
    assert!(stage.glsl.contains(
        "intBitsToFloat(ivec4(textureSize(tex0, floatBitsToInt(R[0].w)), 1, textureQueryLevels(tex0)))"
    ));
    assert!(stage.glsl.contains(
        "texelFetch(tex0, ivec2(floatBitsToInt(R[2].x), floatBitsToInt(R[2].y)), floatBitsToInt(R[2].w))"
    ));
}
