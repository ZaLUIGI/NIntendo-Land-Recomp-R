//! Gathers each seat's sample per frame and releases a frame once every seat
//! has delivered it.

use std::collections::VecDeque;

use crate::protocol::{MAX_INPUT_BYTES, SEAT_COUNT, SeatSample};

/// How far past the next frame to release a sample may be.
pub const MAX_FRAMES_AHEAD: u32 = 600;

type Row = [Option<Vec<u8>>; SEAT_COUNT];

pub struct FrameCollector {
    seats: Vec<u8>,
    next: u32,
    pending: VecDeque<Row>,
}

impl FrameCollector {
    pub fn new(seats: &[u8]) -> Self {
        Self {
            seats: seats.to_vec(),
            next: 0,
            pending: VecDeque::new(),
        }
    }

    /// False when the sample is refused: too far ahead, or too long.
    /// Duplicates, released frames and unknown seats are ignored.
    pub fn push(&mut self, seat: u8, frame: u32, sample: Vec<u8>) -> bool {
        if sample.len() > MAX_INPUT_BYTES {
            return false;
        }
        if frame < self.next || !self.seats.contains(&seat) {
            return true;
        }
        let ahead = frame - self.next;
        if ahead >= MAX_FRAMES_AHEAD {
            return false;
        }
        let ahead = ahead as usize;
        if self.pending.len() <= ahead {
            self.pending.resize_with(ahead + 1, Default::default);
        }
        let slot = &mut self.pending[ahead][usize::from(seat)];
        if slot.is_none() {
            *slot = Some(sample);
        }
        true
    }

    /// The next frame in order, once every seat has a sample for it.
    pub fn next_complete(&mut self) -> Option<(u32, Vec<SeatSample>)> {
        if self.seats.is_empty() {
            return None;
        }
        let row = self.pending.front()?;
        if self
            .seats
            .iter()
            .any(|&seat| row[usize::from(seat)].is_none())
        {
            return None;
        }
        let mut row = self.pending.pop_front()?;
        let samples = self
            .seats
            .iter()
            .filter_map(|&seat| {
                row[usize::from(seat)]
                    .take()
                    .map(|sample| SeatSample { seat, sample })
            })
            .collect();
        let frame = self.next;
        self.next += 1;
        Some((frame, samples))
    }

    /// Stops waiting for a seat and drops what it had queued.
    pub fn remove_seat(&mut self, seat: u8) {
        self.seats.retain(|&s| s != seat);
        for row in &mut self.pending {
            if let Some(slot) = row.get_mut(usize::from(seat)) {
                *slot = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(seat: u8, frame: u32) -> Vec<u8> {
        vec![seat, frame as u8]
    }

    fn seats_of(samples: &[SeatSample]) -> Vec<u8> {
        samples.iter().map(|s| s.seat).collect()
    }

    #[test]
    fn a_frame_waits_for_every_seat() {
        let mut frames = FrameCollector::new(&[0, 2]);
        frames.push(0, 0, sample(0, 0));
        assert!(frames.next_complete().is_none());
        frames.push(2, 0, sample(2, 0));
        let (frame, samples) = frames.next_complete().unwrap();
        assert_eq!(frame, 0);
        assert_eq!(seats_of(&samples), [0, 2]);
        assert_eq!(samples[1].sample, sample(2, 0));
        assert!(frames.next_complete().is_none());
    }

    #[test]
    fn frames_come_out_in_order() {
        let mut frames = FrameCollector::new(&[0, 1]);
        for frame in (0..4).rev() {
            frames.push(0, frame, sample(0, frame));
            frames.push(1, frame, sample(1, frame));
        }
        let released: Vec<u32> = std::iter::from_fn(|| frames.next_complete())
            .map(|(frame, _)| frame)
            .collect();
        assert_eq!(released, [0, 1, 2, 3]);
    }

    #[test]
    fn a_second_sample_for_the_same_seat_and_frame_is_ignored() {
        let mut frames = FrameCollector::new(&[0]);
        assert!(frames.push(0, 0, vec![1]));
        assert!(frames.push(0, 0, vec![2]));
        let (_, samples) = frames.next_complete().unwrap();
        assert_eq!(samples[0].sample, [1]);
    }

    #[test]
    fn a_sample_for_a_released_frame_is_ignored() {
        let mut frames = FrameCollector::new(&[0]);
        frames.push(0, 0, vec![1]);
        frames.next_complete().unwrap();
        assert!(frames.push(0, 0, vec![2]));
        assert!(frames.next_complete().is_none());
    }

    #[test]
    fn a_late_seat_holds_frames_back() {
        let mut frames = FrameCollector::new(&[0, 1]);
        for frame in 0..10 {
            frames.push(0, frame, sample(0, frame));
        }
        frames.push(1, 0, sample(1, 0));
        assert_eq!(frames.next_complete().unwrap().0, 0);
        assert!(frames.next_complete().is_none());
        frames.push(1, 1, sample(1, 1));
        assert_eq!(frames.next_complete().unwrap().0, 1);
    }

    #[test]
    fn removing_a_seat_releases_what_it_held_up() {
        let mut frames = FrameCollector::new(&[0, 1]);
        for frame in 0..3 {
            frames.push(0, frame, sample(0, frame));
        }
        frames.push(1, 2, sample(1, 2));
        frames.remove_seat(1);
        for expected in 0..3 {
            let (frame, samples) = frames.next_complete().unwrap();
            assert_eq!(frame, expected);
            assert_eq!(seats_of(&samples), [0]);
        }
    }

    #[test]
    fn nothing_is_released_without_seats() {
        let mut frames = FrameCollector::new(&[0]);
        frames.remove_seat(0);
        frames.push(0, 0, vec![1]);
        assert!(frames.next_complete().is_none());
    }

    #[test]
    fn a_sample_from_an_unknown_seat_is_ignored() {
        let mut frames = FrameCollector::new(&[0]);
        frames.push(3, 0, vec![1]);
        frames.push(0, 0, vec![2]);
        let (_, samples) = frames.next_complete().unwrap();
        assert_eq!(seats_of(&samples), [0]);
    }

    #[test]
    fn a_seat_cannot_queue_too_far_ahead() {
        let mut frames = FrameCollector::new(&[0, 1]);
        assert!(frames.push(0, MAX_FRAMES_AHEAD - 1, vec![]));
        assert!(!frames.push(0, MAX_FRAMES_AHEAD, vec![]));
        assert!(!frames.push(0, u32::MAX, vec![]));
    }

    #[test]
    fn the_bound_moves_with_the_released_frames() {
        let mut frames = FrameCollector::new(&[0]);
        frames.push(0, 0, vec![]);
        frames.next_complete().unwrap();
        assert!(frames.push(0, MAX_FRAMES_AHEAD, vec![]));
        assert!(!frames.push(0, MAX_FRAMES_AHEAD + 1, vec![]));
    }

    #[test]
    fn an_oversized_sample_is_refused() {
        let mut frames = FrameCollector::new(&[0]);
        assert!(!frames.push(0, 0, vec![0; MAX_INPUT_BYTES + 1]));
        assert!(frames.push(0, 0, vec![0; MAX_INPUT_BYTES]));
    }
}
