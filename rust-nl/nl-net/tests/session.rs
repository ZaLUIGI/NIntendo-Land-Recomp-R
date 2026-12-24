use std::net::TcpStream;
use std::thread::sleep;
use std::time::{Duration, Instant};

use nl_mii::{StoreData, random_mii};
use nl_net::{
    Client, ClientEvent, Host, HostEvent, Link, LinkEvent, Message, PROTOCOL_VERSION, Player,
    Refusal, SeatSample,
};

const DEADLINE: Duration = Duration::from_secs(5);

fn mii(seed: u64) -> StoreData {
    random_mii(seed, "Mii").unwrap()
}

struct Session {
    host: Host,
    host_log: Vec<HostEvent>,
    clients: Vec<Client>,
    client_logs: Vec<Vec<ClientEvent>>,
}

impl Session {
    fn new() -> Self {
        let host = Host::bind("127.0.0.1:0", "Host", mii(100)).unwrap();
        Self {
            host,
            host_log: Vec::new(),
            clients: Vec::new(),
            client_logs: Vec::new(),
        }
    }

    fn join(&mut self, name: &str, seed: u64) -> usize {
        let address = self.host.local_addr().unwrap();
        self.clients
            .push(Client::connect(address, name, mii(seed)).unwrap());
        self.client_logs.push(Vec::new());
        self.clients.len() - 1
    }

    fn pump(&mut self) {
        self.host_log.extend(self.host.poll());
        for (client, log) in self.clients.iter_mut().zip(&mut self.client_logs) {
            log.extend(client.poll());
        }
    }

    fn wait_until(&mut self, what: &str, mut done: impl FnMut(&Session) -> bool) {
        let start = Instant::now();
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(start.elapsed() < DEADLINE, "timed out waiting for {what}");
            sleep(Duration::from_millis(2));
        }
    }

    fn seat_of(&self, client: usize) -> Option<u8> {
        self.client_logs[client]
            .iter()
            .find_map(|event| match event {
                ClientEvent::Welcomed { seat } => Some(*seat),
                _ => None,
            })
    }

    fn client_roster(&self, client: usize) -> Option<&Vec<Player>> {
        self.client_logs[client]
            .iter()
            .rev()
            .find_map(|event| match event {
                ClientEvent::Roster(players) => Some(players),
                _ => None,
            })
    }

    fn host_roster(&self) -> Option<&Vec<Player>> {
        self.host_log.iter().rev().find_map(|event| match event {
            HostEvent::RosterChanged(players) => Some(players),
            _ => None,
        })
    }

    fn started(&self, client: usize) -> bool {
        self.client_logs[client]
            .iter()
            .any(|event| matches!(event, ClientEvent::Started { .. }))
    }

    fn client_frames(&self, client: usize) -> Vec<(u32, &Vec<SeatSample>)> {
        self.client_logs[client]
            .iter()
            .filter_map(|event| match event {
                ClientEvent::Frame { frame, samples } => Some((*frame, samples)),
                _ => None,
            })
            .collect()
    }

    fn host_frames(&self) -> Vec<(u32, &Vec<SeatSample>)> {
        self.host_log
            .iter()
            .filter_map(|event| match event {
                HostEvent::Frame { frame, samples } => Some((*frame, samples)),
                _ => None,
            })
            .collect()
    }
}

fn sample_for(seat: u8, frame: u32) -> Vec<u8> {
    let mut sample = vec![seat; 40];
    sample[1..5].copy_from_slice(&frame.to_be_bytes());
    sample
}

fn roster_shows(players: Option<&Vec<Player>>, expected: &[(u8, &str, u64)]) -> bool {
    let Some(players) = players else { return false };
    players.len() == expected.len()
        && players
            .iter()
            .zip(expected)
            .all(|(player, &(seat, name, seed))| {
                player.seat == seat && player.name == name && player.mii == mii(seed)
            })
}

fn lobby_of_three() -> Session {
    let mut session = Session::new();
    let first = session.join("Ann", 1);
    let second = session.join("Bob", 2);
    session.wait_until("both clients seated", |s| {
        s.seat_of(first).is_some() && s.seat_of(second).is_some()
    });
    session
}

#[test]
fn clients_are_seated_and_everyone_sees_the_roster() {
    let mut session = Session::new();
    let first = session.join("Ann", 1);
    let second = session.join("Bob", 2);
    let expected = [(0, "Host", 100), (1, "Ann", 1), (2, "Bob", 2)];
    session.wait_until("the full roster everywhere", |s| {
        roster_shows(s.host_roster(), &expected)
            && roster_shows(s.client_roster(first), &expected)
            && roster_shows(s.client_roster(second), &expected)
    });
    assert_eq!(session.seat_of(first), Some(1));
    assert_eq!(session.seat_of(second), Some(2));
}

#[test]
fn a_wrong_version_is_refused() {
    let mut session = Session::new();
    let stream = TcpStream::connect(session.host.local_addr().unwrap()).unwrap();
    let mut link = Link::new(stream).unwrap();
    link.send(&Message::Hello {
        version: PROTOCOL_VERSION + 1,
        name: "Old".to_string(),
        mii: mii(5),
    })
    .unwrap();
    let mut reply = None;
    session.wait_until("a refusal", |_| {
        reply = reply.take().or_else(|| link.poll());
        reply.is_some()
    });
    assert_eq!(
        reply,
        Some(LinkEvent::Message(Message::Refused {
            reason: Refusal::WrongVersion
        }))
    );
    session.wait_until("the link to close", |_| {
        matches!(link.poll(), Some(LinkEvent::Closed(_)))
    });
    assert_eq!(session.host.roster().len(), 1);
}

#[test]
fn a_sixth_player_is_refused() {
    let mut session = Session::new();
    let seated: Vec<usize> = (1..=4).map(|n| session.join("Mate", n)).collect();
    session.wait_until("four clients seated", |s| {
        seated.iter().all(|&client| s.seat_of(client).is_some())
    });
    let sixth = session.join("Late", 9);
    session.wait_until("a refusal", |s| {
        s.client_logs[sixth].contains(&ClientEvent::Refused(Refusal::Full))
    });
    session.wait_until("the sixth client to be dropped", |s| {
        s.client_logs[sixth].contains(&ClientEvent::Disconnected)
    });
    assert_eq!(session.seat_of(sixth), None);
    assert_eq!(session.host.roster().len(), 5);
}

#[test]
fn joining_after_the_start_is_refused() {
    let mut session = lobby_of_three();
    session.host.start(2);
    let late = session.join("Late", 9);
    session.wait_until("a refusal", |s| {
        s.client_logs[late].contains(&ClientEvent::Refused(Refusal::AlreadyPlaying))
    });
}

#[test]
fn a_client_takes_another_seat() {
    let mut session = lobby_of_three();
    session.clients[0].take_seat(4).unwrap();
    let expected = [(0, "Host", 100), (2, "Bob", 2), (4, "Ann", 1)];
    session.wait_until("the moved roster everywhere", |s| {
        roster_shows(s.host_roster(), &expected)
            && roster_shows(s.client_roster(0), &expected)
            && roster_shows(s.client_roster(1), &expected)
    });
}

#[test]
fn every_end_receives_every_frame_in_order() {
    let mut session = lobby_of_three();
    session.host.start(2);
    session.wait_until("both clients started", |s| s.started(0) && s.started(1));
    for frame in 0..60 {
        assert!(session.host.submit_input(frame, &sample_for(0, frame)));
        session.clients[0]
            .send_input(frame, &sample_for(1, frame))
            .unwrap();
        session.clients[1]
            .send_input(frame, &sample_for(2, frame))
            .unwrap();
    }
    session.wait_until("sixty frames everywhere", |s| {
        s.host_frames().len() == 60
            && s.client_frames(0).len() == 60
            && s.client_frames(1).len() == 60
    });
    let ends = [
        session.host_frames(),
        session.client_frames(0),
        session.client_frames(1),
    ];
    for frames in ends {
        for (expected, (frame, samples)) in (0..60).zip(frames) {
            assert_eq!(frame, expected);
            let seats: Vec<u8> = samples.iter().map(|s| s.seat).collect();
            assert_eq!(seats, [0, 1, 2]);
            for entry in samples {
                assert_eq!(entry.sample, sample_for(entry.seat, frame));
            }
        }
    }
}

#[test]
fn play_goes_on_when_a_client_drops() {
    let mut session = lobby_of_three();
    session.host.start(2);
    session.wait_until("both clients started", |s| s.started(0) && s.started(1));
    let dropped = session.clients.pop().unwrap();
    drop(dropped);
    let expected = [(0, "Host", 100), (1, "Ann", 1)];
    session.wait_until("the roster to lose the dropped client", |s| {
        roster_shows(s.host_roster(), &expected) && roster_shows(s.client_roster(0), &expected)
    });
    for frame in 0..10 {
        session.host.submit_input(frame, &sample_for(0, frame));
        session.clients[0]
            .send_input(frame, &sample_for(1, frame))
            .unwrap();
    }
    session.wait_until("ten frames on both remaining ends", |s| {
        s.host_frames().len() == 10 && s.client_frames(0).len() == 10
    });
    for (expected, (frame, samples)) in (0..10).zip(session.client_frames(0)) {
        assert_eq!(frame, expected);
        assert_eq!(samples.len(), 2);
    }
}

#[test]
fn a_client_that_leaves_frees_its_seat() {
    let mut session = lobby_of_three();
    session.clients[1].leave().unwrap();
    session.wait_until("the seat to be freed", |s| {
        roster_shows(s.host_roster(), &[(0, "Host", 100), (1, "Ann", 1)])
    });
}
