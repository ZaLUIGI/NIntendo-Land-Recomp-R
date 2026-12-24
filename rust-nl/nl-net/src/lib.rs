//! Online play for the port: a lobby of up to five seats, then each seat's
//! controller input for every frame, carried over TCP. Nothing here knows
//! about the game; the caller polls once per frame and nothing blocks.

mod client;
mod frames;
mod host;
mod link;
mod lobby;
mod protocol;
mod roster;

pub use client::{Client, ClientEvent};
pub use frames::{FrameCollector, MAX_FRAMES_AHEAD};
pub use host::{Host, HostEvent};
pub use link::{CloseReason, Link, LinkEvent};
pub use lobby::Lobby;
pub use protocol::{
    DecodeError, EncodeError, GAMEPAD_SEAT, MAX_FRAME_BYTES, MAX_INPUT_BYTES, MAX_NAME_BYTES,
    Message, PROTOCOL_VERSION, Player, Refusal, SEAT_COUNT, SeatSample, decode, encode,
};
pub use roster::mii_database;
