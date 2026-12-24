//! The network end of a session, the host's or a joining player's, behind
//! one `poll` and one `submit`.

use nl_mii::StoreData;
use nl_net::{Client, ClientEvent, GAMEPAD_SEAT, Host, HostEvent, SeatSample};
use std::io;
use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

/// Frames between reading a sample and playing it, which gives the network
/// that long to bring the other players' samples.
pub(crate) const INPUT_DELAY: u8 = 3;

const JOIN_ATTEMPTS: u32 = 60;
const JOIN_RETRY: Duration = Duration::from_secs(1);

pub(crate) enum Event {
    Started {
        input_delay: u32,
    },
    Frame {
        frame: u32,
        samples: Vec<SeatSample>,
    },
    Lost(String),
}

pub(crate) enum Network {
    Host {
        host: Box<Host>,
        players: usize,
        started: bool,
    },
    Joining(Receiver<Client>),
    Client {
        client: Client,
        seat: Option<u8>,
    },
}

impl Network {
    /// Starts play once `players` have joined.
    pub(crate) fn host(
        address: SocketAddr,
        name: &str,
        mii: StoreData,
        players: usize,
    ) -> io::Result<Self> {
        let host = Host::bind(address, name, mii)?;
        Ok(Self::Host {
            host: Box::new(host),
            players,
            started: false,
        })
    }

    /// Connects on another thread so the game keeps running while the host
    /// is not up yet.
    pub(crate) fn join(address: SocketAddr, name: String, mii: StoreData) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || connect_with_retries(address, &name, mii, &sender));
        Self::Joining(receiver)
    }

    pub(crate) fn role(&self) -> &'static str {
        match self {
            Self::Host { .. } => "host",
            Self::Joining(_) | Self::Client { .. } => "client",
        }
    }

    pub(crate) fn seat(&self) -> Option<u8> {
        match self {
            Self::Host { .. } => Some(GAMEPAD_SEAT),
            Self::Client { seat, .. } => *seat,
            Self::Joining(_) => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn host_address(&self) -> Option<SocketAddr> {
        match self {
            Self::Host { host, .. } => host.local_addr().ok(),
            _ => None,
        }
    }

    pub(crate) fn poll(&mut self) -> Vec<Event> {
        if let Self::Joining(receiver) = self {
            match receiver.try_recv() {
                Ok(client) => *self = Self::Client { client, seat: None },
                Err(TryRecvError::Empty) => return Vec::new(),
                Err(TryRecvError::Disconnected) => {
                    return vec![Event::Lost("could not join".to_string())];
                }
            }
        }
        match self {
            Self::Host {
                host,
                players,
                started,
            } => poll_host(host, *players, started),
            Self::Client { client, seat } => poll_client(client, seat),
            Self::Joining(_) => Vec::new(),
        }
    }

    /// The local player's sample for `frame`.
    pub(crate) fn submit(&mut self, frame: u32, sample: &[u8]) -> Result<(), String> {
        match self {
            Self::Host { host, .. } => host
                .submit_input(frame, sample)
                .then_some(())
                .ok_or_else(|| "the host refused a sample".to_string()),
            Self::Client { client, .. } => client
                .send_input(frame, sample)
                .map_err(|error| format!("cannot send input: {error}")),
            Self::Joining(_) => Err("input before the connection".to_string()),
        }
    }
}

fn poll_host(host: &mut Host, players: usize, started: &mut bool) -> Vec<Event> {
    let polled = host.poll();
    let mut events = Vec::new();
    if !*started && host.roster().len() >= players {
        host.start(INPUT_DELAY);
        *started = true;
        events.push(Event::Started {
            input_delay: u32::from(INPUT_DELAY),
        });
    }
    events.extend(polled.into_iter().filter_map(|event| match event {
        HostEvent::Frame { frame, samples } => Some(Event::Frame { frame, samples }),
        HostEvent::RosterChanged(_) => None,
    }));
    events
}

fn poll_client(client: &mut Client, seat: &mut Option<u8>) -> Vec<Event> {
    client
        .poll()
        .into_iter()
        .filter_map(|event| match event {
            ClientEvent::Welcomed { seat: assigned } => {
                *seat = Some(assigned);
                None
            }
            ClientEvent::Started { input_delay } => Some(Event::Started {
                input_delay: u32::from(input_delay),
            }),
            ClientEvent::Frame { frame, samples } => Some(Event::Frame { frame, samples }),
            ClientEvent::Refused(reason) => Some(Event::Lost(format!(
                "the host refused this player: {reason:?}"
            ))),
            ClientEvent::Disconnected => {
                Some(Event::Lost("the host closed the connection".to_string()))
            }
            ClientEvent::Roster(_) => None,
        })
        .collect()
}

fn connect_with_retries(
    address: SocketAddr,
    name: &str,
    mii: StoreData,
    sender: &mpsc::Sender<Client>,
) {
    let mut last_error = None;
    for attempt in 0..JOIN_ATTEMPTS {
        if attempt > 0 {
            thread::sleep(JOIN_RETRY);
        }
        match Client::connect(address, name, mii.clone()) {
            Ok(client) => {
                let _ = sender.send(client);
                return;
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
                last_error = Some(error);
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    if let Some(error) = last_error {
        eprintln!("nl-core: cannot join {address}: {error}");
    }
}
