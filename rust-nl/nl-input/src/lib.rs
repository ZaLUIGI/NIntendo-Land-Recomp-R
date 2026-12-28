//! What a player holds, in the form the game reads it.

pub mod buttons;
pub mod gamepad;
pub mod host;
pub mod motion;
pub mod recording;
pub mod remote;

pub use gamepad::{Controls, GamepadSample, SAMPLE_SIZE};
pub use host::{HostInput, InputSettings};
pub use motion::MotionReading;
pub use recording::{ParseError, Playback, Recorder};
pub use remote::{REMOTE_SAMPLE_SIZE, RemoteSample, remote_from_gamepad};
