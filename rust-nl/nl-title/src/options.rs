//! The command line of a title's program.

use std::ffi::OsString;
use std::path::PathBuf;

const USAGE: &str = "usage: nwiiu-run <input.rpx> --max-instructions <positive> \
                     [--config <profile.toml>] [--save-root <dir>] \
                     [--shared-font <ttf>] [--shader-pack <file>] [--trace] \
                     [--window]";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub input: PathBuf,
    /// The folder two above the input, which holds `code` and `content`.
    pub title_root: PathBuf,
    pub save_root: Option<PathBuf>,
    pub shared_font: Option<PathBuf>,
    /// Loaded by `nwiiu-run`; ignored by recompiled programs whose profile is built in.
    pub config: Option<PathBuf>,
    pub max_instructions: u64,
    pub trace: bool,
    pub window: bool,
    /// Translated shaders, which a window needs.
    pub shader_pack: Option<PathBuf>,
}

fn set_once(flag: &mut bool, name: &str) -> Result<(), String> {
    if std::mem::replace(flag, true) {
        return Err(format!("duplicate {name} option"));
    }
    Ok(())
}

fn path_once(path: &mut Option<PathBuf>, value: OsString, name: &str) -> Result<(), String> {
    if path.is_some() || value.is_empty() {
        return Err(format!(
            "{name} must be specified once with a nonempty path"
        ));
    }
    *path = Some(value.into());
    Ok(())
}

fn positive(value: &OsString) -> Option<u64> {
    let text = value.to_str()?;
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let number: u64 = text.parse().ok().filter(|_| digits)?;
    (number != 0).then_some(number)
}

/// `arguments` are those after the program's name.
pub fn parse_options(arguments: impl IntoIterator<Item = OsString>) -> Result<Options, String> {
    let mut arguments = arguments.into_iter();
    let input = arguments.next().filter(|input| !input.is_empty());
    let input = PathBuf::from(input.ok_or(USAGE)?);
    let mut options = Options::default();
    while let Some(flag) = arguments.next() {
        let flag = flag.to_str().unwrap_or_default().to_owned();
        match flag.as_str() {
            "--trace" => set_once(&mut options.trace, "--trace")?,
            "--window" => set_once(&mut options.window, "--window")?,
            "--max-instructions" | "--save-root" | "--shared-font" | "--config"
            | "--shader-pack" => {
                let value = arguments.next().ok_or("runner option requires a value")?;
                let path = match flag.as_str() {
                    "--save-root" => &mut options.save_root,
                    "--shared-font" => &mut options.shared_font,
                    "--config" => &mut options.config,
                    "--shader-pack" => &mut options.shader_pack,
                    _ => {
                        if options.max_instructions != 0 {
                            return Err("duplicate --max-instructions option".to_owned());
                        }
                        options.max_instructions = positive(&value)
                            .ok_or("--max-instructions must be a positive integer")?;
                        continue;
                    }
                };
                path_once(path, value, &flag)?;
            }
            _ => return Err("unknown runner option".to_owned()),
        }
    }
    if options.max_instructions == 0 {
        return Err("--max-instructions is required".to_owned());
    }
    let title_root = input.parent().and_then(|code| code.parent());
    options.title_root = title_root.map(PathBuf::from).unwrap_or_default();
    options.input = input;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &[&str]) -> Result<Options, String> {
        parse_options(line.iter().map(OsString::from))
    }

    fn refusal(line: &[&str]) -> String {
        parse(line).unwrap_err()
    }

    #[test]
    fn the_title_root_is_two_folders_up() {
        let options = parse(&["game/code/a.rpx", "--max-instructions", "5"]).unwrap();
        assert_eq!(options.title_root, PathBuf::from("game"));
        assert_eq!(options.max_instructions, 5);
    }

    #[test]
    fn a_bare_file_name_has_no_title_root() {
        let options = parse(&["a.rpx", "--max-instructions", "1"]).unwrap();
        assert_eq!(options.title_root, PathBuf::new());
    }

    #[test]
    fn the_budget_must_be_a_positive_number_given_once() {
        for value in ["0", "+1", "1x", "99999999999999999999"] {
            assert_eq!(
                refusal(&["a", "--max-instructions", value]),
                "--max-instructions must be a positive integer"
            );
        }
        assert_eq!(refusal(&["a"]), "--max-instructions is required");
        assert_eq!(
            refusal(&["a", "--max-instructions", "1", "--max-instructions", "1"]),
            "duplicate --max-instructions option"
        );
    }

    #[test]
    fn a_flag_is_refused_when_repeated_empty_or_unknown() {
        assert_eq!(refusal(&[]), USAGE);
        assert_eq!(
            refusal(&["a", "--trace", "--trace"]),
            "duplicate --trace option"
        );
        assert_eq!(
            refusal(&["a", "--save-root"]),
            "runner option requires a value"
        );
        assert_eq!(
            refusal(&["a", "--save-root", ""]),
            "--save-root must be specified once with a nonempty path"
        );
        assert_eq!(refusal(&["a", "--nothing"]), "unknown runner option");
    }
}
