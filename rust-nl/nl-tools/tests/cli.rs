#[path = "../../nl-analyzer/tests/common/mod.rs"]
mod common;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{ENTRY, TempDir, build_rpx};
use nl_analyzer::{DEFAULT_PROFILE, parse_game_config, sha256};

const USAGE: &str = "usage: nwiiu-recompile [--config <profile.toml>] <game.rpx> <output-directory>
       nwiiu-recompile shader-extract --content <dir> --out <file.raw>
       nwiiu-recompile shader-inspect --in <file.raw> [--id <hex>]
       nwiiu-recompile shader-translate --corpus <file.raw> --report <file.txt>
       nwiiu-recompile shader-build --corpus <file.raw> --out <file.pack>
";

struct Fixture {
    root: TempDir,
    rpx: PathBuf,
    /// A folder that a refused command must leave as it is.
    protected: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        let rpx = root.path().join("fixture.rpx");
        fs::write(&rpx, build_rpx()).unwrap();
        let protected = root.path().join("protected");
        fs::create_dir(&protected).unwrap();
        fs::write(protected.join("sentinel.txt"), "keep").unwrap();
        Self {
            root,
            rpx,
            protected,
        }
    }

    /// A profile that accepts only the fixture's program.
    fn profile(&self) -> PathBuf {
        let path = self.root.path().join("fixture.toml");
        let text = format!(
            "project_name = \"Fixture\"\ntarget_prefix = \"wwhd\"\n[target]\n\
             product_code = \"fixture\"\ntitle_id = \"fixture\"\nsha256 = \"{}\"\n\
             entry_point = 0x{ENTRY:08X}\nname = \"fixture title\"\n",
            sha256(&build_rpx())
        );
        fs::write(&path, text).unwrap();
        path
    }

    fn assert_untouched(&self) {
        let sentinel = fs::read_to_string(self.protected.join("sentinel.txt")).unwrap();
        assert_eq!(sentinel, "keep");
        assert_eq!(fs::read_dir(&self.protected).unwrap().count(), 1);
    }
}

fn run<S: Into<OsString> + Clone>(arguments: &[S]) -> Output {
    let arguments = arguments.iter().cloned().map(Into::into);
    Command::new(env!("CARGO_BIN_EXE_nwiiu-recompile"))
        .args(arguments)
        .output()
        .unwrap()
}

/// The text a program printed, without the host's line ends.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn assert_refused(output: &Output, error: &str) {
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert_eq!(text(&output.stderr), error);
}

#[test]
fn no_arguments_or_too_many_give_the_usage() {
    let fixture = Fixture::new();
    assert_refused(&run::<OsString>(&[]), USAGE);
    let extra = [
        fixture.rpx.clone(),
        fixture.protected.clone(),
        "extra".into(),
    ];
    assert_refused(&run(&extra), USAGE);
    fixture.assert_untouched();
}

#[test]
fn a_damaged_or_unexpected_program_is_refused() {
    let fixture = Fixture::new();
    let bad = fixture.root.path().join("bad.rpx");
    fs::write(&bad, [0; 4]).unwrap();
    let message = "nwiiu-recompile: RPX validation error\n";
    for program in [&bad, &fixture.rpx] {
        assert_refused(&run(&[program, &fixture.protected]), message);
    }
    fixture.assert_untouched();
}

#[test]
fn a_fitting_profile_gives_the_project_and_its_summary() {
    let fixture = Fixture::new();
    let generated = fixture.root.path().join("generated");
    let arguments = [
        "--config".into(),
        fixture.profile(),
        fixture.rpx.clone(),
        generated.clone(),
    ];
    let output = run(&arguments);
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
    let expected = format!(
        "Title: fixture title\nRPX: {}\nTargets: wwhd-native\n\
         Blocks: 6\nInstructions: 6\nShards: 1\n",
        sha256(&build_rpx())
    );
    assert_eq!(text(&output.stdout), expected);
    assert!(generated.join("program.cmake").is_file());
}

#[test]
fn the_shader_commands_ask_for_their_options() {
    for command in [
        "shader-extract",
        "shader-inspect",
        "shader-translate",
        "shader-build",
    ] {
        let output = run(&[command]);
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).starts_with(&format!("usage: nwiiu-recompile {command} ")));
    }
}

#[test]
fn an_empty_content_folder_gives_an_empty_corpus_and_fails() {
    let root = TempDir::new();
    let corpus = root.path().join("corpus.raw");
    let arguments = [
        "shader-extract".into(),
        "--content".into(),
        root.path().as_os_str().to_owned(),
        "--out".into(),
        corpus.clone().into_os_string(),
    ];
    let output = run(&arguments);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stdout),
        "files=0 containers=0 shaders=0 VS=0 PS=0 skipped=0 errors=0\n"
    );
    assert_eq!(fs::read(&corpus).unwrap().len(), 12);
}

#[test]
fn without_a_profile_the_default_one_binds_its_hook() {
    let config = parse_game_config(DEFAULT_PROFILE, "").unwrap();
    assert_eq!(config.target_prefix(), "wwhd");
    assert_eq!(config.target.title_id, b"0005000010143600");
    assert_eq!(config.target.entry_point, 0x028E_A9E0);
    let hooks: Vec<_> = config.hle_hooks.into_iter().collect();
    assert_eq!(hooks, [(0x0275_F480, b"Yaz0Decode".to_vec())]);
}

fn configure(build: &Path, generated: Option<&Path>) -> (bool, String) {
    let cmake = std::env::var_os("NWIIU_CMAKE_COMMAND").unwrap();
    let source = std::env::var_os("NWIIU_SOURCE_DIR").unwrap();
    let mut command = Command::new(cmake);
    command.arg("-S").arg(source).arg("-B").arg(build);
    if cfg!(feature = "core-hooks") {
        command.arg("-DNWIIU_NL_CORE=ON");
    }
    if let Some(generated) = generated {
        let mut definition = OsString::from("-DNWIIU_GENERATED_PROGRAM=");
        definition.push(generated);
        command.arg(definition);
    }
    let output = command.output().unwrap();
    let log = [output.stdout, output.stderr].concat();
    (output.status.success(), text(&log))
}

#[test]
#[ignore = "configures the whole tree; ctest runs it with the paths it needs"]
fn the_tree_configures_with_a_generated_program() {
    let fixture = Fixture::new();
    let generated = fixture.root.path().join("generated");
    let arguments = [
        "--config".into(),
        fixture.profile(),
        fixture.rpx.clone(),
        generated.clone(),
    ];
    assert_eq!(run(&arguments).status.code(), Some(0));
    let build = |name: &str| fixture.root.path().join(name);

    let (configured, log) = configure(&build("build-unset"), None);
    assert!(configured, "{log}");
    let (configured, log) = configure(&build("build-relative"), Some(Path::new("relative")));
    assert!(!configured);
    assert!(log.contains("NWIIU_GENERATED_PROGRAM must be an absolute path"));
    let (configured, log) = configure(&build("build-missing"), Some(&build("missing")));
    assert!(!configured);
    assert!(log.contains("NWIIU_GENERATED_PROGRAM does not contain program.cmake"));
    let (configured, log) = configure(&build("build-generated"), Some(&generated));
    assert!(configured, "{log}");
}

/// Builds the program of the project in `build` and returns its path.
fn build_program(build: &Path) -> PathBuf {
    let cmake = std::env::var_os("NWIIU_CMAKE_COMMAND").unwrap();
    let output = Command::new(cmake)
        .arg("--build")
        .arg(build)
        .args(["--target", "wwhd-native", "--parallel", "4"])
        .output()
        .unwrap();
    let log = [output.stdout, output.stderr].concat();
    assert!(output.status.success(), "{}", text(&log));
    build.join(format!("wwhd-native{}", std::env::consts::EXE_SUFFIX))
}

#[test]
#[ignore = "builds a recompiled program; ctest runs it with the paths it needs"]
fn a_generated_program_runs_its_blocks_and_reports_the_stop() {
    let fixture = Fixture::new();
    let generated = fixture.root.path().join("generated");
    let arguments = [
        "--config".into(),
        fixture.profile(),
        fixture.rpx.clone(),
        generated.clone(),
    ];
    assert_eq!(run(&arguments).status.code(), Some(0));
    let build = fixture.root.path().join("build");
    let (configured, log) = configure(&build, Some(&generated));
    assert!(configured, "{log}");
    let program = build_program(&build);

    let ran = Command::new(&program)
        .arg(&fixture.rpx)
        .args(["--max-instructions", "100"])
        .output()
        .unwrap();
    let report = text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(3), "{report}{}", text(&ran.stderr));
    // The program ends in a call through a count register that holds zero.
    assert!(report.starts_with("STOP guest_fault: "), "{report}");
    assert!(
        report.contains("\nPC: 0x00000000\nLR: 0x02000014\n"),
        "{report}"
    );
    assert!(report.contains("\nAccess: execute\nInstruction: unavailable\n"));
    // The entry point and the function it calls.
    assert!(
        report.ends_with("Native dispatches: 2\nNative fallbacks: 0\n"),
        "{report}"
    );

    let refused = Command::new(&program).arg(&fixture.rpx).output().unwrap();
    assert_eq!(refused.status.code(), Some(2));
    assert_eq!(
        text(&refused.stderr),
        "INPUT ERROR: --max-instructions is required\n"
    );
}
