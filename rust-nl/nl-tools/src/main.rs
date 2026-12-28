//! `nwiiu-recompile`, whose usage lines are in the library.

use std::io::Write;
use std::process::ExitCode;

use nl_analyzer::{DEFAULT_PROFILE, parse_game_config, write_text};
use nl_tools::cli;

/// Gives a stream the host's line ends.
struct TextStream<W: Write>(W);

impl<W: Write> Write for TextStream<W> {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        write_text(&mut self.0, text);
        Ok(text.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let mut output = TextStream(std::io::stdout());
    let mut error = TextStream(std::io::stderr());
    let code = match parse_game_config(DEFAULT_PROFILE, "") {
        Ok(fallback) => cli::run(&arguments, &fallback, &mut output, &mut error),
        Err(problem) => {
            let line = [b"nwiiu-recompile: ".as_slice(), &problem.message(), b"\n"].concat();
            write_text(std::io::stderr(), &line);
            cli::EXIT_USAGE
        }
    };
    ExitCode::from(code)
}
