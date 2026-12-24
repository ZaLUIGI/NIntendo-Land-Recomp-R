//! The host's end: accepts players, keeps the lobby, and during play turns
//! every seat's input into one ordered stream of frames.

use std::io;
use std::net::{SocketAddr, TcpListener, ToSocketAddrs};

use nl_mii::StoreData;

use crate::frames::FrameCollector;
use crate::link::{Link, LinkEvent};
use crate::lobby::Lobby;
use crate::protocol::{
    GAMEPAD_SEAT, Message, PROTOCOL_VERSION, Player, Refusal, SeatSample, check_name,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    RosterChanged(Vec<Player>),
    Frame {
        frame: u32,
        samples: Vec<SeatSample>,
    },
}

struct Peer {
    link: Link,
    /// None until a valid hello.
    seat: Option<u8>,
    dead: bool,
}

impl Peer {
    fn send(&mut self, message: &Message) {
        if self.link.send(message).is_err() {
            self.dead = true;
        }
    }
}

pub struct Host {
    listener: TcpListener,
    lobby: Lobby,
    peers: Vec<Peer>,
    collector: Option<FrameCollector>,
    roster_changed: bool,
}

impl Host {
    /// The host player takes the GamePad seat.
    pub fn bind(address: impl ToSocketAddrs, name: &str, mii: StoreData) -> io::Result<Self> {
        check_name(name)?;
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let mut lobby = Lobby::new();
        lobby
            .join(name.to_string(), mii)
            .map_err(|_| io::Error::other("an empty lobby refused the host"))?;
        debug_assert_eq!(lobby.occupied(), [GAMEPAD_SEAT]);
        Ok(Self {
            listener,
            lobby,
            peers: Vec::new(),
            collector: None,
            roster_changed: false,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub fn roster(&self) -> Vec<Player> {
        self.lobby.roster()
    }

    /// Closes the lobby and tells everyone play begins at frame 0.
    pub fn start(&mut self, input_delay: u8) {
        if self.lobby.is_playing() {
            return;
        }
        self.lobby.start();
        self.collector = Some(FrameCollector::new(&self.lobby.occupied()));
        self.broadcast(&Message::Start { input_delay });
    }

    /// The host player's own sample. False if it was refused.
    pub fn submit_input(&mut self, frame: u32, sample: &[u8]) -> bool {
        match self.collector.as_mut() {
            Some(collector) => collector.push(GAMEPAD_SEAT, frame, sample.to_vec()),
            None => false,
        }
    }

    pub fn poll(&mut self) -> Vec<HostEvent> {
        self.accept_pending();
        for index in 0..self.peers.len() {
            while let Some(event) = self.peers[index].link.poll() {
                self.handle(index, event);
            }
        }
        let mut events = Vec::new();
        self.settle(&mut events);
        events
    }

    fn accept_pending(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            if let Ok(link) = Link::new(stream) {
                self.peers.push(Peer {
                    link,
                    seat: None,
                    dead: false,
                });
            }
        }
    }

    fn handle(&mut self, index: usize, event: LinkEvent) {
        if self.peers[index].dead {
            return;
        }
        match (event, self.peers[index].seat) {
            (LinkEvent::Closed(_), _) => self.peers[index].dead = true,
            (LinkEvent::Message(message), None) => self.handle_hello(index, message),
            (LinkEvent::Message(message), Some(seat)) => self.handle_message(index, seat, message),
        }
    }

    fn handle_hello(&mut self, index: usize, message: Message) {
        let Message::Hello { version, name, mii } = message else {
            return self.refuse(index, Refusal::WrongVersion);
        };
        if version != PROTOCOL_VERSION {
            return self.refuse(index, Refusal::WrongVersion);
        }
        match self.lobby.join(name, mii) {
            Ok(seat) => {
                let peer = &mut self.peers[index];
                peer.seat = Some(seat);
                peer.send(&Message::Welcome { seat });
                self.roster_changed = true;
            }
            Err(reason) => self.refuse(index, reason),
        }
    }

    fn handle_message(&mut self, index: usize, seat: u8, message: Message) {
        match message {
            Message::TakeSeat { seat: wanted } => {
                if self.lobby.take_seat(seat, wanted) {
                    self.peers[index].seat = Some(wanted);
                    self.roster_changed = true;
                }
            }
            Message::Input { frame, sample } => {
                if let Some(collector) = self.collector.as_mut() {
                    collector.push(seat, frame, sample);
                }
            }
            Message::Ping { nonce } => self.peers[index].send(&Message::Pong { nonce }),
            Message::Leave => self.peers[index].dead = true,
            _ => {}
        }
    }

    fn refuse(&mut self, index: usize, reason: Refusal) {
        let peer = &mut self.peers[index];
        peer.send(&Message::Refused { reason });
        peer.dead = true;
    }

    /// Drops closed links, then reports whatever changed, until no send fails.
    fn settle(&mut self, events: &mut Vec<HostEvent>) {
        loop {
            self.remove_dead_peers();
            if self.roster_changed {
                self.roster_changed = false;
                let players = self.lobby.roster();
                self.broadcast(&Message::Roster {
                    players: players.clone(),
                });
                events.push(HostEvent::RosterChanged(players));
            }
            while let Some((frame, samples)) = self.next_frame() {
                self.broadcast(&Message::Frame {
                    frame,
                    samples: samples.clone(),
                });
                events.push(HostEvent::Frame { frame, samples });
            }
            if !self.peers.iter().any(|peer| peer.dead) {
                return;
            }
        }
    }

    fn next_frame(&mut self) -> Option<(u32, Vec<SeatSample>)> {
        self.collector.as_mut()?.next_complete()
    }

    fn remove_dead_peers(&mut self) {
        let (dead, alive): (Vec<Peer>, Vec<Peer>) = std::mem::take(&mut self.peers)
            .into_iter()
            .partition(|peer| peer.dead);
        self.peers = alive;
        for seat in dead.iter().filter_map(|peer| peer.seat) {
            self.lobby.leave(seat);
            if let Some(collector) = self.collector.as_mut() {
                collector.remove_seat(seat);
            }
            self.roster_changed = true;
        }
    }

    fn broadcast(&mut self, message: &Message) {
        for peer in self
            .peers
            .iter_mut()
            .filter(|p| p.seat.is_some() && !p.dead)
        {
            peer.send(message);
        }
    }
}
