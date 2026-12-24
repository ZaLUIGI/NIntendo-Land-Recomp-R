//! Draws as the game asks for them. The runtime records what the game sets
//! through GX2; this crate reads the buffers, textures and blocks behind it
//! from the game's memory and hands the renderer one plain draw.

mod drawer;
mod ffi;
mod fixed;
mod guest;
mod primitives;
mod stages;
mod state;
mod streams;
#[cfg(test)]
mod test_game;
mod textures;

pub use drawer::Drawer;
