//! The program of a recompiled title. It puts the title together from its RPX,
//! the console libraries, the scheduler and the display, and runs the native
//! blocks that are linked beside it.

mod address_map;
mod calls;
mod display;
mod executor;
mod fault;
mod handlers;
mod hooks;
mod options;
mod program;
mod report;
mod system_font;
mod title;

pub use fault::Failure;
pub use hooks::{NativeThunk, find_native_hook, native_hook_names};
pub use options::{Options, parse_options};
pub use program::{Profile, load, load_config, recompiled_hook, run, run_config};
pub use report::{Category, ExecutionStop, HleCall, format_stop, format_trace};
pub use title::{RegisterShard, Title, TitleConfig};

/// How many instructions a thread runs before the next has its turn.
pub const SCHEDULER_QUANTUM: u64 = 10_000;
