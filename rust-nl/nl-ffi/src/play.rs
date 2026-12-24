//! One session's play: what this player sends for each frame, and the
//! frames that came back and are waiting to be played.

use nl_input::{GamepadSample, remote_from_gamepad};
use nl_net::{GAMEPAD_SEAT, MAX_FRAMES_AHEAD, SeatSample};
use std::collections::VecDeque;

pub(crate) struct Play {
    seat: u8,
    input_delay: u32,
    /// The frame the next GamePad read plays.
    frame: u32,
    received: u32,
    queue: VecDeque<Vec<SeatSample>>,
    current: Vec<SeatSample>,
    last_remote_held: u32,
}

impl Play {
    pub(crate) fn new(seat: u8, input_delay: u32) -> Self {
        Self {
            seat,
            input_delay,
            frame: 0,
            received: 0,
            queue: VecDeque::new(),
            current: Vec::new(),
            last_remote_held: 0,
        }
    }

    pub(crate) fn frame(&self) -> u32 {
        self.frame
    }

    pub(crate) fn seat(&self) -> u8 {
        self.seat
    }

    /// The frames to send for this read: the first read also fills the frames
    /// before the delay, so the first frames exist.
    pub(crate) fn outgoing(&mut self, local: &GamepadSample) -> Vec<(u32, Vec<u8>)> {
        let first = if self.frame == 0 {
            0
        } else {
            self.frame + self.input_delay
        };
        (first..=self.frame + self.input_delay)
            .map(|frame| (frame, self.sample_for_seat(local)))
            .collect()
    }

    fn sample_for_seat(&mut self, local: &GamepadSample) -> Vec<u8> {
        if self.seat == GAMEPAD_SEAT {
            return local.0.to_vec();
        }
        let remote = remote_from_gamepad(local, self.last_remote_held);
        self.last_remote_held = remote.held();
        remote.0.to_vec()
    }

    /// Keeps a frame from the network for later; fails if the stream breaks
    /// its order or runs too far ahead of play.
    pub(crate) fn receive(&mut self, frame: u32, samples: Vec<SeatSample>) -> Result<(), String> {
        if frame != self.received {
            return Err(format!(
                "frame {frame} arrived when {} was next",
                self.received
            ));
        }
        if self.queue.len() >= MAX_FRAMES_AHEAD as usize {
            return Err("the frames are too far ahead of play".to_string());
        }
        self.received += 1;
        self.queue.push_back(samples);
        Ok(())
    }

    /// Moves on to the next frame if it has arrived.
    pub(crate) fn advance(&mut self) -> bool {
        let Some(samples) = self.queue.pop_front() else {
            return false;
        };
        self.current = samples;
        self.frame += 1;
        true
    }

    /// What `seat` holds in the frame being played.
    pub(crate) fn seat_sample(&self, seat: u8) -> Option<&[u8]> {
        self.current
            .iter()
            .find(|entry| entry.seat == seat)
            .map(|entry| entry.sample.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_input::buttons::{gamepad, remote};

    fn pressed(sample: &[u8]) -> u32 {
        u32::from_be_bytes(sample[4..8].try_into().unwrap())
    }

    fn pad(held: u32) -> GamepadSample {
        let mut sample = GamepadSample::default();
        sample.0[..4].copy_from_slice(&held.to_be_bytes());
        sample
    }

    #[test]
    fn the_first_read_sends_every_frame_up_to_the_delay() {
        let mut play = Play::new(GAMEPAD_SEAT, 3);
        let frames: Vec<u32> = play
            .outgoing(&pad(1))
            .into_iter()
            .map(|(frame, _)| frame)
            .collect();
        assert_eq!(frames, [0, 1, 2, 3]);
        play.receive(0, Vec::new()).unwrap();
        assert!(play.advance());
        let frames: Vec<u32> = play
            .outgoing(&pad(1))
            .into_iter()
            .map(|(frame, _)| frame)
            .collect();
        assert_eq!(frames, [4]);
    }

    #[test]
    fn a_remote_seat_sends_each_frame_chained_to_the_one_before() {
        let mut play = Play::new(1, 2);
        let sent = play.outgoing(&pad(gamepad::A));
        let pressed: Vec<u32> = sent.iter().map(|(_, sample)| pressed(sample)).collect();
        assert_eq!(pressed, [remote::A, 0, 0]);
    }

    #[test]
    fn frames_out_of_order_or_too_far_ahead_are_refused() {
        let mut play = Play::new(GAMEPAD_SEAT, 3);
        assert!(play.receive(1, Vec::new()).is_err());
        for frame in 0..MAX_FRAMES_AHEAD {
            play.receive(frame, Vec::new()).unwrap();
        }
        assert!(play.receive(MAX_FRAMES_AHEAD, Vec::new()).is_err());
    }
}
