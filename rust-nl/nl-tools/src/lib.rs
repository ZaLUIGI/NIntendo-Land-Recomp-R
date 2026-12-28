//! The tools of the static recompiler: finds the shaders in a game's files,
//! translates them into a pack and writes the project of the recompiled game.

pub mod bytes;
pub mod cli;
pub mod containers;
pub mod corpus;
pub mod generator;
pub mod pack_build;
pub mod shader;
pub mod translate;
pub mod walk;
