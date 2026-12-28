#[path = "common/shaders.rs"]
mod shaders;

use nl_shader::pack::{STAGE_PIXEL, STAGE_VERTEX, ShaderPack};
use nl_tools::pack_build::build_shader_pack;
use nl_tools::shader::Stage;
use nl_tools::translate::translate_corpus;
use shaders::{alu_program, export_program, make_shader, unsupported_program};

#[test]
fn failures_are_grouped_by_reason_the_most_frequent_first() {
    let good = make_shader(Stage::Vertex, alu_program(0x00), 0);
    let corpus = [
        good.clone(),
        good,
        make_shader(Stage::Vertex, alu_program(0x7E), 1),
        make_shader(Stage::Vertex, alu_program(0x7E), 2),
        make_shader(Stage::Pixel, export_program(0, 0), 0),
        make_shader(Stage::Pixel, unsupported_program(), 3),
        make_shader(Stage::Pixel, export_program(0, 0), 40),
        make_shader(Stage::Pixel, export_program(0, 0), 0xFF),
    ];
    let coverage = translate_corpus(&corpus, 2);

    let vertex = &coverage.vertex;
    assert_eq!(
        (vertex.distinct, vertex.translated, vertex.failed),
        (3, 1, 2)
    );
    let pixel = &coverage.pixel;
    assert_eq!((pixel.distinct, pixel.translated, pixel.failed), (4, 2, 2));
    let reasons: Vec<_> = coverage.groups.iter().map(|g| g.reason.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "unsupported ALU op2 0x7e",
            "unsupported CF opcode 0x20",
            "semantic id out of range"
        ]
    );
    let first = &coverage.groups[0];
    assert_eq!((first.count, first.vertex_count), (2, 2));
    assert_eq!(first.examples.len(), 2);
    assert_eq!(first.examples[0], corpus[2].id_hex());
    assert_eq!(coverage.groups[2].pixel_count, 1);
    assert_eq!(pixel.semantic_out_of_range, 1);
    assert_eq!(pixel.highest_semantic, 40);
    assert_eq!(pixel.unused_semantic, 1);
}

#[test]
fn the_report_counts_what_the_shaders_declare() {
    let corpus = [
        make_shader(Stage::Vertex, alu_program(0x00), 0),
        make_shader(Stage::Pixel, export_program(0, 0), 0),
    ];
    let coverage = translate_corpus(&corpus, 1);
    assert_eq!(coverage.pixel.most_color_outputs, 1);
    assert_eq!(coverage.pixel.most_samplers, 0);
    assert_eq!(coverage.vertex.sampling_shaders, 0);
    assert!(
        coverage
            .report()
            .contains("resource maxima over translated shaders")
    );
}

#[test]
fn the_summary_and_the_report_name_no_places() {
    let corpus = [
        make_shader(Stage::Vertex, alu_program(0x00), 0),
        make_shader(Stage::Pixel, unsupported_program(), 0),
    ];
    let coverage = translate_corpus(&corpus, 1);
    assert_eq!(
        coverage.summary(),
        "VS distinct=1 translated=1 failed=0  PS distinct=1 translated=0 failed=1\n"
    );
    let report = coverage.report();
    assert!(report.contains("unsupported CF opcode 0x20"));
    assert!(report.contains("highest semantic id"));
    assert!(!report.contains("byte"));
}

#[test]
fn a_built_pack_finds_each_translated_shader() {
    let vertex = make_shader(Stage::Vertex, export_program(1, 60), 0);
    let pixel = make_shader(Stage::Pixel, export_program(0, 0), 5);
    let broken = make_shader(Stage::Pixel, unsupported_program(), 0);
    let corpus = [
        pixel.clone(),
        vertex.clone(),
        vertex.clone(),
        broken.clone(),
    ];

    let build = build_shader_pack(&corpus, 2).unwrap();
    assert_eq!((build.distinct, build.written, build.failed), (3, 2, 1));
    assert_eq!(
        build.summary(),
        format!(
            "distinct=3 written=2 failed=1 bytes={}\n",
            build.bytes.len()
        )
    );

    let pack = ShaderPack::parse(&build.bytes).unwrap();
    assert_eq!(pack.len(), 2);
    let found_vertex = pack.find(&vertex.id(), STAGE_VERTEX).unwrap();
    assert_eq!(found_vertex.spirv[0], 0x0723_0203);
    let found_pixel = pack.find(&pixel.id(), STAGE_PIXEL).unwrap();
    assert_eq!(found_pixel.interface.inputs.len(), 1);
    assert_eq!(found_pixel.interface.inputs[0].semantic, 5);
    assert_eq!(found_pixel.interface.outputs.len(), 1);
    assert!(pack.find(&broken.id(), STAGE_PIXEL).is_none());
}
