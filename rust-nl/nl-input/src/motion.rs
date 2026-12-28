//! How the GamePad is held, from a drag of the mouse or a gamepad's sensors.
//!
//! The axes are SDL's: x to the right, y out of the face and z towards the
//! player, for a pad lying flat and for the room around it.

use std::f32::consts::{PI, TAU};

/// Radians turned for each point the mouse moves.
const DRAG_SPEED: f32 = 0.3 * PI / 180.0;
/// Far enough to look up from a GamePad held upright.
const MAX_PITCH: f32 = 0.75 * PI;
/// How much of the way to the mouse one read turns, so nothing jumps.
const FOLLOW: f32 = 0.35;
/// The game reads the GamePad once a frame.
const READS_PER_SECOND: f32 = 60.0;
const GRAVITY: f32 = 9.80665;
/// How strongly each reading of gravity pulls the pose upright.
const LEVELLING: f32 = 0.02;
/// Beyond this share of gravity the pad is being swung, not held.
const STEADY: f32 = 0.2;
/// A longer silence is a pause of the sensor, not a turn.
const MAX_STEP: f32 = 0.1;

/// How far a GamePad held on its side leans back, as in a player's hands.
const SIDE_TILT: f32 = PI / 4.0;

type Vector = [f32; 3];

const UP: Vector = [0.0, 1.0, 0.0];

/// The motion part of a sample, in the console's signs and units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionReading {
    /// In units of gravity.
    pub acceleration: Vector,
    pub acceleration_change: f32,
    /// Revolutions a second about each axis.
    pub turning: Vector,
    /// Revolutions since the start.
    pub turned: Vector,
    /// The GamePad's own axes, one to a row.
    pub direction: [Vector; 3],
}

impl Default for MotionReading {
    fn default() -> Self {
        reading(Rotation::default())
    }
}

/// A unit quaternion.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rotation {
    w: f32,
    v: Vector,
}

impl Default for Rotation {
    fn default() -> Self {
        Self {
            w: 1.0,
            v: [0.0; 3],
        }
    }
}

impl Rotation {
    /// A turn about the vector by its length in radians.
    fn about(turn: Vector) -> Self {
        let angle = length(turn);
        if angle < 1e-9 {
            return Self::default();
        }
        let (sin, cos) = (angle / 2.0).sin_cos();
        Self {
            w: cos,
            v: turn.map(|part| part / angle * sin),
        }
    }

    /// The vector `about` would build this from, the short way round.
    fn turn(self) -> Vector {
        let sin = length(self.v);
        if sin < 1e-9 {
            return [0.0; 3];
        }
        let angle = 2.0 * sin.atan2(self.w.abs()) * self.w.signum();
        self.v.map(|part| part / sin * angle)
    }

    /// This turn seen from the room after `inner` seen from the pad.
    fn then(self, inner: Self) -> Self {
        let cross = cross(self.v, inner.v);
        let w = self.w * inner.w - dot(self.v, inner.v);
        let v = [0, 1, 2].map(|i| self.w * inner.v[i] + inner.w * self.v[i] + cross[i]);
        let size = (w * w + dot(v, v)).sqrt();
        Self {
            w: w / size,
            v: v.map(|part| part / size),
        }
    }

    fn inverse(self) -> Self {
        Self {
            w: self.w,
            v: self.v.map(|part| -part),
        }
    }

    fn apply(self, vector: Vector) -> Vector {
        let twice = cross(self.v, vector).map(|part| 2.0 * part);
        let across = cross(self.v, twice);
        [0, 1, 2].map(|i| vector[i] + self.w * twice[i] + across[i])
    }
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(vector: Vector) -> f32 {
    dot(vector, vector).sqrt()
}

/// A GamePad held still this way. The console counts its up axis downwards.
fn reading(pose: Rotation) -> MotionReading {
    let [x, y, z] = [[1.0, 0.0, 0.0], UP, [0.0, 0.0, 1.0]].map(|axis| pose.apply(axis));
    MotionReading {
        acceleration: [x[1], -y[1], z[1]],
        acceleration_change: 0.0,
        turning: [0.0; 3],
        turned: [0.0; 3],
        direction: [
            [x[0], -x[1], x[2]],
            [-y[0], y[1], -y[2]],
            [z[0], -z[1], z[2]],
        ],
    }
}

pub struct Motion {
    dragging: bool,
    /// The mouse's turn to the left and tilt towards the player: asked for,
    /// and reached so far.
    wanted: (f32, f32),
    reached: (f32, f32),
    /// Held on its side with the right edge up, and how much of that turn is
    /// done.
    sideways: bool,
    side_share: f32,
    pad: Rotation,
    levelled: bool,
    last_turn: Option<u64>,
    last_pose: Rotation,
    last_acceleration: Option<Vector>,
    turned: Vector,
    turn_to_point: bool,
    speed_scale: f32,
    invert_y: bool,
    shake: bool,
    tilt_to_steer: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            dragging: false,
            wanted: (0.0, 0.0),
            reached: (0.0, 0.0),
            sideways: false,
            side_share: 0.0,
            pad: Rotation::default(),
            levelled: false,
            last_turn: None,
            last_pose: Rotation::default(),
            last_acceleration: None,
            turned: [0.0; 3],
            turn_to_point: true,
            speed_scale: 1.0,
            invert_y: false,
            shake: true,
            tilt_to_steer: true,
        }
    }
}

impl Motion {
    pub fn configure(
        &mut self,
        turn_to_point: bool,
        pointer_speed: u32,
        invert_y: bool,
        shake: bool,
        tilt_to_steer: bool,
    ) {
        self.turn_to_point = turn_to_point;
        self.speed_scale = (pointer_speed.clamp(10, 400) as f32) / 100.0;
        self.invert_y = invert_y;
        self.shake = shake;
        self.tilt_to_steer = tilt_to_steer;
        if !turn_to_point {
            self.drag_end();
        }
        if !tilt_to_steer {
            self.pad_removed();
        }
    }

    pub fn drag_start(&mut self) {
        if self.turn_to_point {
            self.dragging = true;
        }
    }

    pub fn drag(&mut self, right: f32, down: f32) {
        if self.dragging && self.turn_to_point {
            let speed = DRAG_SPEED * self.speed_scale;
            let dy = if self.invert_y { -down } else { down };
            self.wanted.0 -= right * speed;
            self.wanted.1 = (self.wanted.1 - dy * speed).clamp(-MAX_PITCH, MAX_PITCH);
        }
    }

    /// Letting go puts the GamePad back down.
    pub fn drag_end(&mut self) {
        self.dragging = false;
        self.wanted = (0.0, 0.0);
    }

    pub fn turn_sideways(&mut self) {
        self.sideways = !self.sideways;
    }

    /// A gyroscope reading in radians a second, taken at `time` nanoseconds.
    pub fn pad_turning(&mut self, rate: Vector, time: u64) {
        if !self.tilt_to_steer {
            return;
        }
        if let Some(last) = self.last_turn.replace(time) {
            let step = time.saturating_sub(last) as f32 / 1e9;
            if step < MAX_STEP {
                let turn = Rotation::about(rate.map(|part| part * step));
                self.pad = self.pad.then(turn);
            }
        }
    }

    /// An accelerometer reading in metres a second squared.
    pub fn pad_acceleration(&mut self, acceleration: Vector) {
        if !self.tilt_to_steer {
            return;
        }
        let size = length(acceleration);
        if (size / GRAVITY - 1.0).abs() > STEADY {
            return;
        }
        let up = self.pad.apply(acceleration.map(|part| part / size));
        let axis = cross(up, UP);
        let sin = length(axis);
        let angle = sin.atan2(dot(up, UP));
        let share = if self.levelled { LEVELLING } else { 1.0 };
        if sin > 1e-6 {
            let correction = Rotation::about(axis.map(|part| part / sin * angle * share));
            self.pad = correction.then(self.pad);
        }
        self.levelled = true;
    }

    pub fn pad_removed(&mut self) {
        self.pad = Rotation::default();
        self.levelled = false;
        self.last_turn = None;
    }

    /// The motion since the last read.
    pub fn read(&mut self) -> MotionReading {
        self.reached.0 += (self.wanted.0 - self.reached.0) * FOLLOW;
        self.reached.1 += (self.wanted.1 - self.reached.1) * FOLLOW;
        let share = f32::from(u8::from(self.sideways));
        self.side_share += (share - self.side_share) * FOLLOW;
        let yaw = Rotation::about([0.0, self.reached.0, 0.0]);
        let pitch = Rotation::about([self.reached.1 + SIDE_TILT * self.side_share, 0.0, 0.0]);
        let side = Rotation::about([0.0, PI / 2.0 * self.side_share, 0.0]);
        let pose = yaw.then(pitch).then(side).then(self.pad);

        let [x, y, z] = self.last_pose.inverse().then(pose).turn();
        self.last_pose = pose;
        let step = [-x, y, -z].map(|part| part / TAU);
        for (total, part) in self.turned.iter_mut().zip(step) {
            *total += part;
        }

        let mut reading = reading(pose);
        let last = self.last_acceleration.replace(reading.acceleration);
        reading.acceleration_change = if self.shake {
            last.map_or(0.0, |last| {
                length([0, 1, 2].map(|i| reading.acceleration[i] - last[i]))
            })
        } else {
            0.0
        };
        reading.turning = step.map(|part| part * READS_PER_SECOND);
        reading.turned = self.turned;
        reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT_ANGLE: f32 = PI / 2.0;

    fn close(a: Vector, b: Vector) {
        let apart = length([0, 1, 2].map(|i| a[i] - b[i]));
        assert!(apart < 0.02, "{a:?} is not {b:?}");
    }

    fn settle(motion: &mut Motion) -> MotionReading {
        for _ in 0..60 {
            motion.read();
        }
        motion.read()
    }

    #[test]
    fn poses_match_the_console() {
        let flat = MotionReading::default();
        close(flat.acceleration, [0.0, -1.0, 0.0]);
        close(flat.direction[0], [1.0, 0.0, 0.0]);
        close(flat.direction[1], [0.0, 1.0, 0.0]);
        close(flat.direction[2], [0.0, 0.0, 1.0]);
        // Turned right, stood upright facing the player, leaned on its left.
        for (turn, rows) in [
            (
                [0.0, -RIGHT_ANGLE, 0.0],
                [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
            ),
            (
                [RIGHT_ANGLE, 0.0, 0.0],
                [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            ),
            (
                [0.0, 0.0, RIGHT_ANGLE],
                [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            ),
        ] {
            let held = reading(Rotation::about(turn));
            for (row, expected) in held.direction.into_iter().zip(rows) {
                close(row, expected);
            }
        }
    }

    #[test]
    fn a_drag_up_stands_the_gamepad_upright_until_let_go() {
        let mut motion = Motion::default();
        motion.drag(0.0, -300.0);
        assert_eq!(motion.read().direction, MotionReading::default().direction);
        motion.drag_start();
        motion.drag(0.0, -300.0);
        assert!(motion.read().turning[0] < 0.0);
        let held = settle(&mut motion);
        close(held.acceleration, [0.0, 0.0, -1.0]);
        close(held.turning, [0.0; 3]);
        close(held.turned, [-0.25, 0.0, 0.0]);
        motion.drag_end();
        let released = settle(&mut motion);
        close(released.acceleration, [0.0, -1.0, 0.0]);
        close(released.turned, [0.0; 3]);
    }

    #[test]
    fn a_drag_to_the_right_turns_right() {
        let mut motion = Motion::default();
        motion.drag_start();
        motion.drag(300.0, 0.0);
        close(settle(&mut motion).direction[2], [-1.0, 0.0, 0.0]);
    }

    #[test]
    fn held_on_its_side_the_right_edge_is_up() {
        let mut motion = Motion::default();
        motion.turn_sideways();
        let half = 0.5f32.sqrt();
        close(settle(&mut motion).acceleration, [half, -half, 0.0]);
        motion.drag_start();
        motion.drag(0.0, -150.0);
        close(settle(&mut motion).acceleration, [1.0, 0.0, 0.0]);
        motion.drag_end();
        motion.turn_sideways();
        close(settle(&mut motion).acceleration, [0.0, -1.0, 0.0]);
    }

    #[test]
    fn the_gyroscope_turns_the_pad() {
        let mut motion = Motion::default();
        for step in 0..=100 {
            motion.pad_turning([0.0, -RIGHT_ANGLE, 0.0], step * 10_000_000);
        }
        close(motion.read().direction[2], [-1.0, 0.0, 0.0]);
        motion.pad_turning([0.0, -RIGHT_ANGLE, 0.0], 60_000_000_000);
        close(motion.read().turning, [0.0; 3]);
        motion.pad_removed();
        assert_eq!(motion.read().direction, MotionReading::default().direction);
    }

    #[test]
    fn gravity_sets_the_tilt_and_corrects_drift() {
        let mut motion = Motion::default();
        motion.pad_acceleration([0.0, 0.0, -GRAVITY]);
        close(motion.read().acceleration, [0.0, 0.0, -1.0]);
        motion.pad_acceleration([0.0, 3.0 * GRAVITY, 0.0]);
        close(motion.read().acceleration, [0.0, 0.0, -1.0]);
        for _ in 0..500 {
            motion.pad_acceleration([0.0, GRAVITY, 0.0]);
        }
        close(motion.read().acceleration, [0.0, -1.0, 0.0]);
    }
}
