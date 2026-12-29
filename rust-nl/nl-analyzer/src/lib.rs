//! The program analyzer of the static recompiler: reads an RPX, finds its
//! functions, writes the manifest and lays the program out in guest memory.
//!
//! Names and configuration strings are bytes, as the files hold them.

mod analysis;
mod config;
mod error;
mod execution_image;
mod hash;
mod manifest;
mod rpx;
mod text;

pub use analysis::{
    Analysis, BasicBlock, DiscoveryReason, DynamicTransfer, Function, TransferKind, Unresolved,
    UnresolvedCategory, analyze,
};
pub use config::{
    Controllers, GameConfig, PortSettings, Target, WordRule, load_game_config, parse_game_config,
};
pub use error::{Error, Result};
pub use execution_image::{ExecutionImage, ImportTarget, make_execution_image};
pub use hash::{sha256, sha256_file};
pub use manifest::{write_manifest, write_manifest_file};
pub use rpx::{
    FileInfo, ImportModule, Relocation, RelocationKind, RpxImage, SHF_ALLOC, SHF_EXEC,
    SHF_RPL_ZLIB, SHF_WRITE, SHT_NOBITS, SHT_PROGBITS, SHT_RELA, SHT_RPL_CRCS, SHT_RPL_EXPORTS,
    SHT_RPL_FILE_INFO, SHT_RPL_IMPORTS, SHT_STRTAB, SHT_SYMTAB, Section, Symbol, load_rpx,
    parse_rpx,
};
pub use text::{DEFAULT_PROFILE, write_text};
