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
mod written;

pub use bindings::{
    BindingState, SAMPLER_SNAPSHOT_BYTES, StageBindings, TARGET_SNAPSHOT_BYTES,
    TEXTURE_SNAPSHOT_BYTES,
};
pub use commands::is_gx2_gpu_command;
pub use display_list::Replayed;
pub use ffi::NlGx2;
pub use gpu_state::{NlGx2AttribBuffer, NlGx2Draw, NlGx2Scalar, NlGx2State, NlGx2UniformBlock};
pub use runtime::{Event, Gx2, Listener, Shared, Subscriber, call_display_list};
pub use written::{StageWritten, Written};

/// The calls of the graphics library, on the state `shared` holds.
pub fn library(shared: &Shared) -> Box<dyn nl_guest::Library> {
    Box::new(calls::Gx2Calls(shared.clone()))
}
