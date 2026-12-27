//! Flies that circle the lamps. Catching one heals the spider and refills its silk.

use engine::{glam::Vec3, math::random_unit_vector, sdf::World};

use crate::lamps::Lamp;

pub const COUNT: usize = 6;
const CATCH_RADIUS: f32 = 1.2;
const RESPAWN_SECONDS: f32 = 14.0;

pub struct Fly {
    pub position: Vec3,
    pub velocity: Vec3,
    goal: Vec3,
    /// Seconds until a caught fly is replaced.
    respawn: f32,
}

impl Fly {
    pub fn new(world: &World, lamps: &[Lamp], rng: &mut fastrand::Rng) -> Self {
        let position = pick_goal(world, lamps, rng);
        Self { position, velocity: Vec3::ZERO, goal: position, respawn: 0.0 }
    }

    pub fn is_alive(&self) -> bool {
        self.respawn <= 0.0
    }

    /// Returns true if the spider at `hunter` caught the fly.
    pub fn update(
        &mut self,
        world: &World,
        lamps: &[Lamp],
        hunter: Vec3,
        rng: &mut fastrand::Rng,
        dt: f32,
    ) -> bool {
        if !self.is_alive() {
            self.respawn -= dt;
            if self.is_alive() {
                *self = Self::new(world, lamps, rng);
            }
            return false;
        }
        if self.position.distance(self.goal) < 1.0 || rng.f32() < 0.2 * dt {
            self.goal = pick_goal(world, lamps, rng);
        }
        let pull = (self.goal - self.position).normalize_or_zero() * 9.0;
        let jitter = random_unit_vector(rng) * 30.0;
        let gap = world.distance(self.position);
        let avoid = world.normal(self.position) * (0.8 - gap).max(0.0) * 40.0;
        self.velocity += (pull + jitter + avoid - self.velocity * 2.5) * dt;
        self.position += self.velocity * dt;

        let caught = self.position.distance(hunter) < CATCH_RADIUS;
        if caught {
            self.respawn = RESPAWN_SECONDS;
        }
        caught
    }
}

/// Usually somewhere near a burning lamp, close enough to a surface to be reached.
fn pick_goal(world: &World, lamps: &[Lamp], rng: &mut fastrand::Rng) -> Vec3 {
    let lit: Vec<_> = lamps.iter().filter(|lamp| lamp.is_lit()).collect();
    let center = (world.min + world.max) * 0.5;
    let goal = match rng.choice(&lit) {
        Some(lamp) if rng.f32() < 0.6 => lamp.position + (center - lamp.position) * rng.f32() * 0.5,
        _ => center + (world.max - center) * random_unit_vector(rng),
    };
    let surface = world.project_to_surface(goal);
    surface + world.normal(surface) * (0.8 + rng.f32())
}
