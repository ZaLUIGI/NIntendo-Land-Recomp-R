//! Draws as the game asks for them. The runtime records what the game sets
//! through GX2; this crate reads the shaders, buffers, textures and blocks
//! behind it from the game's memory and hands the renderer plain work.

mod bridge;
mod capture;
mod display;
mod drawer;
mod drawn;
pub mod events;
mod fixed;
mod guest;
mod guest_shader;
mod helper_shaders;
mod host;
mod pace;
mod primitives;
mod shaders;
mod sound;
mod stage_copy;
mod stages;
mod state;
mod streams;
mod tally;
#[cfg(test)]
mod test_game;
mod textures;
mod worker;

pub use bridge::{Bridge, DisplayOptions};
pub use display::Display;
pub use helper_shaders::{HELPER_SHADERS, HelperShaders};
pub use host::SoundSource;
pub use nl_render::menu_assets::MenuAssetPaths;
pub use worker::SharedMemory;
