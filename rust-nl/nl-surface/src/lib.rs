//! Pictures in the console's memory: how large one is, where each pixel lies
//! in its tiles, and how to turn it into rows a PC graphics API can take.

mod copy;
mod ffi;
mod format;
mod layout;
mod scan;
mod surface;
#[cfg(test)]
mod test_pictures;
mod texture;
mod tiling;

pub use format::HostFormat;
pub use layout::{Level, NlLayoutError, NlSurfaceLayout, new_surface};
pub use surface::{NlSurface, NlSurfaceShape, SURFACE_BYTES};
pub use texture::{Texture, TextureLevel, decode};
