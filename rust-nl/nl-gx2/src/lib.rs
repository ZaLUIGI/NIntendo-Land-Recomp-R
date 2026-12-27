//! The console's graphics library: it keeps what the title sets up, writes the
//! structures the title reads back, and records and replays display lists.

mod bindings;
mod buffers;
mod calls;
mod commands;
mod display_list;
mod fetch_shader;
mod ffi;
mod gpu_state;
mod init;
mod memory;
mod runtime;
mod sampler;
mod state;
mod surface_copy;
mod texture;
mod trace;

pub use bindings::StageBindings;
pub use ffi::NlGx2;
pub use gpu_state::{NlGx2Scalar, NlGx2State};
pub use runtime::{Event, Gx2, Listener, Shared, Subscriber};
