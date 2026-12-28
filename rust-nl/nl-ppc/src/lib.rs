//! The processor instructions that recompiled game code is made of. Each
//! function carries out one instruction and moves the program counter on.
//!
//! Everything here is inlined into the recompiled code.

mod branch;
mod cpu;
mod estimate;
mod float;
mod host;
mod integer;
mod load;
mod memory;
mod paired;
mod patches;
mod store;
#[cfg(test)]
mod tests;

pub use branch::*;
pub use cpu::Cpu;
pub use float::*;
pub use host::{Executor, Hook, Thunk};
pub use integer::*;
pub use load::*;
pub use memory::{Access, FlatMemory, Memory, Ram};
pub use paired::*;
pub use patches::{nl_ppc_set_patches, range_has_patch};
pub use store::*;
