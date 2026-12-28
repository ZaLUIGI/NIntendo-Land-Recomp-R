//! What the command line programs share.

use std::io::Write;

/// The profile in force without `--config`.
pub const DEFAULT_PROFILE: &[u8] = include_bytes!("../../../configs/analyze-default.toml");

/// Writes as a text stream does, with the host's line ends. A closed pipe does
/// not change the result.
pub fn write_text(mut out: impl Write, text: &[u8]) {
    let lines: Vec<&[u8]> = text.split(|&byte| byte == b'\n').collect();
    let newline: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    let _ = out.write_all(&lines.join(newline));
    let _ = out.flush();
}
