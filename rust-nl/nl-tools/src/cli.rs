//! The command line of `nwiiu-recompile`.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::path::Path;

use nl_analyzer::{GameConfig, analyze, load_game_config, load_rpx};

use crate::corpus::{load_corpus, store_corpus};
use crate::generator::{Message, generate_native_project};
use crate::pack_build::build_shader_pack;
use crate::shader::{RawShader, Stage};
use crate::translate::translate_corpus;
use crate::walk::walk_content;

pub const EXIT_OK: u8 = 0;
pub const EXIT_FAILED: u8 = 1;
pub const EXIT_USAGE: u8 = 2;

const EXTRACT_USAGE: &str =
    "usage: nwiiu-recompile shader-extract --content <dir> --out <file.raw>\n";
const INSPECT_USAGE: &str = "usage: nwiiu-recompile shader-inspect --in <file.raw> [--id <hex>]\n";
const TRANSLATE_USAGE: &str =
    "usage: nwiiu-recompile shader-translate --corpus <file.raw> --report <file.txt>\n";
const BUILD_USAGE: &str =
    "usage: nwiiu-recompile shader-build --corpus <file.raw> --out <file.pack>\n";
const USAGE: &str = "usage: nwiiu-recompile [--config <profile.toml>] <game.rpx> <output-directory>
       nwiiu-recompile shader-extract --content <dir> --out <file.raw>
       nwiiu-recompile shader-inspect --in <file.raw> [--id <hex>]
       nwiiu-recompile shader-translate --corpus <file.raw> --report <file.txt>
       nwiiu-recompile shader-build --corpus <file.raw> --out <file.pack>
";

/// Where a command writes. A closed pipe does not change its result.
struct Streams<'a> {
    output: &'a mut dyn Write,
    error: &'a mut dyn Write,
}

impl Streams<'_> {
    fn print(&mut self, text: &[u8]) {
        let _ = self.output.write_all(text);
    }

    fn complain(&mut self, parts: &[&[u8]], code: u8) -> u8 {
        let _ = self.error.write_all(&parts.concat());
        code
    }

    fn cannot(&mut self, verb: &str, path: &OsStr) -> u8 {
        let start = format!("error: cannot {verb} ");
        let parts = [start.as_bytes(), path.as_encoded_bytes(), b"\n"];
        self.complain(&parts, EXIT_FAILED)
    }
}

/// The values of two options after a command; the first of each name counts.
/// A missing option is empty.
fn options<'a>(arguments: &'a [OsString], names: [&str; 2]) -> [&'a OsStr; 2] {
    names.map(|name| {
        let mut pairs = arguments.windows(2).skip(1);
        let found = pairs.find(|pair| pair[0] == name);
        found.map_or(OsStr::new(""), |pair| pair[1].as_os_str())
    })
}

fn extract(arguments: &[OsString], streams: &mut Streams) -> u8 {
    let [content, out] = options(arguments, ["--content", "--out"]);
    if content.is_empty() || out.is_empty() {
        return streams.complain(&[EXTRACT_USAGE.as_bytes()], EXIT_USAGE);
    }
    let (stats, shaders) = walk_content(Path::new(content));
    let count = |stage| shaders.iter().filter(|s| s.stage == stage).count();
    let line = format!(
        "files={} containers={} shaders={} VS={} PS={} skipped={} errors={}\n",
        stats.files,
        stats.containers,
        shaders.len(),
        count(Stage::Vertex),
        count(Stage::Pixel),
        stats.skipped,
        stats.errors
    );
    streams.print(line.as_bytes());
    if store_corpus(Path::new(out), &shaders).is_err() {
        return streams.cannot("write", out);
    }
    if shaders.is_empty() {
        EXIT_FAILED
    } else {
        EXIT_OK
    }
}

fn inspection_line(shader: &RawShader, hex: &str) -> Vec<u8> {
    let mut line = format!(
        "{hex}  {}  {}B  vars={}",
        shader.stage.short_name(),
        shader.program.len(),
        shader.reflection.vars.len()
    )
    .into_bytes();
    let samplers = &shader.reflection.samplers;
    if !samplers.is_empty() {
        let names: Vec<&[u8]> = samplers.iter().map(|s| s.name.as_slice()).collect();
        line.extend([b"  samplers=[".as_slice(), &names.join(&b','), b"]"].concat());
    }
    line.extend([b"  ".as_slice(), &shader.origin, b"\n"].concat());
    line
}

fn inspect(arguments: &[OsString], streams: &mut Streams) -> u8 {
    let [input, wanted] = options(arguments, ["--in", "--id"]);
    if input.is_empty() {
        return streams.complain(&[INSPECT_USAGE.as_bytes()], EXIT_USAGE);
    }
    let Some(shaders) = load_corpus(Path::new(input)) else {
        return streams.cannot("read", input);
    };
    for shader in &shaders {
        let hex = shader.id_hex();
        if wanted.is_empty() || hex.as_bytes() == wanted.as_encoded_bytes() {
            streams.print(&inspection_line(shader, &hex));
        }
    }
    EXIT_OK
}

fn translate(arguments: &[OsString], streams: &mut Streams) -> u8 {
    let [input, report] = options(arguments, ["--corpus", "--report"]);
    if input.is_empty() || report.is_empty() {
        return streams.complain(&[TRANSLATE_USAGE.as_bytes()], EXIT_USAGE);
    }
    let Some(shaders) = load_corpus(Path::new(input)) else {
        return streams.cannot("read", input);
    };
    let coverage = translate_corpus(&shaders, 0);
    streams.print(coverage.summary().as_bytes());
    if fs::write(report, coverage.report()).is_err() {
        return streams.cannot("write", report);
    }
    EXIT_OK
}

fn build(arguments: &[OsString], streams: &mut Streams) -> u8 {
    let [input, out] = options(arguments, ["--corpus", "--out"]);
    if input.is_empty() || out.is_empty() {
        return streams.complain(&[BUILD_USAGE.as_bytes()], EXIT_USAGE);
    }
    let Some(shaders) = load_corpus(Path::new(input)) else {
        return streams.cannot("read", input);
    };
    let pack = match build_shader_pack(&shaders, 0) {
        Ok(pack) => pack,
        Err(why) => {
            let parts = [b"error: ".as_slice(), why.as_bytes(), b"\n"];
            return streams.complain(&parts, EXIT_FAILED);
        }
    };
    if fs::write(out, &pack.bytes).is_err() {
        return streams.cannot("write", out);
    }
    streams.print(pack.summary().as_bytes());
    EXIT_OK
}

/// The text to print for a generated project.
fn recompile(
    config_path: Option<&OsStr>,
    input: &OsStr,
    directory: &OsStr,
    fallback: &GameConfig,
) -> Result<Vec<u8>, Message> {
    let loaded = config_path
        .map(load_game_config)
        .transpose()
        .map_err(|error| error.message())?;
    let config = loaded.as_ref().unwrap_or(fallback);
    let image = load_rpx(input, config.target.clone()).map_err(|error| error.message())?;
    let analysis = analyze(&image);
    let summary = generate_native_project(&image, &analysis, directory, config)?;

    let name: &[u8] = if image.target.name.is_empty() {
        b"unidentified"
    } else {
        &image.target.name
    };
    let prefix = config.target_prefix();
    let rest = format!(
        "\nRPX: {}\nTargets: {prefix}-native, {prefix}-module\n\
         Blocks: {}\nInstructions: {}\nShards: {}\n",
        image.sha256, summary.block_count, summary.instruction_count, summary.shard_count
    );
    Ok([b"Title: ", name, rest.as_bytes()].concat())
}

fn generate(arguments: &[OsString], fallback: &GameConfig, streams: &mut Streams) -> u8 {
    let mut positional = Vec::new();
    let mut config_path = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        if argument != "--config" {
            positional.push(argument.as_os_str());
            continue;
        }
        let Some(path) = rest.next() else {
            positional.clear();
            break;
        };
        config_path = Some(path.as_os_str());
    }
    let &[input, directory] = positional.as_slice() else {
        return streams.complain(&[USAGE.as_bytes()], EXIT_USAGE);
    };
    let config_path = config_path.filter(|path| !path.is_empty());
    match recompile(config_path, input, directory, fallback) {
        Ok(text) => {
            streams.print(&text);
            EXIT_OK
        }
        Err(message) => {
            let parts = [b"nwiiu-recompile: ".as_slice(), &message, b"\n"];
            streams.complain(&parts, EXIT_USAGE)
        }
    }
}

/// Runs the command that the arguments name and returns the exit code.
/// `fallback` is the profile in force without `--config`.
pub fn run(
    arguments: &[OsString],
    fallback: &GameConfig,
    output: &mut dyn Write,
    error: &mut dyn Write,
) -> u8 {
    let mut streams = Streams { output, error };
    match arguments.first().and_then(|first| first.to_str()) {
        Some("shader-extract") => extract(arguments, &mut streams),
        Some("shader-inspect") => inspect(arguments, &mut streams),
        Some("shader-translate") => translate(arguments, &mut streams),
        Some("shader-build") => build(arguments, &mut streams),
        _ => generate(arguments, fallback, &mut streams),
    }
}
