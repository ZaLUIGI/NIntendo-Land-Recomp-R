//! The console's shader programs. So far this reads fetch shaders and does the
//! vertex conversion they ask for; the PC draws from the words that gives.

mod fetch;
mod ffi;
mod vertices;

pub use fetch::{NlVertexInput, parse_fetch_shader};
pub use vertices::{convert, format_layout, is_integer};
