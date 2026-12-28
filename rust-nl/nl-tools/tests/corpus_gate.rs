//! Runs over a game's own shaders, and passes without doing anything unless
//! the variables name them: the content folder, and how many vertex and pixel
//! shaders its `Common/Shaders` holds.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nl_tools::bytes::le32;
use nl_tools::shader::Stage;
use nl_tools::walk::walk_content;

const CF_CALL_FS: u32 = 19;

fn calls_fetch(bytes: &[u8]) -> bool {
    le32(bytes, 0) == Some(0) && le32(bytes, 4).is_some_and(|w| (w >> 23) & 0x7F == CF_CALL_FS)
}

/// Vertex programs counted straight from the bytes, knowing no container.
fn count_vertex_programs(folder: &Path) -> usize {
    let mut total = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            total += count_vertex_programs(&path);
        } else if path.extension().is_some_and(|e| e == "sharcfb") {
            let bytes = fs::read(&path).unwrap();
            total += (0..bytes.len())
                .step_by(4)
                .filter(|&at| calls_fetch(&bytes[at..]))
                .count();
        }
    }
    total
}

#[test]
fn the_content_folder_gives_every_vertex_program_and_stable_ids() {
    let Some(content) = std::env::var_os("NWIIU_WWHD_CONTENT") else {
        eprintln!("skipped: set NWIIU_WWHD_CONTENT to run the corpus gate");
        return;
    };
    let folder = Path::new(&content).join("Common").join("Shaders");
    assert!(
        folder.exists(),
        "NWIIU_WWHD_CONTENT/Common/Shaders must exist"
    );

    let (_, found) = walk_content(&folder);
    let count = |stage| found.iter().filter(|s| s.stage == stage).count();
    let (vertex, pixel) = (count(Stage::Vertex), count(Stage::Pixel));
    assert_eq!(vertex, count_vertex_programs(&folder));
    if let Ok(expected) = std::env::var("NWIIU_EXPECTED_SHADERS") {
        assert_eq!(format!("{vertex},{pixel}"), expected);
    }
    for shader in found.iter().filter(|s| s.stage == Stage::Vertex) {
        assert!(calls_fetch(&shader.program));
    }
    // Shaders repeat across archives, so equal ids have to mean equal bytes.
    let mut by_id = BTreeMap::new();
    for shader in &found {
        let first = *by_id.entry(shader.id()).or_insert(shader);
        assert_eq!(first.stage, shader.stage);
        assert_eq!(first.regs, shader.regs);
        assert_eq!(first.program, shader.program);
    }
}
