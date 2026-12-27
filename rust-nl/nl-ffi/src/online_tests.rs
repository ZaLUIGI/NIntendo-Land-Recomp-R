//! Two sessions in one process, each driven the way the game drives its own.

use crate::session::Session;
use crate::test_guest::{READER_ADDRESS, REMOTE_BASE, gamepad_guest, remote_guest};
use nl_input::buttons::gamepad as pad;
use nl_input::{GamepadSample, REMOTE_SAMPLE_SIZE, RemoteSample, SAMPLE_SIZE, remote_from_gamepad};
use nl_mii::random_mii;
use nl_online::{INPUT_DELAY, Mode, Online, OnlineConfig};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const FRAMES: u32 = 120;
const DEADLINE: Duration = Duration::from_secs(20);
const SHORT_WAIT: Duration = Duration::from_millis(200);
const DELAY: u32 = INPUT_DELAY as u32;
const UNTOUCHED: u8 = 0x55;
const GAMEPAD_SAMPLES: usize = (READER_ADDRESS + 0x14) as usize;
const GAMEPAD_ERROR: usize = (READER_ADDRESS + 0xAD8) as usize;
const REMOTE_SLOT: usize = 0xF08;
const REMOTE_ERROR: usize = 0xF04;
const REMOTE_CHANNELS: u32 = 4;

const HOST_BUTTONS: [u32; 7] = [0, pad::A, pad::A | pad::B, pad::X, 0, pad::PLUS, pad::LEFT];
const CLIENT_BUTTONS: [u32; 9] = [
    pad::UP,
    pad::UP | pad::A,
    pad::A,
    0,
    pad::STICK_RIGHT,
    pad::X | pad::PLUS,
    pad::MINUS | pad::HOME,
    0,
    pad::B,
];

fn scripted(buttons: &[u32], who: u8, frame: u32) -> GamepadSample {
    let mut sample = GamepadSample::default();
    sample.0[..4].copy_from_slice(&buttons[frame as usize % buttons.len()].to_be_bytes());
    sample.0[10] = who;
    sample.0[11] = frame as u8;
    sample
}

fn host_local(frame: u32) -> GamepadSample {
    scripted(&HOST_BUTTONS, 1, frame)
}

fn client_local(frame: u32) -> GamepadSample {
    scripted(&CLIENT_BUTTONS, 2, frame)
}

/// The local frame whose sample is played in `frame`: the first frames repeat
/// the first sample.
fn source_frame(frame: u32) -> u32 {
    frame.saturating_sub(DELAY)
}

fn expected_remotes() -> Vec<RemoteSample> {
    let mut held = 0;
    (0..FRAMES)
        .map(|frame| {
            let remote = remote_from_gamepad(&client_local(source_frame(frame)), held);
            held = remote.held();
            remote
        })
        .collect()
}

fn config(mode: Mode, name: &str, frame_wait: Duration) -> OnlineConfig {
    OnlineConfig {
        mode,
        name: name.to_string(),
        mii: random_mii(7, "Mii").unwrap(),
        frame_wait,
        trace: false,
    }
}

fn host_session(players: usize, frame_wait: Duration) -> Session {
    let mode = Mode::Host {
        address: "127.0.0.1:0".parse().unwrap(),
        players,
    };
    Session::with_online(Online::new(config(mode, "Host", frame_wait)).unwrap())
}

fn client_session(host: &Session, frame_wait: Duration) -> Session {
    let mode = Mode::Join {
        address: host.host_address().unwrap(),
    };
    Session::with_online(Online::new(config(mode, "Guest", frame_wait)).unwrap())
}

/// What the game was left holding after each play frame.
struct Played {
    gamepad: Vec<Vec<u8>>,
    gamepad_errors: Vec<u32>,
    remotes: Vec<[Vec<u8>; REMOTE_CHANNELS as usize]>,
    remote_errors: Vec<u32>,
    online_at_end: bool,
    elapsed: Duration,
}

fn word(memory: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(memory[at..at + 4].try_into().unwrap())
}

/// Reads the GamePad until play starts, checking the game's memory stays as
/// it was, then plays `frames` frames.
fn play(
    session: &mut Session,
    local: fn(u32) -> GamepadSample,
    frames: u32,
) -> Result<Played, String> {
    let started = Instant::now();
    let mut memory = vec![UNTOUCHED; 0x8000];
    let before_play = [0xEE; SAMPLE_SIZE];
    while session.play_frame().is_none() {
        if started.elapsed() > DEADLINE {
            return Err("play never started".to_string());
        }
        memory[GAMEPAD_SAMPLES..GAMEPAD_SAMPLES + SAMPLE_SIZE].copy_from_slice(&before_play);
        let mut guest = gamepad_guest(&mut memory, 1);
        session.gamepad_read(&mut guest);
        let samples_read = guest.gpr[3];
        if memory[GAMEPAD_SAMPLES..GAMEPAD_SAMPLES + SAMPLE_SIZE] != before_play
            || samples_read != 1
        {
            return Err("the guest was touched before play".to_string());
        }
        thread::yield_now();
    }

    let mut played = Played {
        gamepad: Vec::new(),
        gamepad_errors: Vec::new(),
        remotes: Vec::new(),
        remote_errors: Vec::new(),
        online_at_end: false,
        elapsed: Duration::ZERO,
    };
    for frame in 0..frames {
        memory[GAMEPAD_SAMPLES..GAMEPAD_SAMPLES + SAMPLE_SIZE].copy_from_slice(&local(frame).0);
        memory[GAMEPAD_ERROR..GAMEPAD_ERROR + 4].copy_from_slice(&[0xFF; 4]);
        session.gamepad_read(&mut gamepad_guest(&mut memory, 1));
        played
            .gamepad
            .push(memory[GAMEPAD_SAMPLES..GAMEPAD_SAMPLES + SAMPLE_SIZE].to_vec());
        played.gamepad_errors.push(word(&memory, GAMEPAD_ERROR));

        let slots = REMOTE_BASE as usize;
        memory[slots..slots + REMOTE_SLOT * REMOTE_CHANNELS as usize].fill(UNTOUCHED);
        for channel in 0..REMOTE_CHANNELS {
            session.remote_read(&mut remote_guest(&mut memory, channel, 1));
        }
        let first =
            |channel: usize| memory[slots + channel * REMOTE_SLOT..][..REMOTE_SAMPLE_SIZE].to_vec();
        played
            .remotes
            .push([first(0), first(1), first(2), first(3)]);
        played
            .remote_errors
            .push(word(&memory, slots + REMOTE_ERROR));
    }
    played.online_at_end = session.play_frame().is_some();
    played.elapsed = started.elapsed();
    Ok(played)
}

/// Runs a player on its own thread. With `linger`, the session stays open
/// after play until a message arrives.
fn spawn_player(
    mut session: Session,
    local: fn(u32) -> GamepadSample,
    frames: u32,
    linger: Option<Receiver<()>>,
) -> Receiver<Result<Played, String>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let played = play(&mut session, local, frames);
        let _ = sender.send(played);
        if let Some(linger) = linger {
            let _ = linger.recv_timeout(DEADLINE);
        }
    });
    receiver
}

fn finish(player: &Receiver<Result<Played, String>>) -> Played {
    player
        .recv_timeout(DEADLINE)
        .expect("the player timed out or panicked")
        .expect("the player failed")
}

fn assert_applied(played: &Played, frame: usize, remotes: &[RemoteSample]) {
    assert_eq!(
        played.gamepad[frame],
        host_local(source_frame(frame as u32)).0,
        "gamepad in frame {frame}"
    );
    assert_eq!(
        played.gamepad_errors[frame], 0,
        "error word in frame {frame}"
    );
    assert_eq!(
        played.remotes[frame][0], remotes[frame].0,
        "remote 0 in frame {frame}"
    );
    assert_eq!(played.remote_errors[frame], 0);
}

fn assert_left_alone(played: &Played, frame: usize) {
    assert_eq!(
        played.gamepad[frame],
        client_local(frame as u32).0,
        "gamepad in frame {frame}"
    );
    assert_eq!(
        played.remotes[frame][0], [UNTOUCHED; REMOTE_SAMPLE_SIZE],
        "remote 0 in frame {frame}"
    );
}

fn assert_other_channels_untouched(played: &Played) {
    for (frame, remotes) in played.remotes.iter().enumerate() {
        for (channel, remote) in remotes.iter().enumerate().skip(1) {
            assert_eq!(
                remote, &[UNTOUCHED; REMOTE_SAMPLE_SIZE],
                "remote {channel} in frame {frame}"
            );
        }
    }
}

#[test]
fn both_ends_play_the_host_gamepad_and_the_client_remote() {
    let host = host_session(2, DEADLINE);
    let client = client_session(&host, DEADLINE);
    let (release_host, host_linger) = mpsc::channel();
    let (release_client, client_linger) = mpsc::channel();
    let host_player = spawn_player(host, host_local, FRAMES, Some(host_linger));
    let client_player = spawn_player(client, client_local, FRAMES, Some(client_linger));
    let remotes = expected_remotes();

    let played = [finish(&host_player), finish(&client_player)];
    let _ = (release_host.send(()), release_client.send(()));
    for played in played {
        assert_eq!(played.gamepad.len(), FRAMES as usize);
        for frame in 0..FRAMES as usize {
            assert_applied(&played, frame, &remotes);
        }
        assert_other_channels_untouched(&played);
        assert!(played.online_at_end);
    }
}

#[test]
fn the_host_plays_on_alone_when_the_client_leaves() {
    const CLIENT_FRAMES: u32 = 40;
    let host = host_session(2, DEADLINE);
    let client = client_session(&host, DEADLINE);
    let host_player = spawn_player(host, host_local, FRAMES, None);
    let client_player = spawn_player(client, client_local, CLIENT_FRAMES, None);
    finish(&client_player);
    let played = finish(&host_player);
    let remotes = expected_remotes();

    assert!(played.online_at_end);
    let mut seat_gone = false;
    for frame in 0..FRAMES as usize {
        assert_eq!(
            played.gamepad[frame],
            host_local(source_frame(frame as u32)).0,
            "gamepad in frame {frame}"
        );
        let written = played.remotes[frame][0] == remotes[frame].0;
        if frame < CLIENT_FRAMES as usize {
            assert!(written, "the client was still there in frame {frame}");
        }
        if frame >= (CLIENT_FRAMES + DELAY) as usize {
            assert!(!written, "nothing came from the client in frame {frame}");
        }
        if !written {
            assert_eq!(played.remotes[frame][0], [UNTOUCHED; REMOTE_SAMPLE_SIZE]);
            seat_gone = true;
        }
        assert!(written != seat_gone, "the seat came back in frame {frame}");
    }
    assert_other_channels_untouched(&played);
}

fn assert_client_went_offline(played: &Played, at_least: u32) {
    let remotes = expected_remotes();
    let applied = (0..FRAMES as usize)
        .take_while(|&frame| played.gamepad_errors[frame] == 0)
        .count();
    assert!(applied >= at_least as usize, "{applied} frames were played");
    assert!(applied < FRAMES as usize, "the session never ended");
    for frame in 0..applied {
        assert_applied(played, frame, &remotes);
    }
    for frame in applied..FRAMES as usize {
        assert_left_alone(played, frame);
    }
    assert!(!played.online_at_end);
    assert!(
        played.elapsed < Duration::from_secs(2),
        "took {:?}",
        played.elapsed
    );
}

#[test]
fn the_client_goes_offline_when_the_host_vanishes() {
    const HOST_FRAMES: u32 = 30;
    let host = host_session(2, DEADLINE);
    let client = client_session(&host, SHORT_WAIT);
    let host_player = spawn_player(host, host_local, HOST_FRAMES, None);
    let client_player = spawn_player(client, client_local, FRAMES, None);
    finish(&host_player);
    assert_client_went_offline(&finish(&client_player), 0);
}

#[test]
fn the_client_goes_offline_when_the_host_goes_quiet() {
    const HOST_FRAMES: u32 = 30;
    let host = host_session(2, DEADLINE);
    let client = client_session(&host, SHORT_WAIT);
    let (release, linger) = mpsc::channel();
    let host_player = spawn_player(host, host_local, HOST_FRAMES, Some(linger));
    let client_player = spawn_player(client, client_local, FRAMES, None);
    finish(&host_player);
    let played = finish(&client_player);
    let _ = release.send(());
    assert_client_went_offline(&played, HOST_FRAMES);
}

#[test]
fn a_host_nobody_has_joined_leaves_the_guest_alone() {
    let mut session = host_session(2, DEADLINE);
    let mut memory = vec![UNTOUCHED; 0x8000];
    for _ in 0..50 {
        session.gamepad_read(&mut gamepad_guest(&mut memory, 1));
        for channel in 0..REMOTE_CHANNELS {
            session.remote_read(&mut remote_guest(&mut memory, channel, 1));
        }
    }
    assert!(memory.iter().all(|byte| *byte == UNTOUCHED));
    assert_eq!(session.play_frame(), None);
}
