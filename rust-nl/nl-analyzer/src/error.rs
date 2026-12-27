//! Why a file could not be read, understood or laid out.

use std::borrow::Cow;
use std::fmt;
use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    CannotOpenInput(PathBuf),
    CannotReadInput(PathBuf),
    /// A field or a payload reaches past the end of its data.
    Bounds,
    Validation,
    Decompression,
    Crc,
    UnsupportedRelocation(u32),
    OutOfMemory,
    CannotOpenConfig(PathBuf),
    CannotReadConfig(PathBuf),
    /// The message may quote bytes of the profile.
    Config {
        line: usize,
        message: Vec<u8>,
    },
    MissingProjectName,
    CannotOpenManifest,
    CannotWriteManifest,
    CannotRenameManifest(String),
    /// An import, export or relocation names a symbol that is not there.
    MissingSymbol,
    /// The program cannot be laid out in guest memory.
    Image(&'static str),
}

impl Error {
    /// The text of the error, byte for byte. It ends at the first zero byte.
    pub fn message(&self) -> Vec<u8> {
        let with_path = |text: &str, path: &PathBuf| format!("{text}: {}", path.display());
        let text: Cow<'static, str> = match self {
            Self::CannotOpenInput(path) => with_path("cannot open input", path).into(),
            Self::CannotReadInput(path) => with_path("cannot read input", path).into(),
            Self::Bounds => "RPX bounds error".into(),
            Self::Validation => "RPX validation error".into(),
            Self::Decompression => "RPX decompression error".into(),
            Self::Crc => "RPX CRC error".into(),
            Self::UnsupportedRelocation(kind) => {
                format!("unsupported PowerPC relocation: {kind}").into()
            }
            Self::OutOfMemory => "bad allocation".into(),
            Self::CannotOpenConfig(path) => with_path("cannot open config", path).into(),
            Self::CannotReadConfig(path) => with_path("cannot read config", path).into(),
            Self::Config { line, message } => {
                let mut text = format!("config error on line {line}: ").into_bytes();
                text.extend(message.iter().take_while(|&&byte| byte != 0));
                return text;
            }
            Self::MissingProjectName => "config error: project_name is required".into(),
            Self::CannotOpenManifest => "cannot open manifest temporary file".into(),
            Self::CannotWriteManifest => "cannot write manifest temporary file".into(),
            Self::CannotRenameManifest(reason) => format!("rename: {reason}").into(),
            Self::MissingSymbol => "invalid vector subscript".into(),
            Self::Image(text) => (*text).into(),
        };
        text.into_owned().into_bytes()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&String::from_utf8_lossy(&self.message()))
    }
}

impl std::error::Error for Error {}
