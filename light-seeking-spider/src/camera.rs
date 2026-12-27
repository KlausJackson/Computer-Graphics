//! Third-person camera that treats whatever surface the spider is on as the floor.

use engine::{
    gfx::Camera,
    glam::{Quat, Vec2, Vec3},
    math::{damp, slerp_dir},
    sdf::World,
};

const DISTANCE: f32 = 5.4;
const SENSITIVITY: f32 = 0.0024;
const FOV_DEGREES: f32 = 68.0;

pub struct FollowCamera {
    up: Vec3,
    /// Level viewing direction, perpendicular to `up`.
    heading: Vec3,
    /// Positive looks down on the spider.
    pitch: f32,
    distance: f32,
    target: Vec3,
    shake: f32,
}

impl FollowCamera {
    pub fn new(target: Vec3, heading: Vec3) -> Self {
        Self { up: Vec3::Y, heading, pitch: 0.42, distance: DISTANCE, target, shake: 0.0 }
    }

    pub fn heading(&self) -> Vec3 {
        self.heading
    }

    pub fn up(&self) -> Vec3 {
        self.up
    }

    pub fn look(&self) -> Vec3 {
        self.heading * self.pitch.cos() - self.up * self.pitch.sin()
    }

    fn eye(&self) -> Vec3 {
        self.target - self.look() * self.distance
    }

    /// What the crosshair points at.
    pub fn aim(&self, world: &World, range: f32) -> Option<engine::sdf::Hit> {
        // Start beside the spider so that nothing behind it is hit.
        world.raycast(self.target, self.look(), range)
    }

    pub fn shake(&mut self, amount: f32) {
        self.shake = (self.shake + amount).min(1.0);
    }

    /// Lets the view drift behind `forward`, for when nobody holds the mouse.
    pub fn drift_behind(&mut self, forward: Vec3, dt: f32) {
        let level = forward.reject_from_normalized(self.up).normalize_or(self.heading);
        self.heading = slerp_dir(self.heading, level, damp(1.2, dt));
    }

    pub fn update(&mut self, world: &World, position: Vec3, up: Vec3, mouse: Vec2, dt: f32) {
        let new_up = slerp_dir(self.up, up, damp(5.0, dt));
        let turn = Quat::from_axis_angle(new_up, -mouse.x * SENSITIVITY);
        self.heading = turn * Quat::from_rotation_arc(self.up, new_up) * self.heading;
        self.heading = self.heading.reject_from_normalized(new_up).normalize();
        self.up = new_up;
        self.pitch = (self.pitch + mouse.y * SENSITIVITY).clamp(-1.1, 1.35);

        // Looking past the spider rather than at it keeps the crosshair free.
        self.target = position + self.up * 1.25;
        let room = world.raycast(self.target, -self.look(), DISTANCE + 0.3);
        let free = room.map_or(DISTANCE, |hit| (hit.distance - 0.3).max(0.6));
        // Pull in at once, but ease back out.
        let blend = if free < self.distance { 1.0 } else { damp(3.0, dt) };
        self.distance += (free - self.distance) * blend;
        self.shake *= 1.0 - damp(6.0, dt);
    }

    pub fn view(&self, time: f32) -> Camera {
        let wobble = Vec3::new((time * 61.0).sin(), (time * 73.0).sin(), (time * 53.0).sin());
        Camera {
            position: self.eye() + wobble * self.shake * 0.12,
            forward: self.look(),
            up: self.up,
            fov_degrees: FOV_DEGREES,
        }
    }
}
