//! What a player holds, in the form the game reads it.

pub mod bindings;
pub mod buttons;
pub mod gamepad;
pub mod host;
pub mod motion;
pub mod names;
pub mod players;
pub mod recording;
pub mod remote;

pub use bindings::Bindings;
pub use gamepad::{Controls, GamepadSample, SAMPLE_SIZE};
pub use host::{HostInput, InputSettings, View, apply_deadzone, passes_threshold};
pub use motion::MotionReading;
pub use names::{Device, Input};
pub use players::{MOST_PLAYERS, Players, motor_intensity};
pub use recording::{ParseError, Playback, Recorder};
pub use remote::{Hold, REMOTE_SAMPLE_SIZE, RemoteSample, remote_from_gamepad};
