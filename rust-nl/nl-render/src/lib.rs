//! A renderer for recompiled games on SDL's GPU API. The C++ side reads the
//! guest's GX2 state and hands it over through `ffi` as plain structs.

pub mod api;
mod arena;
mod audio;
mod convert;
mod draw;
pub mod ffi;
mod gpu;
mod input;
mod layered;
mod layout;
mod pipelines;
mod rects;
mod renderer;
mod screen;
mod sdl;
mod signed_blocks;
mod state;
mod surfaces;
mod targets;
mod textures;
mod title;

pub use renderer::{Renderer, TextureId};
