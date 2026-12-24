use std::io;

use nl_guest::Fault;

pub const OK: i32 = 0;
pub const NOT_FOUND: i32 = -6;
pub const STORAGE_FULL: i32 = -12;
pub const FATAL: i32 = -0x400;

/// What `FSGetLastError` reports after a failed call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Error {
    NotInit = -0x30001,
    EndOfDirectory = -0x30004,
    EndOfFile = -0x30005,
    AlreadyOpen = -0x30015,
    Exists = -0x30016,
    NotFound = -0x30017,
    Access = -0x30019,
    Permission = -0x3001A,
    Full = -0x3001C,
    InvalidParam = -0x30021,
    InvalidPath = -0x30022,
    InvalidBuffer = -0x30023,
    InvalidClient = -0x30025,
    InvalidFile = -0x30026,
    InvalidDirectory = -0x30027,
    NotFile = -0x30028,
    NotDirectory = -0x30029,
    TooBig = -0x3002A,
    OutOfRange = -0x3002B,
    OutOfResources = -0x3002C,
}

impl Error {
    /// The status a call returns. A title names the errors it handles in
    /// `mask`; any other error is fatal.
    pub fn status(self, mask: u32) -> i32 {
        let (flag, status) = match self {
            Self::EndOfFile => return OK,
            Self::EndOfDirectory => return -2,
            Self::AlreadyOpen => (0x2, -4),
            Self::Exists => (0x4, -5),
            Self::NotFound => (0x8, NOT_FOUND),
            Self::NotFile => (0x10, -7),
            Self::NotDirectory => (0x20, -8),
            Self::Access => (0x40, -9),
            Self::Permission => (0x80, -10),
            Self::TooBig => (0x100, -11),
            Self::Full => (0x200, STORAGE_FULL),
            _ => return FATAL,
        };
        if mask & flag != 0 { status } else { FATAL }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::NotADirectory => Self::NotDirectory,
            io::ErrorKind::AlreadyExists => Self::Exists,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::Permission,
            io::ErrorKind::StorageFull => Self::Full,
            io::ErrorKind::FileTooLarge => Self::TooBig,
            _ => Self::Access,
        }
    }
}

/// Why a call stopped early.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Fault(Fault),
    Error(Error),
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Error(error.into())
    }
}
