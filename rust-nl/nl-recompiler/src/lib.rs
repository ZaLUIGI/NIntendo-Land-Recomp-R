//! Writes recompiled game code as Rust. The project generator hands over the
//! blocks that the analyzer found, one shard at a time.

mod instruction;
mod shard;
#[cfg(test)]
mod tests;
mod translate;

pub use instruction::Instruction;
pub use shard::{Block, shard};
