//! A joining player's end of the connection.

use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use nl_mii::StoreData;

use crate::link::{Link, LinkEvent};
use crate::protocol::{
    MAX_INPUT_BYTES, Message, PROTOCOL_VERSION, Player, Refusal, SeatSample, check_name,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
    Welcomed {
        seat: u8,
    },
    Refused(Refusal),
    Roster(Vec<Player>),
    Started {
        input_delay: u8,
    },
    Frame {
        frame: u32,
        samples: Vec<SeatSample>,
    },
    Disconnected,
}

pub struct Client {
    link: Link,
    disconnected: bool,
}

impl Client {
    /// Blocks while connecting, for a few seconds at most.
    pub fn connect(address: impl ToSocketAddrs, name: &str, mii: StoreData) -> io::Result<Self> {
        check_name(name)?;
        let stream = connect_to_any(address)?;
        let client = Self {
            link: Link::new(stream)?,
            disconnected: false,
        };
        client.link.send(&Message::Hello {
            version: PROTOCOL_VERSION,
            name: name.to_string(),
            mii,
        })?;
        Ok(client)
    }

    pub fn poll(&mut self) -> Vec<ClientEvent> {
        let mut events = Vec::new();
        while let Some(event) = self.link.poll() {
            if let Some(event) = self.translate(event) {
                events.push(event);
            }
        }
        events
    }

    pub fn take_seat(&self, seat: u8) -> io::Result<()> {
        self.link.send(&Message::TakeSeat { seat })
    }

    pub fn send_input(&self, frame: u32, sample: &[u8]) -> io::Result<()> {
        if sample.len() > MAX_INPUT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the sample is too long",
            ));
        }
        self.link.send(&Message::Input {
            frame,
            sample: sample.to_vec(),
        })
    }

    /// Tells the host this player is going.
    pub fn leave(&self) -> io::Result<()> {
        self.link.send(&Message::Leave)
    }

    fn translate(&mut self, event: LinkEvent) -> Option<ClientEvent> {
        let message = match event {
            LinkEvent::Message(Message::Leave) | LinkEvent::Closed(_) => {
                return self.disconnect();
            }
            LinkEvent::Message(message) => message,
        };
        match message {
            Message::Welcome { seat } => Some(ClientEvent::Welcomed { seat }),
            Message::Refused { reason } => Some(ClientEvent::Refused(reason)),
            Message::Roster { players } => Some(ClientEvent::Roster(players)),
            Message::Start { input_delay } => Some(ClientEvent::Started { input_delay }),
            Message::Frame { frame, samples } => Some(ClientEvent::Frame { frame, samples }),
            Message::Ping { nonce } => {
                if self.link.send(&Message::Pong { nonce }).is_err() {
                    return self.disconnect();
                }
                None
            }
            _ => None,
        }
    }

    fn disconnect(&mut self) -> Option<ClientEvent> {
        if self.disconnected {
            return None;
        }
        self.disconnected = true;
        Some(ClientEvent::Disconnected)
    }
}

fn connect_to_any(address: impl ToSocketAddrs) -> io::Result<TcpStream> {
    let mut last_error = io::Error::new(io::ErrorKind::InvalidInput, "no address to connect to");
    for candidate in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&candidate, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
