//! The game's memory and the executor that runs its code: recompiled blocks
//! where there are any, an interpreter for everything else.

mod blocks;
mod context;
mod executor;
mod executor_ffi;
mod fault;
mod flat;
mod interpreter;
mod memory;
mod memory_ffi;
mod pages;
#[cfg(test)]
mod tests;
