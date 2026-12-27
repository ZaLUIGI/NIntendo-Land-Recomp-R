//! What the core remembers between hook calls.

use crate::guest::{NlGuest, SAMPLES_READ};
use nl_input::{GamepadSample, Playback, Recorder};
use nl_mii::{NAME_LENGTH, StoreData};
#[cfg(feature = "online")]
use nl_input::{REMOTE_SAMPLE_SIZE, SAMPLE_SIZE};
#[cfg(feature = "online")]
use nl_online::{FRAME_WAIT, GAMEPAD_SEAT, Mode, OFFLINE_STATUS, Online, OnlineConfig};
use std::fs::{self, File};
#[cfg(feature = "online")]
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[cfg(not(feature = "online"))]
const OFFLINE_STATUS: &str = "role offline seat - play frame -";

/// The game calls its GamePad read from one place, with the object that
/// keeps the samples in r31; the number of samples comes back in r3.
const READER: usize = 31;
const READER_SAMPLES: u32 = 0x14;
const READER_ERROR: u32 = 0xAD8;

/// The game reads its Wii Remotes from one place too: r31 is the slot of the
/// remote being read and r30 the slot of the first one.
const REMOTE_SLOT: usize = 31;
const FIRST_REMOTE_SLOT: usize = 30;
const REMOTE_SLOT_SIZE: u32 = 0xF08;
#[cfg(feature = "online")]
const REMOTE_ERROR: u32 = 0xF04;
const REMOTE_CHANNELS: usize = 4;
/// Seat 0 is the GamePad; the remotes sit in the seats after it.
#[cfg(feature = "online")]
const FIRST_REMOTE_SEAT: u8 = 1;

const FRAMES_PER_TRACE_LINE: u64 = 600;

const DEFAULT_NAME: &str = "Player";
#[cfg(feature = "online")]
const DEFAULT_PLAYERS: usize = 2;
#[cfg(feature = "online")]
const PLAYER_COUNTS: std::ops::RangeInclusive<usize> = 2..=5;

#[derive(Default)]
pub(crate) struct Session {
    frames: u64,
    gamepad_reads: u64,
    remote_reads: [u64; REMOTE_CHANNELS],
    gamepad: GamepadSample,
    recorder: Option<Recorder<File>>,
    playback: Option<Playback>,
    #[cfg(feature = "online")]
    online: Option<Online>,
    trace: bool,
}

pub(crate) fn lock() -> MutexGuard<'static, Session> {
    static SESSION: OnceLock<Mutex<Session>> = OnceLock::new();
    let session = SESSION.get_or_init(|| Mutex::new(Session::from_environment()));
    session
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Session {
    /// `NL_GAMEPAD_RECORD` names a file to write the GamePad to,
    /// `NL_GAMEPAD_PLAY` one to drive it from, and `NL_TRACE` prints a
    /// progress line every ten seconds of play. `NL_HOST` and `NL_JOIN` start
    /// online play.
    fn from_environment() -> Self {
        let recorder = std::env::var_os("NL_GAMEPAD_RECORD").and_then(|path| {
            File::create(&path)
                .and_then(Recorder::new)
                .inspect_err(|error| eprintln!("nl-core: cannot record to {path:?}: {error}"))
                .ok()
        });
        let playback = std::env::var_os("NL_GAMEPAD_PLAY").and_then(|path| {
            fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| Playback::parse(&text).map_err(|error| error.to_string()))
                .inspect_err(|error| eprintln!("nl-core: cannot play {path:?}: {error}"))
                .ok()
        });
        let trace = std::env::var_os("NL_TRACE").is_some();
        #[cfg(feature = "online")]
        let online = online_config_from_environment(trace).and_then(Online::new);
        Self {
            recorder,
            playback,
            #[cfg(feature = "online")]
            online,
            trace,
            ..Self::default()
        }
    }

    pub(crate) fn frame_ended(&mut self) {
        self.frames += 1;
        if self.trace && self.frames.is_multiple_of(FRAMES_PER_TRACE_LINE) {
            #[cfg(feature = "online")]
            let status = self
                .online
                .as_ref()
                .map_or(OFFLINE_STATUS.to_string(), Online::status);
            #[cfg(not(feature = "online"))]
            let status = OFFLINE_STATUS.to_string();
            eprintln!(
                "nl-core: frame {} gamepad reads {} remote reads {:?} held {:08x} touch {:?} {status}",
                self.frames,
                self.gamepad_reads,
                self.remote_reads,
                self.gamepad.held(),
                self.gamepad.touch(),
            );
        }
    }

    pub(crate) fn gamepad_read(&mut self, guest: &mut NlGuest) {
        let read = self.gamepad_reads;
        self.gamepad_reads += 1;
        let reader = guest.gpr[READER];
        let samples = reader.wrapping_add(READER_SAMPLES);
        let error = reader.wrapping_add(READER_ERROR);

        self.take_local_gamepad(guest, read, samples, error);
        #[cfg(feature = "online")]
        if let Some(online) = &mut self.online {
            online.read_gamepad(&self.gamepad);
            if let Some(sample) = online
                .seat_sample(GAMEPAD_SEAT)
                .filter(|sample| sample.len() == SAMPLE_SIZE)
            {
                guest.replace_first_sample(samples, error, sample);
            }
        }
    }

    pub(crate) fn remote_read(&mut self, guest: &mut NlGuest) {
        let slot = guest.gpr[REMOTE_SLOT];
        let Some(channel) = remote_channel(slot, guest.gpr[FIRST_REMOTE_SLOT]) else {
            return;
        };
        self.remote_reads[channel] += 1;

        #[cfg(feature = "online")]
        {
            let seat = FIRST_REMOTE_SEAT + channel as u8;
            let Some(sample) = self
                .online
                .as_ref()
                .and_then(|online| online.seat_sample(seat))
            else {
                return;
            };
            if sample.len() == REMOTE_SAMPLE_SIZE {
                guest.replace_first_sample(slot, slot.wrapping_add(REMOTE_ERROR), sample);
            }
        }
    }

    /// Keeps the local player's GamePad in `self.gamepad`: the playback's
    /// sample if there is one, otherwise what the game just read.
    fn take_local_gamepad(&mut self, guest: &mut NlGuest, read: u64, samples: u32, error: u32) {
        if let Some(sample) = self
            .playback
            .as_ref()
            .and_then(|playback| playback.sample_at(read))
        {
            if guest.replace_first_sample(samples, error, &sample.0) {
                self.gamepad = *sample;
            }
            return;
        }

        if (guest.gpr[SAMPLES_READ] as i32) < 1 || !guest.read_bytes(samples, &mut self.gamepad.0) {
            return;
        }
        if let Some(recorder) = &mut self.recorder
            && let Err(error) = recorder.record(read, &self.gamepad)
        {
            eprintln!("nl-core: recording stopped: {error}");
            self.recorder = None;
        }
    }
}

#[cfg(all(test, feature = "online"))]
impl Session {
    pub(crate) fn with_online(online: Online) -> Self {
        Self {
            online: Some(online),
            ..Self::default()
        }
    }

    pub(crate) fn play_frame(&self) -> Option<u32> {
        self.online.as_ref()?.play_frame()
    }

    pub(crate) fn host_address(&self) -> Option<SocketAddr> {
        self.online.as_ref()?.host_address()
    }
}

fn remote_channel(slot: u32, first_slot: u32) -> Option<usize> {
    let offset = slot.checked_sub(first_slot)?;
    let channel = (offset / REMOTE_SLOT_SIZE) as usize;
    (offset % REMOTE_SLOT_SIZE == 0 && channel < REMOTE_CHANNELS).then_some(channel)
}

/// `NL_HOST=<ip:port>` or `NL_JOIN=<ip:port>` turn online play on, with
/// `NL_NAME`, `NL_MII` and, for the host, `NL_PLAYERS` to describe the player.
#[cfg(feature = "online")]
fn online_config_from_environment(trace: bool) -> Option<OnlineConfig> {
    let host = std::env::var("NL_HOST").ok();
    let join = std::env::var("NL_JOIN").ok();
    let mode = match (host, join) {
        (None, None) => return None,
        (Some(_), Some(_)) => {
            eprintln!("nl-core: NL_HOST and NL_JOIN are both set, staying offline");
            return None;
        }
        (Some(address), None) => Mode::Host {
            address: parse_address(&address)?,
            players: players_from_environment()?,
        },
        (None, Some(address)) => Mode::Join {
            address: parse_address(&address)?,
        },
    };
    let name = player_name();
    let mii = mii_from_environment(&name)?;
    Some(OnlineConfig {
        mode,
        name,
        mii,
        frame_wait: FRAME_WAIT,
        trace,
    })
}

#[cfg(feature = "online")]
fn parse_address(text: &str) -> Option<SocketAddr> {
    text.parse()
        .inspect_err(|error| eprintln!("nl-core: {text:?} is not an ip:port address: {error}"))
        .ok()
}

#[cfg(feature = "online")]
fn players_from_environment() -> Option<usize> {
    let Ok(text) = std::env::var("NL_PLAYERS") else {
        return Some(DEFAULT_PLAYERS);
    };
    let players = text
        .parse()
        .ok()
        .filter(|players| PLAYER_COUNTS.contains(players));
    if players.is_none() {
        eprintln!("nl-core: NL_PLAYERS must be a number from 2 to 5, not {text:?}");
    }
    players
}

fn player_name() -> String {
    std::env::var("NL_NAME").unwrap_or_else(|_| DEFAULT_NAME.to_string())
}

pub fn player_mii() -> Option<StoreData> {
    mii_from_environment(&player_name())
}

/// The Mii in the `NL_MII` file, or one drawn from the name so that the same
/// name always gives the same Mii.
fn mii_from_environment(name: &str) -> Option<StoreData> {
    if let Some(path) = std::env::var_os("NL_MII") {
        match nl_mii::library::load(Path::new(&path)) {
            Ok(mii) => return Some(mii),
            Err(error) => eprintln!("nl-core: cannot load the Mii {path:?}: {error}"),
        }
    }
    let mii_name: String = name.chars().take(NAME_LENGTH).collect();
    nl_mii::random_mii(seed_from_name(name), &mii_name)
        .or_else(|_| nl_mii::random_mii(seed_from_name(name), DEFAULT_NAME))
        .inspect_err(|error| eprintln!("nl-core: cannot make a Mii: {error}"))
        .ok()
}

/// FNV-1a, so the seed does not change between builds.
fn seed_from_name(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_guest::{READER_ADDRESS, gamepad_guest};
    use nl_input::SAMPLE_SIZE;

    fn sample(first: u8) -> GamepadSample {
        let mut sample = GamepadSample::default();
        sample.0[3] = first;
        sample
    }

    #[test]
    fn playback_replaces_what_the_game_read() {
        let mut memory = vec![0xAA; 0x1000];
        let line = format!("2 {}", "00".repeat(SAMPLE_SIZE - 1) + "5c");
        let mut session = Session {
            playback: Some(Playback::parse(&line).unwrap()),
            ..Session::default()
        };

        for read in 0..2 {
            let mut guest = gamepad_guest(&mut memory, -1);
            session.gamepad_read(&mut guest);
            assert_eq!(
                guest.gpr[SAMPLES_READ] as i32, -1,
                "read {read} is before the recording"
            );
        }
        assert!(memory.iter().all(|byte| *byte == 0xAA));

        let mut guest = gamepad_guest(&mut memory, -1);
        session.gamepad_read(&mut guest);
        assert_eq!(guest.gpr[SAMPLES_READ], 1);
        let samples = (READER_ADDRESS + READER_SAMPLES) as usize;
        assert_eq!(memory[samples + SAMPLE_SIZE - 1], 0x5C);
        assert_eq!(
            memory[samples + SAMPLE_SIZE],
            0xAA,
            "only the first sample is written"
        );
        let error = (READER_ADDRESS + READER_ERROR) as usize;
        assert_eq!(memory[error..error + 4], [0; 4]);
    }

    #[test]
    fn a_read_without_samples_is_left_alone() {
        let mut memory = vec![0; 0x1000];
        let mut session = Session {
            gamepad: sample(9),
            ..Session::default()
        };
        session.gamepad_read(&mut gamepad_guest(&mut memory, 0));
        assert_eq!(session.gamepad.held(), 9);
        assert_eq!(session.gamepad_reads, 1);
    }

    #[test]
    fn an_unmapped_reader_changes_nothing() {
        let mut memory = vec![0; 0x80];
        let line = format!("0 {}", "11".repeat(SAMPLE_SIZE));
        let mut session = Session {
            playback: Some(Playback::parse(&line).unwrap()),
            ..Session::default()
        };
        let mut guest = gamepad_guest(&mut memory, 0);
        session.gamepad_read(&mut guest);
        assert_eq!(guest.gpr[SAMPLES_READ], 0);
    }

    #[test]
    fn remote_reads_are_counted_by_channel_and_change_nothing_offline() {
        use crate::test_guest::{REMOTE_BASE, remote_guest};
        let mut memory = vec![0x77; 0x8000];
        let mut session = Session::default();
        for channel in [0, 2, 2, 3] {
            session.remote_read(&mut remote_guest(&mut memory, channel, 1));
        }
        assert_eq!(session.remote_reads, [1, 0, 2, 1]);
        assert!(memory.iter().all(|byte| *byte == 0x77));
        assert!(REMOTE_BASE as usize + REMOTE_CHANNELS * REMOTE_SLOT_SIZE as usize <= memory.len());
    }

    #[test]
    fn a_slot_that_is_no_remote_is_not_counted() {
        let mut memory = vec![0; 0x8000];
        let mut session = Session::default();
        let mut guest = crate::test_guest::remote_guest(&mut memory, 0, 1);
        guest.gpr[REMOTE_SLOT] += 4;
        session.remote_read(&mut guest);
        guest.gpr[REMOTE_SLOT] = guest.gpr[FIRST_REMOTE_SLOT] - 4;
        session.remote_read(&mut guest);
        guest.gpr[REMOTE_SLOT] = guest.gpr[FIRST_REMOTE_SLOT] + 4 * REMOTE_SLOT_SIZE;
        session.remote_read(&mut guest);
        assert_eq!(session.remote_reads, [0; REMOTE_CHANNELS]);
    }
}
