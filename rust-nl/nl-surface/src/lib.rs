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

pub use copy::{NlSurfaceSlice, copy as copy_slice, view};
pub use format::HostFormat;
pub use layout::{Level, NlLayoutError, NlSurfaceLayout, new_surface};
pub use scan::{NlScanBuffer, NlScanError, gamepad as gamepad_scan_buffer, tv as tv_scan_buffer};
pub use surface::{
    NlSurface, NlSurfaceShape, SURFACE_BYTES, TILE_1D_THIN, TILE_2D_THIN, USE_COLOR_BUFFER,
    USE_DEPTH_BUFFER,
};
pub use texture::{Texture, TextureLevel, decode};
pub use tiling::NlTiling;
