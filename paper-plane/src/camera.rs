//! Chase camera, and an orbiting one for the title screen and the results.

use engine::{gfx::Camera, glam::Vec3, math::damp};

use crate::{
    flight::{Flight, CRUISE_SPEED},
    room::Room,
};

const DISTANCE: f32 = 5.6;
const HEIGHT: f32 = 1.7;

pub struct ChaseCamera {
    position: Vec3,
    direction: Vec3,
    roll: f32,
    fov_degrees: f32,
}

impl ChaseCamera {
    pub fn new(flight: &Flight) -> Self {
        let direction = flight.direction();
        let position = flight.position - direction * DISTANCE + Vec3::Y * HEIGHT;
        Self { position, direction, roll: 0.0, fov_degrees: 65.0 }
    }

    pub fn follow(&mut self, flight: &Flight, room: &Room, dt: f32) {
        self.direction = self.direction.lerp(flight.direction(), damp(5.0, dt)).normalize();
        self.roll += (flight.roll() * 0.35 - self.roll) * damp(4.0, dt);
        let excess = (flight.speed - CRUISE_SPEED).clamp(-5.0, 20.0);
        self.fov_degrees += (66.0 + excess * 1.1 - self.fov_degrees) * damp(4.0, dt);
        self.position =
            clear_view(flight.position, flight.position - self.direction * DISTANCE + Vec3::Y * HEIGHT, room);
    }

    pub fn orbit(&mut self, flight: &Flight, room: &Room, time: f32, dt: f32) {
        let angle = time * 0.22;
        let offset = Vec3::new(angle.cos() * 8.0, 2.5 + 1.5 * (time * 0.31).sin(), angle.sin() * 8.0);
        let goal = clear_view(flight.position, flight.position + offset, room);
        self.position = self.position.lerp(goal, damp(6.0, dt));
        self.direction = (flight.position - self.position).normalize_or(self.direction);
        self.roll *= 1.0 - damp(4.0, dt);
        self.fov_degrees += (60.0 - self.fov_degrees) * damp(4.0, dt);
    }

    pub fn view(&self) -> Camera {
        let right = self.direction.cross(Vec3::Y).normalize_or(Vec3::X);
        Camera {
            position: self.position,
            forward: (self.direction + Vec3::NEG_Y * 0.06).normalize(),
            up: Vec3::Y * self.roll.cos() + right * self.roll.sin(),
            fov_degrees: self.fov_degrees,
        }
    }
}

/// Moves the wanted camera position towards the plane until nothing is in between,
/// but never so close that the plane fills the screen.
fn clear_view(plane: Vec3, wanted: Vec3, room: &Room) -> Vec3 {
    const MIN_DISTANCE: f32 = 2.8;
    const MARGIN: f32 = 0.4;
    let world = &room.level.world;
    let offset = wanted - plane;
    let length = offset.length();
    let direction = offset / length;
    let free = world.raycast(plane, direction, length + MARGIN).map_or(length, |hit| hit.distance - MARGIN);
    let mut position = plane + direction * free.clamp(MIN_DISTANCE.min(length), length);
    for _ in 0..4 {
        let gap = world.distance(position);
        if gap < MARGIN {
            position += world.normal(position) * (MARGIN - gap);
        }
    }
    position
}
