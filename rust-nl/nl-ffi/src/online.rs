//! Play with other machines: this player's GamePad goes out as their seat's
//! input, and every seat's input comes back for the frame being played.

use crate::network::{Event, Network};
use crate::play::Play;
use nl_input::GamepadSample;
use nl_mii::StoreData;
use std::net::SocketAddr;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long a frame may be late before the session is given up.
pub(crate) const FRAME_WAIT: Duration = Duration::from_secs(5);

const POLL_INTERVAL: Duration = Duration::from_millis(1);

pub(crate) const OFFLINE_STATUS: &str = "role offline seat - play frame -";

pub(crate) enum Mode {
    Host { address: SocketAddr, players: usize },
    Join { address: SocketAddr },
}

pub(crate) struct OnlineConfig {
    pub mode: Mode,
    pub name: String,
    pub mii: StoreData,
    pub frame_wait: Duration,
    pub trace: bool,
}

pub(crate) struct Online {
    /// None once the session has ended.
    network: Option<Network>,
    play: Option<Play>,
    /// Why the connection ended, kept until the frames that came before it
    /// have been played.
    lost: Option<String>,
    frame_wait: Duration,
    trace: bool,
}

impl Online {
    /// None if the session cannot be set up; the reason is printed.
    pub(crate) fn new(config: OnlineConfig) -> Option<Self> {
        let network = match config.mode {
            Mode::Host { address, players } => {
                Network::host(address, &config.name, config.mii, players)
                    .inspect_err(|error| eprintln!("nl-core: cannot host on {address}: {error}"))
                    .ok()?
            }
            Mode::Join { address } => Network::join(address, config.name, config.mii),
        };
        Some(Self {
            network: Some(network),
            play: None,
            lost: None,
            frame_wait: config.frame_wait,
            trace: config.trace,
        })
    }

    /// Takes the local player's GamePad for one read and, once play has
    /// started, waits for everyone's input for that frame.
    pub(crate) fn read_gamepad(&mut self, local: &GamepadSample) {
        let was_playing = self.play.is_some();
        self.pump();
        if !was_playing || self.play.is_none() {
            return;
        }
        if let Err(reason) = self.send(local) {
            return self.go_offline(&reason);
        }
        self.wait_for_frame();
    }

    /// What `seat` holds in the frame being played.
    pub(crate) fn seat_sample(&self, seat: u8) -> Option<&[u8]> {
        self.play.as_ref()?.seat_sample(seat)
    }

    pub(crate) fn status(&self) -> String {
        let Some(network) = &self.network else {
            return OFFLINE_STATUS.to_string();
        };
        let seat = self.play.as_ref().map(Play::seat).or(network.seat());
        let seat = seat.map_or("-".to_string(), |seat| seat.to_string());
        let frame = self
            .play
            .as_ref()
            .map_or("-".to_string(), |play| play.frame().to_string());
        format!("role {} seat {seat} play frame {frame}", network.role())
    }

    #[cfg(test)]
    pub(crate) fn play_frame(&self) -> Option<u32> {
        self.play.as_ref().map(Play::frame)
    }

    #[cfg(test)]
    pub(crate) fn host_address(&self) -> Option<SocketAddr> {
        self.network.as_ref()?.host_address()
    }

    fn pump(&mut self) {
        let Some(network) = self.network.as_mut() else {
            return;
        };
        for event in network.poll() {
            let result = match event {
                Event::Started { input_delay } => self.begin_play(input_delay),
                Event::Frame { frame, samples } => match self.play.as_mut() {
                    Some(play) => play.receive(frame, samples),
                    None => Ok(()),
                },
                Event::Lost(reason) if self.play.is_some() => {
                    self.lost = Some(reason);
                    Ok(())
                }
                Event::Lost(reason) => Err(reason),
            };
            if let Err(reason) = result {
                return self.go_offline(&reason);
            }
        }
    }

    fn begin_play(&mut self, input_delay: u32) -> Result<(), String> {
        let network = self.network.as_ref().ok_or("no connection")?;
        let seat = network
            .seat()
            .ok_or("play started before a seat was given")?;
        if self.trace {
            eprintln!("nl-core: play starts as {} in seat {seat}", network.role());
        }
        self.play = Some(Play::new(seat, input_delay));
        Ok(())
    }

    fn send(&mut self, local: &GamepadSample) -> Result<(), String> {
        let (Some(network), Some(play)) = (self.network.as_mut(), self.play.as_mut()) else {
            return Ok(());
        };
        if self.lost.is_some() {
            return Ok(());
        }
        for (frame, sample) in play.outgoing(local) {
            network.submit(frame, &sample)?;
        }
        Ok(())
    }

    fn wait_for_frame(&mut self) {
        let deadline = Instant::now() + self.frame_wait;
        while let Some(play) = self.play.as_mut() {
            if play.advance() {
                return;
            }
            if let Some(reason) = self.lost.take() {
                return self.go_offline(&reason);
            }
            if Instant::now() >= deadline {
                let reason = format!(
                    "no input for frame {} after {:?}",
                    play.frame(),
                    self.frame_wait
                );
                return self.go_offline(&reason);
            }
            sleep(POLL_INTERVAL);
            self.pump();
        }
    }

    fn go_offline(&mut self, reason: &str) {
        eprintln!("nl-core: going offline: {reason}");
        self.network = None;
        self.play = None;
    }
}
