//! How a paper plane flies: it trades height for speed and stalls when it climbs for too long.

use std::f32::consts::{PI, TAU};

use engine::{
    glam::{Quat, Vec3},
    math::damp,
};

pub const CRUISE_SPEED: f32 = 15.5;
pub const MAX_SPEED: f32 = 40.0;
pub const MAX_CHARGES: u32 = 3;

const MAX_ROLL: f32 = 1.05;
const MAX_PITCH: f32 = 1.05;
const TURN_RATE: f32 = 2.2;
const PITCH_RATE: f32 = 1.7;
const GLIDE_PITCH: f32 = -0.03;
const GRAVITY: f32 = 10.0;
const DRAG: f32 = 0.45;
const STALL_SPEED: f32 = 7.5;
const BRAKE_SPEED: f32 = 10.0;
const BRAKE_DRAG: f32 = 1.8;
const BRAKE_TURN: f32 = 1.35;
const BOOST_SECONDS: f32 = 1.1;
const BOOST_THRUST: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// -1 (left) to 1 (right).
    pub turn: f32,
    /// -1 (dive) to 1 (climb).
    pub pitch: f32,
    pub boost: bool,
    /// Bends the wing flaps up: slower, but turns tighter.
    pub brake: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub position: Vec3,
    pub speed: f32,
    pub charges: u32,
    yaw: f32,
    pitch: f32,
    roll: f32,
    boost_left: f32,
}

impl Flight {
    pub fn new(position: Vec3, direction: Vec3) -> Self {
        let mut flight = Self {
            position,
            speed: CRUISE_SPEED,
            charges: 1,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            boost_left: 0.0,
        };
        flight.point_along(direction);
        flight
    }

    pub fn direction(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch) * Vec3::NEG_Z
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
            * Quat::from_rotation_x(self.pitch)
            * Quat::from_rotation_z(-self.roll)
    }

    pub fn roll(&self) -> f32 {
        self.roll
    }

    pub fn is_boosting(&self) -> bool {
        self.boost_left > 0.0
    }

    pub fn is_stalling(&self) -> bool {
        self.speed < STALL_SPEED
    }

    pub fn point_along(&mut self, direction: Vec3) {
        let direction = direction.normalize_or(Vec3::NEG_Z);
        self.pitch = direction.y.clamp(-1.0, 1.0).asin().clamp(-MAX_PITCH, MAX_PITCH);
        self.yaw = (-direction.x).atan2(-direction.z);
    }

    /// Yaw and pitch that are missing to fly along `direction`; positive is right and up.
    pub fn error_towards(&self, direction: Vec3) -> (f32, f32) {
        let yaw = (-direction.x).atan2(-direction.z);
        let right = (self.yaw - yaw + PI).rem_euclid(TAU) - PI;
        (right, direction.y.clamp(-1.0, 1.0).asin() - self.pitch)
    }

    /// `wind` moves the air itself; `cruise_factor` scales the speed the plane settles at.
    /// Returns true when a boost starts.
    pub fn update(&mut self, controls: &Controls, wind: Vec3, cruise_factor: f32, dt: f32) -> bool {
        let boost_started = controls.boost && self.charges > 0 && !self.is_boosting();
        if boost_started {
            self.charges -= 1;
            self.boost_left = BOOST_SECONDS;
        }
        self.boost_left -= dt;

        self.roll += (controls.turn.clamp(-1.0, 1.0) * MAX_ROLL - self.roll) * damp(6.0, dt);
        let turn_rate = if controls.brake { TURN_RATE * BRAKE_TURN } else { TURN_RATE };
        self.yaw -= self.roll / MAX_ROLL * turn_rate * dt;
        if controls.pitch.abs() > 0.01 {
            // A slow plane has little authority over its nose.
            let authority = (self.speed / CRUISE_SPEED).clamp(0.2, 1.0);
            self.pitch += controls.pitch.clamp(-1.0, 1.0) * PITCH_RATE * authority * dt;
        } else {
            self.pitch += (GLIDE_PITCH - self.pitch) * damp(1.6, dt);
        }
        self.pitch -= (STALL_SPEED - self.speed).max(0.0) * 0.45 * dt;
        self.pitch = self.pitch.clamp(-MAX_PITCH, MAX_PITCH);

        let thrust = if self.is_boosting() { BOOST_THRUST } else { 0.0 };
        let cruise = CRUISE_SPEED * cruise_factor;
        let brake = if controls.brake { BRAKE_DRAG * (self.speed - BRAKE_SPEED).max(0.0) } else { 0.0 };
        self.speed += (thrust - brake - GRAVITY * self.pitch.sin() - DRAG * (self.speed - cruise)) * dt;
        self.speed = self.speed.clamp(3.0, MAX_SPEED);
        self.position += (self.direction() * self.speed + wind) * dt;
        boost_started
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn fly(controls: Controls, seconds: f32) -> Flight {
        let mut flight = Flight::new(Vec3::ZERO, Vec3::NEG_Z);
        for _ in 0..(seconds / DT) as usize {
            flight.update(&controls, Vec3::ZERO, 1.0, DT);
        }
        flight
    }

    #[test]
    fn directions_round_trip() {
        for direction in
            [Vec3::X, Vec3::new(-1.0, 0.5, 2.0).normalize(), Vec3::new(0.0, -0.6, -1.0).normalize()]
        {
            let flight = Flight::new(Vec3::ZERO, direction);
            assert!(flight.direction().distance(direction) < 1e-4);
            let (right, up) = flight.error_towards(direction);
            assert!(right.abs() < 1e-4 && up.abs() < 1e-4);
        }
    }

    #[test]
    fn turning_right_goes_right() {
        let flight = fly(Controls { turn: 1.0, ..Default::default() }, 0.7);
        assert!(flight.position.x > 1.0);
        assert!(Flight::new(Vec3::ZERO, Vec3::NEG_Z).error_towards(Vec3::X).0 > 1.0);
    }

    #[test]
    fn diving_gains_speed_and_climbing_stalls() {
        assert!(fly(Controls { pitch: -1.0, ..Default::default() }, 1.5).speed > CRUISE_SPEED + 3.0);
        let mut lowest = f32::INFINITY;
        let mut flight = Flight::new(Vec3::ZERO, Vec3::NEG_Z);
        for _ in 0..300 {
            flight.update(&Controls { pitch: 1.0, ..Default::default() }, Vec3::ZERO, 1.0, DT);
            lowest = lowest.min(flight.speed);
        }
        assert!(lowest < STALL_SPEED);
    }

    #[test]
    fn braking_tightens_turns() {
        let turn = Controls { turn: 1.0, ..Default::default() };
        let (free, braked) = (fly(turn, 0.7), fly(Controls { brake: true, ..turn }, 0.7));
        assert!(braked.speed < free.speed);
        assert!(braked.error_towards(Vec3::NEG_Z).0 < free.error_towards(Vec3::NEG_Z).0);
    }

    #[test]
    fn boosting_uses_a_charge() {
        let mut flight = Flight::new(Vec3::ZERO, Vec3::NEG_Z);
        let boost = Controls { boost: true, ..Default::default() };
        assert!(flight.update(&boost, Vec3::ZERO, 1.0, DT));
        assert!(!flight.update(&boost, Vec3::ZERO, 1.0, DT));
        assert_eq!(flight.charges, 0);
    }
}
