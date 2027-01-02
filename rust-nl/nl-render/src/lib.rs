//! A renderer for recompiled games on SDL's GPU API. It takes plain structs,
//! from `nl-draw` or through `ffi`.

pub mod api;
mod arena;
mod audio;
mod between;
mod blend;
mod convert;
mod draw;
mod early;
mod fast_hash;
pub mod ffi;
mod gpu;
mod input;
mod layered;
mod layout;
mod made_ahead;
mod menu;
pub mod menu_assets;
mod menu_draw;
mod pace;
mod pairing;
mod pipelines;
mod recipes;
mod recording;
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
mod vertices;

pub use between::REFRESH;
pub use early::{EarlyQueue, Slot, SurfaceKey};
pub use fast_hash::FastMap;
pub use renderer::{Renderer, TextureId};
pub use textures::hash_bytes;
