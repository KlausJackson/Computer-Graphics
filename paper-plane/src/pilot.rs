//! Computer pilot: follows the racing line and steers away from whatever gets close.

use engine::glam::Vec3;

use crate::{
    course::Course,
    flight::{Controls, Flight},
    room::Room,
};

/// Beyond its gate but this close, a plane must have missed it.
const MISS_RANGE: f32 = 14.0;

#[derive(Clone, Copy)]
pub struct Pilot {
    /// How many seconds ahead on the racing line it aims; longer cuts more corners.
    look_ahead: f32,
    /// How much the line may bend within the reach of a boost, in radians.
    boost_bend: f32,
}

impl Pilot {
    pub const BOLD: Self = Self { look_ahead: 0.42, boost_bend: 0.24 };
    pub const CAREFUL: Self = Self { look_ahead: 0.45, boost_bend: 0.20 };

    pub fn controls(&self, flight: &Flight, course: &Course, next_gate: usize, room: &Room) -> Controls {
        let gate = &course.gates[next_gate];
        let past_gate =
            gate.side(flight.position) > 0.0 && gate.position.distance(flight.position) < MISS_RANGE;
        let target = if past_gate {
            // Missed it: go back far enough for another run.
            gate.position - gate.direction * 12.0
        } else {
            course.ahead(flight.position, next_gate, self.look_ahead * flight.speed)
        };
        let wish = (target - flight.position).normalize_or(flight.direction());
        let direction = (wish + avoidance(flight, room)).normalize_or(wish);
        let (right, up) = flight.error_towards(direction);
        Controls {
            turn: (right * 3.0).clamp(-1.0, 1.0),
            pitch: (up * 4.0).clamp(-1.0, 1.0),
            brake: right.abs() > 0.3 && flight.speed > 12.0,
            boost: !past_gate && self.is_straight(flight, course, next_gate),
        }
    }
}

impl Pilot {
    fn is_straight(&self, flight: &Flight, course: &Course, next_gate: usize) -> bool {
        const BOOST_REACH: f32 = 28.0;
        [0.5, 1.0].into_iter().all(|part| {
            let target = course.ahead(flight.position, next_gate, BOOST_REACH * part);
            flight.direction().angle_between(target - flight.position) < self.boost_bend
        })
    }
}

fn avoidance(flight: &Flight, room: &Room) -> Vec3 {
    const CLEARANCE: f32 = 1.6;
    [2.0, 4.5, 7.5]
        .into_iter()
        .map(|ahead| {
            let probe = flight.position + flight.direction() * ahead;
            let gap = room.distance(probe);
            if gap > CLEARANCE {
                Vec3::ZERO
            } else {
                room.normal(probe) * (CLEARANCE - gap) * 0.6
            }
        })
        .sum()
}
