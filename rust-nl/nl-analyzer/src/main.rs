//! `nl-analyze [--config <profile.toml>] [--any-title] <game.rpx> <manifest.json>`
//!
//! Exit code 0 for a complete analysis, 3 if something is unresolved and 2 for
//! bad arguments or input.

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use nl_analyzer::{
    Result, Target, analyze, load_game_config, load_rpx, parse_game_config, write_manifest_file,
};

const USAGE: &str =
    "usage: nwiiu-analyze [--config <profile.toml>] [--any-title] <game.rpx> <manifest.json>";
/// Without `--config` or `--any-title` only this build is accepted.
const DEFAULT_PROFILE: &[u8] = include_bytes!("../../../configs/analyze-default.toml");
const EXIT_FAILED: u8 = 2;
const EXIT_UNRESOLVED: u8 = 3;

struct Arguments {
    config: Option<OsString>,
    any_title: bool,
    input: OsString,
    output: OsString,
}

fn parse_arguments(mut arguments: impl Iterator<Item = OsString>) -> Option<Arguments> {
    let mut positional = Vec::new();
    let mut config = None;
    let mut any_title = false;
    while let Some(argument) = arguments.next() {
        let text = argument.to_str();
        if text == Some("--config") {
            config = Some(arguments.next()?);
        } else if let Some(path) = text.and_then(|t| t.strip_prefix("--config=")) {
            config = Some(path.into());
        } else if text == Some("--any-title") {
            any_title = true;
        } else if argument.as_encoded_bytes().starts_with(b"--") {
            return None;
        } else {
            positional.push(argument);
        }
    }
    let config = config.filter(|path| !path.is_empty());
    let [input, output] = <[OsString; 2]>::try_from(positional).ok()?;
    // A profile decides what is accepted, so the two do not go together.
    if any_title && config.is_some() {
        return None;
    }
    Some(Arguments {
        config,
        any_title,
        input,
        output,
    })
}

/// Writes as a text stream does, with the host's line ends. A closed pipe does
/// not change the result.
fn print(mut out: impl Write, text: &[u8]) {
    let lines: Vec<&[u8]> = text.split(|&byte| byte == b'\n').collect();
    let newline: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    let _ = out.write_all(&lines.join(newline));
}

fn chosen_target(arguments: &Arguments) -> Result<Target> {
    match &arguments.config {
        Some(path) => Ok(load_game_config(path)?.target),
        None if arguments.any_title => Ok(Target::default()),
        None => Ok(parse_game_config(DEFAULT_PROFILE, "")?.target),
    }
}

/// Analyzes the program and returns whether anything is unresolved.
fn run(arguments: &Arguments) -> Result<bool> {
    let image = load_rpx(&arguments.input, chosen_target(arguments)?)?;
    let analysis = analyze(&image);
    write_manifest_file(&arguments.output, &image, &analysis)?;
    let name: &[u8] = if image.target.name.is_empty() {
        b"unidentified"
    } else {
        &image.target.name
    };
    let mut report = [b"Title: ", name, b"\n"].concat();
    for line in [
        format!("RPX: {}", image.sha256),
        format!("Entry: 0x{:08X}", image.entry_point),
        format!("Sections: {}", image.sections.len()),
        format!("Imports: {}", image.imports.len()),
        format!("Relocations: {}", image.relocations.len()),
        format!("Functions: {}", analysis.functions.len()),
        format!("Unresolved: {}", analysis.unresolved.len()),
    ] {
        report.extend_from_slice(line.as_bytes());
        report.push(b'\n');
    }
    print(std::io::stdout(), &report);
    Ok(!analysis.unresolved.is_empty())
}

fn main() -> ExitCode {
    let Some(arguments) = parse_arguments(std::env::args_os().skip(1)) else {
        print(std::io::stderr(), format!("{USAGE}\n").as_bytes());
        return ExitCode::from(EXIT_FAILED);
    };
    match run(&arguments) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(EXIT_UNRESOLVED),
        Err(error) => {
            let line = [b"nwiiu-analyze: ".as_slice(), &error.message(), b"\n"].concat();
            print(std::io::stderr(), &line);
            ExitCode::from(EXIT_FAILED)
        }
    }
}
